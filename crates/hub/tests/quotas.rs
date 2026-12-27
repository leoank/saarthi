//! Quotas on an account (ADR-0111) through a real hub: a client sets one, a node relays requests under it to an API that
//! answers as Anthropic's does, in events and compressed, and nobody gets past it by a crowd, a restart, a request
//! that is hung up on, or another account in between. What has no quota is not held up and not looked at.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{HubProc, req};
use flate2::{Compression, write::GzEncoder};
use saarthi_hub::node_service::now_ms;
use saarthi_hub::{accounts::Accounts, config::Config, db::Db};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::labels_client::LabelsClient;
use saarthi_proto::control::v2::notifications_client::NotificationsClient;
use saarthi_proto::control::v2::quotas_client::QuotasClient;
use saarthi_proto::control::v2::sessions_client::SessionsClient;
use saarthi_proto::control::v2::watch_client::WatchClient;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v1;
use saarthi_proto::event::v2::fact::Body;
use saarthi_proto::event::v2::{Agent, AgentState, AtQuota, Ended, Fact, Item, Reason, Role, Turn};
use saarthi_proto::failure::why;
use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::{ClaudeApiHead, ClaudeApiRequest, HttpHeader};
use tokio_stream::StreamExt;
use tonic::transport::Channel;

/// What the stand-in for the API was asked, by the header each asked for: its account and the encodings it took.
type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// Answers with as many tokens as the request's `max_tokens`, after `x-wait` milliseconds; in events, with gzip where
/// that is taken.
async fn api() -> (String, Asked) {
    let asked: Asked = Default::default();
    let seen = asked.clone();
    let app = axum::Router::new().fallback(move |r: axum::extract::Request| {
        let seen = seen.clone();
        async move {
            let (who, encodings, wait) = {
                let of = |n: &str| r.headers().get(n).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
                (of("authorization"), of("accept-encoding"), of("x-wait").parse().unwrap_or(0))
            };
            seen.lock().unwrap().push((who, encodings.clone()));
            let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
            let asks: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            // Its week, as far as the request says that it is used by now.
            let week = asks["week"].as_f64().map(|pct| (pct / 100.0).to_string());
            let zips = encodings.split(',').any(|e| e.trim() == "gzip");
            let start = serde_json::json!({"type": "message_start", "message": {"model": "claude-opus-5-6",
                "usage": {"input_tokens": 1, "cache_read_input_tokens": 5000, "output_tokens": 0}}});
            let end = serde_json::json!({"type": "message_delta", "usage": {"output_tokens": asks["max_tokens"]}});
            let mut zip = GzEncoder::new(Vec::new(), Compression::default());
            let pieces: Vec<Vec<u8>> = [start, end]
                .iter()
                .map(|e| {
                    let event = format!("event: x\ndata: {e}\n\n").into_bytes();
                    if !zips {
                        return event;
                    }
                    std::io::Write::write_all(&mut zip, &event).unwrap();
                    std::io::Write::flush(&mut zip).unwrap();
                    std::mem::take(zip.get_mut())
                })
                .collect();
            let body = tokio_stream::iter(pieces).then(move |piece| async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                Ok::<_, std::io::Error>(piece)
            });
            let mut said = axum::http::Response::builder();
            if let Some(week) = week {
                said = said
                    .header("anthropic-ratelimit-unified-7d-utilization", week)
                    .header("anthropic-ratelimit-unified-7d-reset", (now_ms() / 1000 + 86_400).to_string());
            }
            said.header("content-type", "text/event-stream; charset=utf-8")
                .header("content-encoding", if zips { "gzip" } else { "identity" })
                .body(axum::body::Body::from_stream(body))
                .unwrap()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (at, asked)
}

struct Rig {
    dir: tempfile::TempDir,
    api: String,
    asked: Asked,
    hub: Option<HubProc>,
    addr: String,
}

impl Rig {
    async fn start() -> Self {
        let (api, asked) = api().await;
        let mut rig = Self { dir: tempfile::tempdir().unwrap(), api, asked, hub: None, addr: String::new() };
        rig.begin();
        rig
    }

    fn db(&self) -> std::path::PathBuf {
        self.dir.path().join("hub.db")
    }

    fn begin(&mut self) {
        let accounts = Accounts::parse("work t-work\nhome t-home\n").unwrap();
        let cfg = Config { accounts, upstream: self.api.clone(), ..common::config(&self.db()) };
        let (hub, addr) = HubProc::start_as(cfg, "127.0.0.1:0", None);
        (self.hub, self.addr) = (Some(hub), addr);
    }

    fn restart(&mut self) {
        self.hub.take().unwrap().stop();
        self.begin();
    }

    async fn quotas(&self) -> QuotasClient<Channel> {
        QuotasClient::connect(format!("http://{}", self.addr)).await.unwrap()
    }

    /// Sessions of a project each, on the node of the token `t-node`; written while no hub runs, which reads them as
    /// it begins.
    async fn sessions(&mut self, all: &[(&str, &str)]) {
        self.hub.take().unwrap().stop();
        let db = Db::open(&self.db()).await.unwrap();
        let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
        for (id, project) in all {
            let project = (!project.is_empty()).then(|| ("project".to_string(), project.to_string()));
            let labels = project.into_iter().collect();
            db.record_launch(&node, id, "client:test-client", &labels, &Default::default(), &Default::default())
                .await
                .unwrap();
            let s = v1::Session {
                id: id.to_string(),
                harness: "claude-code".into(),
                harness_session: id.to_string(),
                account: "work".into(),
                cwd: "/w".into(),
                started_ms: 1,
                ended_ms: Some(2),
                ..Default::default()
            };
            db.store_session(&node, &s).await.unwrap();
        }
        db.close().await;
        self.begin();
    }

    async fn set(&self, project: &str, most: f64) -> Quota {
        let whom = quota::Whom::Label(quota::OfLabel { key: "project".into(), value: Some(project.into()) });
        self.set_as("", whom, most).await
    }

    async fn set_as(&self, id: &str, whom: quota::Whom, most: f64) -> Quota {
        let period = quota::Period::Month.into();
        let q = Quota { id: id.into(), account: "work".into(), whom: Some(whom), period, most, ..Default::default() };
        self.quotas().await.set(req(SetQuotaRequest { quota: Some(q) })).await.unwrap().into_inner()
    }

    async fn used(&self, id: &str) -> f64 {
        let all = self.quotas().await.list(req(ListQuotasRequest {})).await.unwrap().into_inner().quotas;
        all.iter().find(|q| q.id == id).unwrap().used
    }
}

/// A request of a session as its node relays it: the status, the headers and the body that claude gets.
async fn relayed(
    addr: &str,
    account: &str,
    session: &str,
    most: u64,
    wait: u64,
) -> (u32, Vec<(String, String)>, Vec<u8>) {
    relayed_by("t-node", addr, account, session, most, wait).await
}

/// The same by the machine of this credential.
async fn relayed_by(
    credential: &str,
    addr: &str,
    account: &str,
    session: &str,
    most: u64,
    wait: u64,
) -> (u32, Vec<(String, String)>, Vec<u8>) {
    asked(credential, addr, account, session, wait, serde_json::json!({"max_tokens": most})).await
}

async fn asked(
    credential: &str,
    addr: &str,
    account: &str,
    session: &str,
    wait: u64,
    body: serde_json::Value,
) -> (u32, Vec<(String, String)>, Vec<u8>) {
    let mut api = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let header = |n: &str, v: String| HttpHeader { name: n.into(), value: v.into_bytes() };
    let head = ClaudeApiHead {
        account: account.into(),
        method: "POST".into(),
        path: "/v1/messages?beta=true".into(),
        session: session.into(),
        headers: vec![header("accept-encoding", "gzip, deflate, br, zstd".into()), header("x-wait", wait.to_string())],
        // As a node of 0.30, which takes a first message without a head for a broken answer.
        hears_waits: false,
    };
    let first = ClaudeApiRequest { head: Some(head), body: body.to_string().into_bytes() };
    let mut request = tonic::Request::new(tokio_stream::iter([first]));
    request.metadata_mut().insert("authorization", format!("Bearer {credential}").parse().unwrap());
    let mut said = api.claude_api(request).await.unwrap().into_inner();
    let head = said.message().await.unwrap().unwrap().head.unwrap();
    let mut body = Vec::new();
    while let Some(piece) = said.message().await.unwrap() {
        body.extend(piece.body);
    }
    let text = |h: HttpHeader| (h.name, String::from_utf8(h.value).unwrap());
    (head.status, head.headers.into_iter().map(text).collect(), body)
}

fn header<'a>(all: &'a [(String, String)], name: &str) -> Option<&'a str> {
    all.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_held_to_its_quota_and_nobody_else_is() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_b", "b")]).await;
    // Without a quota nothing is read, and the request goes as claude made it.
    assert_eq!(relayed(&rig.addr, "work", "s_a", 50, 0).await.0, 200);
    assert_eq!(rig.asked.lock().unwrap().pop().unwrap().1, "gzip, deflate, br, zstd");
    let q = rig.set("a", 100.0).await;
    assert!(q.id.starts_with("q_") && q.can_set && q.used == 0.0 && q.zone == "UTC", "{q:?}");

    let mut pushed = NotificationsClient::connect(format!("http://{}", rig.addr))
        .await
        .unwrap()
        .subscribe(req(SubscribeRequest {}))
        .await
        .unwrap()
        .into_inner();
    let (status, headers, body) = relayed(&rig.addr, "work", "s_a", 84, 0).await;
    assert_eq!((status, header(&headers, "content-encoding")), (200, Some("gzip")));
    assert_eq!(rig.asked.lock().unwrap().pop().unwrap().1, "gzip", "of what claude takes, what the hub can read too");
    let mut plain = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(body.as_slice()), &mut plain).unwrap_err();
    assert!(plain.contains("message_start") && plain.contains("message_delta"), "it is passed on as it came: {plain}");
    assert_eq!(rig.used(&q.id).await, 85.0);
    // The stream says first that it is open.
    let push = loop {
        let one = tokio::time::timeout(Duration::from_secs(5), pushed.message()).await.unwrap().unwrap().unwrap();
        if !one.push_json.is_empty() {
            break one;
        }
    };
    assert!(
        format!("{push:?}").contains("the project a has used 85 of work's fresh tokens this month, may use 100"),
        "{push:?}"
    );

    rig.restart();
    assert_eq!(rig.used(&q.id).await, 85.0);
    assert_eq!(relayed(&rig.addr, "work", "s_a", 20, 0).await.0, 200, "there is room for one");
    // Used up, whatever happens in between: another account, another hub.
    for _ in 0..2 {
        let (status, headers, body) = relayed(&rig.addr, "work", "s_a", 1, 0).await;
        assert_eq!((status, header(&headers, "x-should-retry")), (402, Some("false")));
        assert!(header(&headers, "retry-after").unwrap().parse::<u32>().unwrap() > 0);
        let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let words = error["error"]["message"].as_str().unwrap();
        assert_eq!(error["error"]["type"], "billing_error");
        let begins = "saarthi: the project a has used its 100 fresh tokens of the account work for this month. Its owner or an admin can raise it";
        assert!(words.starts_with(begins), "{words}");
        assert_eq!(relayed(&rig.addr, "home", "s_a", 9, 0).await.0, 200, "the other account has no quota");
        rig.restart();
    }
    assert_eq!(rig.used(&q.id).await, 106.0, "what another account served is not of this one");
    assert_eq!(relayed(&rig.addr, "work", "s_b", 500, 0).await.0, 200);
    assert_eq!(relayed(&rig.addr, "work", "", 500, 0).await.0, 200);

    // Raised, the next one goes; and removed, nothing is counted.
    let more = rig.set_as(&q.id, q.whom.clone().unwrap(), 10_000.0).await;
    assert_eq!((more.id.as_str(), more.used), (q.id.as_str(), 106.0));
    assert_eq!(relayed(&rig.addr, "work", "s_a", 1, 0).await.0, 200);
    rig.quotas().await.remove(req(RemoveQuotaRequest { id: q.id.clone() })).await.unwrap();
    assert!(rig.quotas().await.remove(req(RemoveQuotaRequest { id: q.id })).await.is_err());
    rig.asked.lock().unwrap().clear();
    relayed(&rig.addr, "work", "s_a", 1, 0).await;
    assert_eq!(rig.asked.lock().unwrap().pop().unwrap().1, "gzip, deflate, br, zstd");
    rig.hub.take().unwrap().stop();
}

/// Of an account with a quota the hub says whose its week was, and all of it: what cannot be placed is said as such. Who may
/// not see a session does not hear of its project.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_says_which_projects_its_week_went_to() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_b", "b"), ("s_c", "b"), ("s_n", "")]).await;
    let windows = async |rig: &Rig| {
        let got = rig.quotas().await.list(req(ListQuotasRequest {})).await.unwrap().into_inner();
        got.windows.into_iter().map(|w| UsedBy { until_ms: w.until_ms.signum(), ..w }).collect::<Vec<_>>()
    };
    let ask = async |rig: &Rig, session: &str, week: f64| {
        let body = serde_json::json!({"max_tokens": 1000, "week": week});
        assert_eq!(asked("t-node", &rig.addr, "work", session, 0, body).await.0, 200);
    };
    ask(&rig, "s_a", 1.0).await;
    assert_eq!(windows(&rig).await, [], "without a quota nothing is counted");
    rig.set("a", 1_000_000.0).await;
    // Each answer says first how much is used by now: what rose since the last is of whom was answered meanwhile.
    for (session, week) in [("s_a", 2.0), ("s_b", 12.0), ("s_c", 16.0), ("s_n", 17.0), ("", 20.0), ("s_a", 21.0)] {
        ask(&rig, session, week).await;
    }
    let project = |name: Option<&str>, used| used_by::Project { name: name.map(String::from), used };
    let all = UsedBy {
        account: "work".into(),
        period: quota::Period::SevenDays.into(),
        used: 21.0,
        until_ms: 1,
        projects: vec![project(Some("a"), 10.0), project(Some("b"), 5.0), project(None, 3.0)],
        elsewhere: 0.0,
        unknown: 1.0,
        others: 0.0,
        people: vec![used_by::Person { name: "owner".into(), used: 18.0 }],
    };
    let got = windows(&rig).await;
    // The time before the quota was set is as the transcripts and the readings have it: nothing of ours was there.
    let before = got[0].elsewhere;
    assert_eq!(got, [UsedBy { elsewhere: before, ..all.clone() }]);
    let parts = |w: &UsedBy| w.projects.iter().map(|p| p.used).sum::<f64>() + w.elsewhere + w.unknown + w.others;
    assert_eq!((parts(&got[0]), before), (21.0, 2.0));
    rig.restart();
    assert_eq!(windows(&rig).await, got);
    // The account itself says the same number, also after a node handed on what an answer that was overtaken said.
    rig.hub.take().unwrap().stop();
    let db = Db::open(&rig.db()).await.unwrap();
    let late = saarthi_hub::accounts::Windows {
        time_ms: now_ms(),
        seven_day_pct: Some(17.0),
        seven_day_resets_s: Some(now_ms() / 1000 + 86_400),
        ..Default::default()
    };
    db.record_account_windows("work", "s_a", &late).await.unwrap();
    db.close().await;
    rig.begin();
    let mut accounts =
        saarthi_proto::control::v2::accounts_client::AccountsClient::connect(format!("http://{}", rig.addr))
            .await
            .unwrap();
    let told = accounts.list(req(ListAccountsRequest {})).await.unwrap().into_inner().accounts;
    let week = told.iter().find(|a| a.name == "work").unwrap().windows.clone().unwrap().windows;
    assert_eq!(week.iter().map(|w| (w.name.as_str(), w.used_pct)).collect::<Vec<_>>(), [("seven_day", Some(21.0))]);
    assert_eq!(windows(&rig).await, got);

    // One that sets no quotas and does not see project a's sessions: neither its name nor that there is one of that name.
    let policy = r#"
        forbid (principal, action == Saarthi::Action::"ManageQuotas", resource);
        forbid (principal, action == Saarthi::Action::"ViewSession", resource)
        when { resource.hasTag("project") && resource.getTag("project") == "a" };"#;
    let mut admin =
        saarthi_proto::control::v2::admin_client::AdminClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    admin.set_policy(req(SetPolicyRequest { id: "not-a".into(), text: policy.into() })).await.unwrap();
    let theirs = vec![project(Some("b"), 5.0), project(None, 3.0)];
    assert_eq!(windows(&rig).await, [UsedBy { elsewhere: before, projects: theirs, others: 10.0, ..all }]);
    rig.hub.take().unwrap().stop();
}

/// Claude hands back the words of a refusal alone. The end of the turn, and an agent, that failed with them say at which
/// quota it was, though the hub began anew before its node could say so; what failed of something else does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_and_an_agent_that_were_refused_say_at_which_quota() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_a2", "a")]).await;
    let q = rig.set("a", 1.0).await;
    relayed(&rig.addr, "work", "s_a", 10, 0).await;
    let (status, _, body) = relayed(&rig.addr, "work", "s_a", 1, 0).await;
    assert_eq!(status, 402);
    let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let error = format!("API Error: 402 {}", error["error"]["message"].as_str().unwrap());

    rig.hub.take().unwrap().stop();
    let db = Db::open(&rig.db()).await.unwrap();
    let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
    let agent = Agent { id: "a1".into(), state: AgentState::Limit.into(), since_ms: 5, ..Default::default() };
    let says = async |session: &str, error: &str| {
        let ended = Ended { reason: Reason::Error.into(), error: error.into(), ..Default::default() };
        let turn = Body::Turn(Turn { id: "t".into(), ended: Some(ended) });
        let its = Item { id: "i".into(), role: Role::Assistant.into(), parent: "a1".into(), ..Default::default() };
        let facts = [Body::Item(its), Body::Agent(Agent { error: error.into(), ..agent.clone() }), turn];
        db.said(&node, session, 5, facts.map(|b| Fact { body: Some(b) }).into()).await.unwrap()
    };
    says("s_a", &error).await;
    says("s_a2", "API Error: 402 of the provider's own").await;
    db.close().await;
    rig.begin();

    let mut c = SessionsClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    let mut said = async |session: &str| {
        let r = GetRequest { session: session.into() };
        let s = c.get(req(r)).await.unwrap().into_inner().session.unwrap();
        let ends = EventsRequest { session: session.into(), follow: true, ..Default::default() };
        let mut events = c.events(req(ends)).await.unwrap().into_inner();
        let mut all = vec![s.last_turn.unwrap().at_quota];
        while let Ok(Some(Ok(e))) = tokio::time::timeout(Duration::from_millis(500), events.next()).await {
            all.extend(e.facts.into_iter().filter_map(|f| match f.body {
                Some(Body::Turn(t)) => Some(t.ended.unwrap().at_quota),
                Some(Body::Agent(a)) => Some(a.at_quota),
                _ => None,
            }));
        }
        all
    };
    let at = said("s_a").await;
    let until_ms = at[0].as_ref().unwrap().until_ms;
    assert!(until_ms > saarthi_hub::node_service::now_ms(), "{at:?}");
    assert_eq!(at, vec![Some(AtQuota { quota: q.id, account: "work".into(), until_ms }); 3]);
    assert_eq!(said("s_a2").await, vec![None; 3], "a refusal of another's");
    rig.hub.take().unwrap().stop();
}

/// Many at once, and some that hang up in the middle of their answer: what goes over is less than one of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_crowd_with_impatient_people_in_it_does_not_get_past_a_quota() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_a2", "a"), ("s_b", "b")]).await;
    let q = rig.set("a", 2000.0).await;
    let mut all = tokio::task::JoinSet::new();
    for n in 0..60u64 {
        let addr = rig.addr.clone();
        all.spawn(async move {
            let session = ["s_a", "s_a2", "s_b"][n as usize % 3];
            let asked = relayed(&addr, "work", session, 90, 5);
            let within = Duration::from_millis(if n % 7 == 0 { 30 } else { 60_000 });
            let status = tokio::time::timeout(within, asked).await.map(|(status, ..)| status);
            (session, n % 7 == 0, status.unwrap_or(0))
        });
    }
    let done = all.join_all().await;
    assert!(done.iter().all(|(s, hasty, status)| *s != "s_b" || *hasty || *status == 200), "{done:?}");
    assert!(done.iter().any(|(.., status)| *status == 402), "{done:?}");
    let now = rig.used(&q.id).await;
    assert!((2000.0..2091.0).contains(&now), "{now}");
    rig.restart();
    assert_eq!(rig.used(&q.id).await, now);
    rig.hub.take().unwrap().stop();
}

/// One that waits for its turn says so in its conversation, once a turn, and goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_shows_that_it_waits() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_a2", "a")]).await;
    rig.set("a", 135.0).await;
    let slow = tokio::spawn({
        let addr = rig.addr.clone();
        async move { relayed(&addr, "work", "s_a", 100, 4000).await.0 }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut both = tokio::task::JoinSet::new();
    for most in [30, 31] {
        let addr = rig.addr.clone();
        both.spawn(async move { relayed(&addr, "work", "s_a2", most, 0).await.0 });
    }
    let mut c = SessionsClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    assert_eq!(slow.await.unwrap(), 200);
    assert_eq!(both.join_all().await, [200, 200]);
    let mut events =
        c.events(req(EventsRequest { session: "s_a2".into(), ..Default::default() })).await.unwrap().into_inner();
    let mut notices = Vec::new();
    while let Ok(Some(Ok(e))) = tokio::time::timeout(Duration::from_millis(500), events.next()).await {
        for f in e.facts {
            if let Some(Body::Item(i)) = f.body {
                notices.push(i.text);
            }
        }
    }
    let words = "Waits for its turn: the project a has nearly used its 135 fresh tokens of the account work for this month, and other answers under it are being written.";
    assert_eq!(notices, [words]);
    rig.hub.take().unwrap().stop();
}

/// Whoever watches is told that a session waits, for which quota and since when, and that it does no more: once it had
/// its turn, once its caller hung up, and after a restart of the hub.
#[tokio::test(flavor = "multi_thread")]
async fn who_watches_sees_which_session_waits() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_a2", "a")]).await;
    let q = rig.set("a", 135.0).await;
    let asks = |addr: &str, session: &'static str, most, wait| {
        let addr = addr.to_string();
        tokio::spawn(async move { relayed(&addr, "work", session, most, wait).await.0 })
    };
    let watch = async |addr: &str| {
        let mut c = WatchClient::connect(format!("http://{addr}")).await.unwrap();
        let filter = Filter { session: "s_a2".into(), life: Life::Both.into(), ..Default::default() };
        c.watch(req(WatchRequest { filter: Some(filter), ..Default::default() })).await.unwrap().into_inner()
    };
    async fn waits(news: &mut tonic::Streaming<Update>) -> Option<session::Turns> {
        let next = async {
            loop {
                if let Some(update::Body::Session(s)) = news.message().await.unwrap().unwrap().body {
                    return s.waits;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), next).await.unwrap()
    }
    let mut news = watch(&rig.addr).await;
    assert_eq!(waits(&mut news).await, None);

    let began = saarthi_hub::node_service::now_ms();
    let slow = asks(&rig.addr, "s_a", 100, 4000);
    while rig.asked.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let hasty = asks(&rig.addr, "s_a2", 60, 0);
    let first = waits(&mut news).await.unwrap();
    assert_eq!((&first.quota, first.account.as_str()), (&q.id, "work"));
    assert!((began..=saarthi_hub::node_service::now_ms()).contains(&first.since_ms), "{first:?}");
    hasty.abort();
    assert_eq!(waits(&mut news).await, None, "its caller hung up");
    // The same request again goes on in its place, and has waited since it asked first.
    let again = asks(&rig.addr, "s_a2", 60, 0);
    assert_eq!(waits(&mut news).await.unwrap(), first);
    let mut late = watch(&rig.addr).await;
    assert_eq!(waits(&mut late).await.unwrap(), first, "who comes later sees it too");
    assert_eq!(waits(&mut news).await, None, "it has its turn");
    assert_eq!((slow.await.unwrap(), again.await.unwrap()), (200, 200));

    rig.set_as(&q.id, q.whom.unwrap(), 240.0).await;
    asks(&rig.addr, "s_a", 100, 4000);
    while rig.asked.lock().unwrap().len() < 3 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    asks(&rig.addr, "s_a2", 60, 0);
    assert!(waits(&mut news).await.is_some());
    rig.restart();
    assert_eq!(waits(&mut watch(&rig.addr).await).await, None, "the hub began anew");
    rig.hub.take().unwrap().stop();
}

/// Nothing is begun under an account whose quota is used up, whoever asks and in which way, before any node is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_a_resume_a_fork_and_a_switch_are_refused_when_there_is_no_room() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a"), ("s_b", "b")]).await;
    let q = rig.set("a", 1.0).await;
    relayed(&rig.addr, "work", "s_a", 10, 0).await;
    let mut c = SessionsClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    let start = |project: &str, account: &str| StartRequest {
        node: "test-node".into(),
        cwd: "/w".into(),
        account: account.into(),
        labels: [("project".to_string(), project.to_string())].into(),
        ..Default::default()
    };
    let spent = |e: tonic::Status| match why(&e) {
        Some(Why::Spent(s)) => {
            assert_eq!(
                (e.code(), s.quota.as_str(), s.account.as_str()),
                (tonic::Code::ResourceExhausted, q.id.as_str(), "work")
            );
            assert!(e.message().contains("the project a has used its 1 fresh tokens") && s.until_ms > 0, "{e:?}");
            true
        }
        _ => false,
    };
    assert!(spent(c.start(req(start("a", "work"))).await.unwrap_err()));
    assert!(spent(c.resume(req(ResumeRequest { session: "s_a".into(), ..Default::default() })).await.unwrap_err()));
    let from = Some(From { session: "s_a".into(), ..Default::default() });
    assert!(spent(
        c.start(req(StartRequest { from, account: "work".into(), ..Default::default() })).await.unwrap_err()
    ));
    // Of a directory that a rule says it of, however that is typed.
    let labels = [("project".to_string(), "a".to_string())].into();
    let rule = Rule { id: "a".into(), cwd: "/w/a".into(), labels, everyone: true, ..Default::default() };
    let mut rules = LabelsClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    rules.set_rule(req(SetRuleRequest { rule: Some(rule), ..Default::default() })).await.unwrap();
    for cwd in ["/w/a", "/w//b/../a/src/"] {
        let r = StartRequest { cwd: cwd.into(), labels: Default::default(), ..start("a", "work") };
        assert!(spent(c.start(req(r)).await.unwrap_err()), "{cwd}");
    }
    // The node is not there, and that is why these fail: they had room.
    for other in [start("b", "work"), start("a", "home"), start("a", "local")] {
        let e = c.start(req(other)).await.unwrap_err();
        assert!(matches!(why(&e), Some(Why::Away(_))), "{e:?}");
    }
    let to = |account: &str| SetAccountRequest { session: "s_a".into(), account: account.into() };
    c.set_account(req(to("home"))).await.unwrap();
    assert!(spent(c.set_account(req(to("work"))).await.unwrap_err()));
    rig.hub.take().unwrap().stop();
}

/// What makes no sense is refused when it is set, and by whom it is not to be set.
#[tokio::test(flavor = "multi_thread")]
async fn a_quota_that_cannot_hold_is_not_taken() {
    let mut rig = Rig::start().await;
    let label = |key: &str| Some(quota::Whom::Label(quota::OfLabel { key: key.into(), value: None }));
    let good = Quota {
        account: "work".into(),
        whom: label("project"),
        period: quota::Period::SevenDays.into(),
        most: 30.0,
        zone: "Asia/Kolkata".into(),
        ..Default::default()
    };
    let mut c = rig.quotas().await;
    let set = c.set(req(SetQuotaRequest { quota: Some(good.clone()) })).await.unwrap().into_inner();
    assert!(
        set.words.contains("sessions without a project have used their 30% of the account work for this week"),
        "{}",
        set.words
    );
    for (what, bad) in [
        ("no such account", Quota { account: "play".into(), ..good.clone() }),
        ("nobody", Quota { whom: None, ..good.clone() }),
        ("no key", Quota { whom: label(""), ..good.clone() }),
        ("no client", Quota { whom: Some(quota::Whom::Client(String::new())), ..good.clone() }),
        ("more than all", Quota { most: 101.0, ..good.clone() }),
        ("nothing", Quota { most: 0.0, ..good.clone() }),
        ("no number", Quota { most: f64::NAN, ..good.clone() }),
        ("no zone", Quota { zone: "Here/There".into(), ..good.clone() }),
        ("no period", Quota { period: 0, ..good.clone() }),
        ("no such quota", Quota { id: "q_none".into(), ..good.clone() }),
    ] {
        assert!(c.set(req(SetQuotaRequest { quota: Some(bad) })).await.is_err(), "{what}");
    }
    assert_eq!(c.list(req(ListQuotasRequest {})).await.unwrap().into_inner().quotas.len(), 1);
    // Somebody else's token is none here.
    let mut stranger = tonic::Request::new(ListQuotasRequest {});
    stranger.metadata_mut().insert("authorization", "Bearer t-nobody".parse().unwrap());
    assert_eq!(c.list(stranger).await.unwrap_err().code(), tonic::Code::Unauthenticated);
    rig.hub.take().unwrap().stop();
}

/// The whole way from the hub to a terminal: a program under `saarthi run` waits, and its wrapper is told for what and
/// when that is over. As it hangs up it is gone from the line, and nothing of it was asked of the API.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_told_that_its_session_waits_and_that_it_does_no_more() {
    use saarthi_node::wrapper::{ToWrapper, Wrappers};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixStream;
    let mut rig = Rig::start().await;
    let node = common::start_node(&rig.addr, "t-node", &rig.dir.path().join(".claude"), Duration::from_secs(1)).await;
    let client = saarthi_client::Hub::at(&format!("http://{}", rig.addr), "t-client").unwrap();
    common::linked(&client).await;
    let without = quota::Whom::Label(quota::OfLabel { key: "project".into(), value: None });
    rig.set_as("", without, 135.0).await;

    let hub = saarthi_node::hub_client::HubClient::new(format!("http://{}", rig.addr).into(), "t-node".into());
    let wrappers = Wrappers::new(node.sessions.clone(), node.pending.clone(), Some(hub));
    let socket = rig.dir.path().join("w/node.sock");
    tokio::spawn(wrappers.clone().serve(Wrappers::bind(&socket).unwrap()));
    let api = saarthi_node::claude_api::host_socket().unwrap();
    let mut wrapper = UnixStream::connect(&socket).await.unwrap();
    let hello = serde_json::json!({"type": "hello", "pid": 4244, "claude_token": "work", "api_socket": api});
    wrapper.write_all(format!("{hello}\n").as_bytes()).await.unwrap();
    let mut told = BufReader::new(wrapper).lines();
    let mut hears = async || {
        let line = tokio::time::timeout(Duration::from_secs(20), told.next_line()).await.unwrap().unwrap().unwrap();
        serde_json::from_str::<ToWrapper>(&line).unwrap()
    };
    while !api.exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let slow = tokio::spawn({
        let addr = rig.addr.clone();
        async move { relayed(&addr, "work", "", 100, 6000).await.0 }
    });
    while rig.asked.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let asks = async |most: u64| {
        let mut program = UnixStream::connect(&api).await.unwrap();
        let body = format!("{{\"max_tokens\": {most}}}");
        let head = format!(
            "POST /v1/messages HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncontent-length: {}\r\n\r\n",
            body.len()
        );
        program.write_all(format!("{head}{body}").as_bytes()).await.unwrap();
        program
    };
    let hasty = asks(30).await;
    let waits = |words: &str| ToWrapper::Waits { words: words.into() };
    assert_eq!(hears().await, waits("waits for its turn at a quota of work"));
    drop(hasty);
    assert_eq!(hears().await, waits(""));
    // One that stays has its answer, and the API was asked for the two of them alone.
    let mut patient = asks(31).await;
    let mut said = String::new();
    patient.read_to_string(&mut said).await.unwrap();
    assert!(said.starts_with("HTTP/1.1 200") && said.contains("message_delta"), "{said}");
    assert_eq!(slow.await.unwrap(), 200);
    assert_eq!(rig.asked.lock().unwrap().len(), 2);
    rig.hub.take().unwrap().stop();
}

/// A turn that was refused as the account is gone, or is shared no more, says so too, and at no quota.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_was_refused_an_account_says_so() {
    let mut rig = Rig::start().await;
    rig.sessions(&[("s_a", "a")]).await;
    let owner = saarthi_client::Hub::at(&format!("http://{}", rig.addr), "t-client").unwrap();
    let r = RevokeAccountRequest { name: "work".into() };
    owner.ask(r, |c, r| async move { c.admin().revoke_account(r).await }).await.unwrap();
    let (status, _, body) = relayed(&rig.addr, "work", "s_a", 1, 0).await;
    let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status, 402, "{error}");
    let error = format!("API Error: 402 {}", error["error"]["message"].as_str().unwrap());
    rig.hub.take().unwrap().stop();
    let db = Db::open(&rig.db()).await.unwrap();
    let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
    let ended = Ended { reason: Reason::Error.into(), error, ..Default::default() };
    let turn = Body::Turn(Turn { id: "t".into(), ended: Some(ended) });
    db.said(&node, "s_a", 5, vec![Fact { body: Some(turn) }]).await.unwrap();
    db.close().await;
    rig.begin();
    let mut c = SessionsClient::connect(format!("http://{}", rig.addr)).await.unwrap();
    let s = c.get(req(GetRequest { session: "s_a".into() })).await.unwrap().into_inner().session.unwrap();
    let at = AtQuota { quota: String::new(), account: "work".into(), until_ms: 0 };
    assert_eq!(s.last_turn.unwrap().at_quota, Some(at));
    rig.hub.take().unwrap().stop();
}

/// An account of the owner's that ana may use as well (ADR-0113): on her machine and on the owner's, up to a quota of her own,
/// and from the moment that it is shared no more by nobody for her, whatever she is at.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_account_is_spent_by_whom_it_is_shared_with_for_as_long_as_it_is() {
    use saarthi_client::Failure;
    let mut rig = Rig::start().await;
    let hub = |rig: &Rig, token: &str| saarthi_client::Hub::at(&format!("http://{}", rig.addr), token).unwrap();
    let owner = hub(&rig, "t-client");
    for name in ["ana", "bo"] {
        let r = OnboardRequest { name: name.into(), role: "member".into() };
        owner.ask(r, |c, r| async move { c.admin().onboard(r).await }).await.unwrap();
    }
    let machine = invite_request::Machine { person: "ana".into(), name: "anabox".into(), replace: false };
    let kind = Some(invite_request::Kind::Machine(machine));
    let ask = InviteRequest { kind, address: "http://hub:7700".into(), ..Default::default() };
    let made = owner.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.unwrap();
    let code = made.link.split('&').find_map(|p| p.strip_prefix("code=")).unwrap().to_string();
    let hash = saarthi_hub::tokens::hash;
    let (client_hash, node_hash) = (hash("sc_ana"), hash("sn_ana"));
    let r = RedeemRequest { code, client_hash, node_hash, ..Default::default() };
    owner.ask(r, |c, r| async move { c.hub().redeem(r).await }).await.unwrap();
    // Two of hers, one on her machine and one on the owner's, and one of the owner's.
    rig.sessions(&[("s_owner", "secret")]).await;
    rig.hub.take().unwrap().stop();
    let db = Db::open(&rig.db()).await.unwrap();
    let node = db.nodes().await.unwrap().remove(0).id;
    let (box_, _) = db.register_node("anabox", "0", 1).await.unwrap();
    for (id, node) in [("s_hers", &box_), ("s_there", &node)] {
        let (none, held) = (Default::default(), Default::default());
        db.record_launch(node, id, "client:anabox", &none, &held, &Default::default()).await.unwrap();
        let s = v1::Session { id: id.into(), harness: "claude-code".into(), started_ms: 1, ..Default::default() };
        db.store_session(node, &s).await.unwrap();
    }
    db.close().await;
    rig.begin();
    let addr = rig.addr.clone();
    let (owner, ana, bo_) = (hub(&rig, "t-client"), hub(&rig, "sc_ana"), "bo".to_string());
    let hers = async |session: &str, most: u64| relayed_by("sn_ana", &addr, "work", session, most, 0).await;
    let there = async |most: u64| relayed(&addr, "work", "s_there", most, 0).await;
    let refused = |(status, headers, body): (u32, Vec<(String, String)>, Vec<u8>), words: &str| {
        let said: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!((status, header(&headers, "x-should-retry")), (402, Some("false")), "{said}");
        assert_eq!(said["error"]["type"], "billing_error");
        assert!(said["error"]["message"].as_str().unwrap().contains(words), "{said}");
    };
    const NOT: &str = "ana may not use the account work any more";
    let share = async |by: &saarthi_client::Hub, person: &str, ends: bool| {
        let r = ShareAccountRequest { name: "work".into(), person: person.into(), ends };
        by.ask(r, |c, r| async move { c.accounts().share(r).await }).await
    };
    let quotas = async |by: &saarthi_client::Hub| {
        by.ask(ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await.unwrap().quotas
    };

    // Not before it is shared; and to share it is the owner's.
    refused(hers("s_hers", 1).await, NOT);
    refused(there(1).await, NOT);
    assert!(matches!(share(&ana, "ana", false).await, Err(Failure::NotFound { .. })));
    assert!(share(&owner, "nobody", false).await.unwrap_err().to_string().contains("no person nobody"));
    let so_far = rig.asked.lock().unwrap().len();
    let now = share(&owner, "ana", false).await.unwrap();
    assert_eq!((now.shared_with, now.can_share), (vec!["ana".to_string()], true));
    assert_eq!((hers("s_hers", 1).await.0, there(1).await.0), (200, 200));
    assert_eq!(rig.asked.lock().unwrap().len(), so_far + 2, "what was refused was asked of nobody");
    // She sees whose it is, and neither with whom it is shared nor that she could do anything to it.
    share(&owner, &bo_, false).await.unwrap();
    let seen =
        ana.ask(ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await.unwrap().accounts;
    let seen = seen.iter().map(|a| (&*a.name, &*a.person, a.shared_with.len(), a.can_set, a.can_share));
    assert_eq!(seen.collect::<Vec<_>>(), [("work", "owner", 0, false, false)]);
    assert!(matches!(share(&ana, "bo", true).await, Err(Failure::Refused { .. })));

    // A quota of hers counts what is for her, on any machine, and what her machine names no session for.
    let secret = quota::Whom::Label(quota::OfLabel { key: "project".into(), value: Some("secret".into()) });
    rig.set_as("", secret, 1e6).await;
    let of_ana = rig.set_as("", quota::Whom::Person("ana".into()), 1e6).await;
    let without = || quota::Whom::Label(quota::OfLabel { key: "project".into(), value: None });
    rig.set_as("", without(), 1e6).await;
    // One that only warns refuses her nothing: it is the owner's to know of, unless it is her own.
    let warns = async |whom: quota::Whom, most: f64| {
        let quota = Quota {
            account: "work".into(),
            whom: Some(whom),
            period: quota::Period::Month.into(),
            most,
            only_warns: true,
            ..Default::default()
        };
        let set = SetQuotaRequest { quota: Some(quota) };
        owner.ask(set, |c, r| async move { c.quotas().set(r).await }).await.unwrap().id
    };
    let only_warns = warns(without(), 100.0).await;
    let her_own = warns(quota::Whom::Person("ana".into()), 9e9).await;
    let seen = |all: &[Quota]| (all.iter().any(|q| q.id == only_warns), all.iter().any(|q| q.id == her_own));
    assert_eq!(seen(&quotas(&owner).await), (true, true));
    assert_eq!(seen(&quotas(&ana).await), (false, true));
    let r = RemoveQuotaRequest { id: her_own.clone() };
    owner.ask(r, |c, r| async move { c.quotas().remove(r).await }).await.unwrap();
    // Nor does a notification tell her: what is said to each is kept till the end.
    let hears = async |by: &saarthi_client::Hub| {
        let mut from = by.calls().unwrap().notifications().subscribe(SubscribeRequest {}).await.unwrap().into_inner();
        let all = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let keep = all.clone();
        tokio::spawn(async move {
            while let Ok(Some(said)) = from.message().await {
                keep.lock().unwrap().push_str(&said.push_json);
            }
        });
        all
    };
    let (owner_heard, ana_heard) = (hears(&owner).await, hears(&ana).await);
    let before = rig.used(&of_ana.id).await;
    hers("s_hers", 100).await;
    there(200).await;
    hers("", 400).await;
    hers("s_unheard", 800).await;
    relayed(&addr, "work", "s_owner", 5000, 0).await;
    relayed(&addr, "work", "", 10_000, 0).await;
    assert_eq!(rig.used(&of_ana.id).await - before, 1504.0, "and one token asked, of each");
    // She sees that one, and the one that a session without a project is under, with her part of it; and no other.
    let mut seen = quotas(&ana).await;
    seen.sort_by(|a, b| a.used.total_cmp(&b.used));
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(
        (seen[0].used, seen[0].yours, seen[0].can_set, &*seen[0].set_by),
        (before + 1504.0, before + 1504.0, false, "")
    );
    assert!(seen[1].used - seen[1].yours >= 10_001.0 - 1000.0, "{seen:?}");
    assert_eq!(quotas(&owner).await.len(), 4);
    for _ in 0..100 {
        if owner_heard.lock().unwrap().contains(&only_warns) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(owner_heard.lock().unwrap().contains("sessions without a project: a quota is used up"));

    // Up to its end and no further, and nobody else with her.
    let most = before + 1504.0 + 1001.0;
    let of_ana = rig.set_as(&of_ana.id, quota::Whom::Person("ana".into()), most).await;
    assert_eq!(there(1000).await.0, 200);
    refused(hers("s_hers", 1).await, "ana has used their");
    refused(hers("", 1).await, "ana has used their");
    assert_eq!(relayed(&addr, "work", "s_owner", 1, 0).await.0, 200);

    let said = ana_heard.lock().unwrap().clone();
    assert!(said.contains(&of_ana.id) && !said.contains(&only_warns), "{said}");

    // It ends while an answer is written, and another waits for its turn behind it: that one is written to its end, and
    // nothing after it.
    rig.set_as(&of_ana.id, quota::Whom::Person("ana".into()), most + 1500.0).await;
    let written = tokio::spawn({
        let addr = addr.clone();
        async move { relayed_by("sn_ana", &addr, "work", "s_hers", 1000, 700).await }
    });
    tokio::time::sleep(Duration::from_millis(250)).await;
    let waits = tokio::spawn({
        let addr = addr.clone();
        async move { relayed(&addr, "work", "s_there", 1000, 0).await }
    });
    tokio::time::sleep(Duration::from_millis(250)).await;
    let so_far = rig.asked.lock().unwrap().len();
    share(&owner, "ana", true).await.unwrap();
    assert_eq!(written.await.unwrap().0, 200);
    refused(waits.await.unwrap(), NOT);
    refused(hers("s_hers", 1).await, NOT);
    refused(there(1).await, NOT);
    assert_eq!(rig.asked.lock().unwrap().len(), so_far);
    assert!(quotas(&ana).await.is_empty());
    assert_eq!(relayed(&addr, "work", "s_owner", 1, 0).await.0, 200);

    // Shared again it goes on; and with her it ends, on the owner's machine too, over a restart.
    share(&owner, "ana", false).await.unwrap();
    assert_eq!(there(1).await.0, 200);
    // How full it is she sees, and what of that is hers; all else is one number, whoever's and whatever it was.
    for (credential, session, week) in
        [("t-node", "s_owner", 10.0), ("sn_ana", "s_hers", 30.0), ("t-node", "", 33.0), ("t-node", "s_owner", 34.0)]
    {
        let body = serde_json::json!({"max_tokens": 1, "week": week});
        assert_eq!(asked(credential, &addr, "work", session, 0, body).await.0, 200);
    }
    let week = async |by: &saarthi_client::Hub| {
        let all = by.ask(ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await.unwrap().windows;
        let w = all.into_iter().next().unwrap();
        let of = w.projects.into_iter().map(|p| (p.name, p.used)).collect::<Vec<_>>();
        (w.used, of, [w.elsewhere, w.unknown, w.others], w.people)
    };
    let ((all, of, [elsewhere, unknown, _], whose), (hers_all, hers_of, hers_not, of_whom)) =
        (week(&owner).await, week(&ana).await);
    // Whose account it is hears how much of it each has used, and she nothing of that.
    let whose: std::collections::HashMap<_, _> = whose.into_iter().map(|p| (p.name, p.used)).collect();
    assert_eq!((whose.len(), of_whom), (2, vec![]));
    assert!((whose["ana"] - hers_of[0].1).abs() < 1e-6 && whose["owner"] > 20.0, "{whose:?} {of:?}");
    assert_eq!((all, hers_all, of.len(), hers_of.len()), (34.0, 34.0, 2, 1));
    assert_eq!((of[0].0.as_deref(), &of[1]), (Some("secret"), &hers_of[0]));
    assert!(of[0].1 > 20.0 && hers_of[0].1 > 3.0 && unknown > 1.0, "{of:?} {unknown}");
    assert_eq!(hers_not[..2], [0.0, 0.0]);
    assert!((hers_not[2] - (of[0].1 + elsewhere + unknown)).abs() < 1e-6, "{hers_not:?}");
    let off = OffboardRequest { name: "ana".into() };
    owner.ask(off, |c, r| async move { c.admin().offboard(r).await }).await.unwrap();
    refused(there(1).await, NOT);
    rig.restart();
    refused(relayed(&rig.addr, "work", "s_there", 1, 0).await, NOT);
    let owner = hub(&rig, "t-client");
    let all =
        owner.ask(ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await.unwrap().accounts;
    assert_eq!(all.iter().find(|a| a.name == "work").unwrap().shared_with, ["bo"]);
    // An account that is gone is refused in the same way, and not asked for again.
    let r = RevokeAccountRequest { name: "work".into() };
    owner.ask(r, |c, r| async move { c.admin().revoke_account(r).await }).await.unwrap();
    refused(relayed(&rig.addr, "work", "s_owner", 1, 0).await, "the hub has the account work no more");
    rig.hub.take().unwrap().stop();
}
