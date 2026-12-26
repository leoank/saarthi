//! Phase 2 step 3 end to end on loopback (ADR-0039, ADR-0042): a hub holding two named
//! Claude tokens lists them by name with their dates and never their values; a spawn runs
//! under the node's own login until the node has a default, then under the default, or
//! under a token picked or the own login picked; an unknown token is refused before the
//! node is asked; a resume keeps the token the session last ran under; the account windows
//! a session's stream reports land on its token; expiry is set by hand and cleared; an
//! account's default model is what a spawn or resume under it that picks none runs on. Usage
//! probes (ADR-0043) keep every account's windows fresh without listing a session, and only
//! a node that runs headless sessions takes them. No token's value leaves the hub
//! (ADR-0051): a session under one holds a dummy, in auto mode, and its API requests reach
//! the API through the node and the hub, which adds the token and records the answer's
//! windows.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::{HubProc, fake_claude_api, own_id, req, start_spawning_node, through_socket};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::Session;
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(30);
/// A hub that probes the accounts through `test-node`: often, so that a test sees it; a second round may
/// come.
fn start_probing(dir: &std::path::Path) -> (HubProc, String) {
    let accounts = saarthi_hub::accounts::Accounts::parse(TOKENS).unwrap();
    let cfg = saarthi_hub::config::Config { accounts, ..common::config(&dir.join("hub.db")) };
    HubProc::start_as(cfg, "127.0.0.1:0", Some(("test-node".into(), Duration::from_secs(4))))
}

const TOKENS: &str = "work tok-work\npersonal tok-personal\n";
const YEAR_MS: i64 = 365 * 24 * 3600 * 1000;

/// Records the token, API socket and arguments it was started with, then answers each `user`
/// line with the rate-limit event claude streams and a `result`; exits on EOF.
const FAKE: &str = r#"#!/bin/sh
echo "token=${CLAUDE_CODE_OAUTH_TOKEN:-none} socket=${ANTHROPIC_UNIX_SOCKET:-none} args=$*" >> LOG
while IFS= read -r line; do
  case "$line" in
    *'"type":"user"'*)
      echo '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","unifiedWindows":{"five_hour":{"utilization":0.39,"resetsAt":1792255200},"seven_day":{"utilization":0.17,"resetsAt":1792753200}}}}'
      echo '{"type":"result","subtype":"success"}' ;;
  esac
done
"#;

async fn connected(c: &mut ControlServiceClient<Channel>) -> Node {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn session(c: &mut ControlServiceClient<Channel>, id: &str, ended: bool) -> Session {
    for _ in 0..250 {
        let all = c
            .list_sessions(req(ListSessionsRequest {
                node_id: String::new(),
                include_ended: true,
                ..Default::default()
            }))
            .await
            .unwrap()
            .into_inner()
            .sessions;
        if let Some(s) = all.into_iter().find(|s| s.id == id && s.ended_ms.is_some() == ended) {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("session {id} never showed with ended={ended}");
}

/// One start of the fake claude: its token, its API socket and its arguments.
#[derive(Debug, Clone)]
struct Start {
    token: String,
    socket: String,
    args: String,
}

/// The starts the fake claude has logged so far.
fn starts(log: &std::path::Path) -> Vec<Start> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("token=")?;
            let (token, rest) = rest.split_once(" socket=")?;
            let (socket, args) = rest.split_once(" args=")?;
            Some(Start { token: token.to_string(), socket: socket.to_string(), args: args.to_string() })
        })
        .collect()
}

async fn nth_start(log: &std::path::Path, n: usize) -> Start {
    for _ in 0..250 {
        if let Some(t) = starts(log).get(n) {
            return t.clone();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("start {n} never reached the fake claude");
}

/// What is not the API's `/v1/`, some of it by what whoever sends it on makes of the path.
const OUTSIDE: [&str; 12] = [
    "/api/oauth/profile",
    "/v1",
    "/v1/../api/oauth/profile",
    "/v1/x/../../api/oauth/profile",
    "/v1/%2e%2e/api/oauth/profile",
    "/v1/.%2E/api/oauth/profile",
    "/v1/..%2fapi/oauth/profile",
    "/v1/%252e%252e/api/oauth/profile",
    "/v1/..\\api\\oauth\\profile",
    "/v1/%5c..%5capi",
    "/v1/..",
    "/v1/./messages",
];

/// A start under one of the hub's tokens: the dummy, auto mode, and a socket through which
/// a request reaches the API with the token the hub holds under that name.
async fn under_hub_token(start: &Start, value: &str) {
    assert_eq!(start.token, "saarthi-proxied", "{start:?}");
    assert!(start.args.contains("--permission-mode auto"), "{start:?}");
    let (status, json) = through_socket(std::path::Path::new(&start.socket), "/v1/messages?beta=true").await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(json["auth"], format!("Bearer {value}"));
    assert_eq!(json["x_api_key"], false);
    assert_eq!(json["path"], "/v1/messages?beta=true");
    assert_eq!(json["body"], "hello");
    // Nothing outside the inference API.
    for path in OUTSIDE {
        let (status, _) = through_socket(std::path::Path::new(&start.socket), path).await;
        // What is no path at all the node's own server turns away.
        assert!(status.contains("403") || status.contains("400"), "{path}: {status}");
    }
}

/// A start under the node's own login: no dummy, no socket.
fn own_login(start: &Start) {
    assert_eq!((start.token.as_str(), start.socket.as_str()), ("none", "none"), "{start:?}");
}

async fn tokens(c: &mut ControlServiceClient<Channel>) -> Vec<ClaudeToken> {
    c.list_claude_tokens(req(ListClaudeTokensRequest {})).await.unwrap().into_inner().tokens
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_run_under_named_tokens_chosen_or_by_default_and_report_their_usage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("starts.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let claude_dir = dir.path().join(".claude");

    let (hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", TOKENS, &fake_claude_api().await);
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &claude_dir,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    assert_eq!(node.default_claude_token, "");
    let cwd = root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned();
    let spawn = |claude_token: Option<&str>| SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: "hello".into(),
        model: String::new(),
        create: false,
        permission_mode: String::new(),
        profile: String::new(),
        claude_token: claude_token.map(str::to_string),
        labels: Default::default(),
    };

    // Names and dates, never values.
    let listed = tokens(&mut c).await;
    assert_eq!(listed.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["personal", "work"]);
    let work = &listed[1];
    assert_eq!(work.expires_ms, work.first_seen_ms + YEAR_MS);
    assert!(!work.expiry_set);
    assert_eq!(work.usage_ms, 0);
    assert!(!format!("{listed:?}").contains("tok-"));

    // No default yet: the node's own login.
    let r = c.spawn(req(spawn(None))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    own_login(&nth_start(&log, 0).await);
    assert_eq!(session(&mut c, &r.session_id, false).await.account, "");
    // The hub says who launched it (ADR-0082).
    assert_eq!(session(&mut c, &r.session_id, false).await.launched_by, "client:test-client");

    // A default: every spawn that picks nothing runs under it.
    let unknown = c
        .set_default_claude_token(req(SetDefaultClaudeTokenRequest { node_id: node.id.clone(), name: "nope".into() }))
        .await
        .unwrap_err();
    assert_eq!(unknown.code(), tonic::Code::NotFound);
    c.set_default_claude_token(req(SetDefaultClaudeTokenRequest { node_id: node.id.clone(), name: "work".into() }))
        .await
        .unwrap();
    assert_eq!(connected(&mut c).await.default_claude_token, "work");
    let by_default = c.spawn(req(spawn(None))).await.unwrap().into_inner();
    assert!(by_default.ok, "{}", by_default.error);
    under_hub_token(&nth_start(&log, 1).await, "tok-work").await;
    assert_eq!(session(&mut c, &by_default.session_id, false).await.account, "work");

    // Picked: another token, or the own login despite the default.
    let picked = c.spawn(req(spawn(Some("personal")))).await.unwrap().into_inner();
    assert!(picked.ok, "{}", picked.error);
    under_hub_token(&nth_start(&log, 2).await, "tok-personal").await;
    let own = c.spawn(req(spawn(Some("")))).await.unwrap().into_inner();
    assert!(own.ok, "{}", own.error);
    own_login(&nth_start(&log, 3).await);

    // An unknown token is refused by the hub; nothing starts.
    let err = c.spawn(req(spawn(Some("nope")))).await.unwrap_err();
    assert_eq!(err.code(), tonic::Code::FailedPrecondition);
    assert!(err.message().contains("nope"), "{}", err.message());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(starts(&log).len(), 4);

    // The default session's stream reported the account's windows: they are work's.
    let mut seen = None;
    for _ in 0..250 {
        let t = tokens(&mut c).await;
        if t[0].usage_ms > 0 && t[1].usage_ms > 0 {
            seen = Some(t);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = seen.expect("work's usage");
    // From the session's rate_limit_event, or the API's headers the hub relayed.
    let windows = (t[1].five_hour_pct, t[1].five_hour_resets_s, t[1].seven_day_pct, t[1].seven_day_resets_s);
    assert!(
        windows == (Some(39.0), Some(1792255200), Some(17.0), Some(1792753200))
            || windows == (Some(57.0), Some(1794670200), Some(13.0), Some(1795172400)),
        "{windows:?}"
    );
    // The answers the hub relayed carry the account's windows: personal's, which no
    // session's stream reported, come from those headers.
    assert_eq!(
        (t[0].five_hour_pct, t[0].five_hour_resets_s, t[0].seven_day_pct, t[0].seven_day_resets_s),
        (Some(57.0), Some(1794670200), Some(13.0), Some(1795172400))
    );

    // A resume keeps the token the session last ran under, unless another is picked.
    let id = by_default.session_id.clone();
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, &cwd, &own_id(&mut c, &id).await);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(&transcript, "").unwrap();
    let kill = |id: &str| KillRequest { node_id: node.id.clone(), session_id: id.to_string() };
    assert!(c.kill(req(kill(&id))).await.unwrap().into_inner().ok);
    session(&mut c, &id, true).await;
    let resume = |claude_token: Option<&str>| ResumeRequest {
        node_id: node.id.clone(),
        session_id: id.clone(),
        prompt: "go on".into(),
        model: String::new(),
        claude_token: claude_token.map(str::to_string),
    };
    let r = c.resume(req(resume(None))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    under_hub_token(&nth_start(&log, 4).await, "tok-work").await;
    assert!(c.kill(req(kill(&id))).await.unwrap().into_inner().ok);
    session(&mut c, &id, true).await;
    let r = c.resume(req(resume(Some("personal")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    under_hub_token(&nth_start(&log, 5).await, "tok-personal").await;
    assert_eq!(session(&mut c, &id, false).await.account, "personal");
    // Kept through a resume.
    assert_eq!(session(&mut c, &id, false).await.launched_by, "client:test-client");

    // A default model per account (ADR-0079): a spawn or resume under it that picks no
    // model runs on it; one that picks a model, or runs under another account or the own
    // login, does not.
    let bad = c
        .set_claude_token_model(req(SetClaudeTokenModelRequest { name: "work".into(), model: "opus; rm".into() }))
        .await
        .unwrap_err();
    assert_eq!(bad.code(), tonic::Code::InvalidArgument);
    let missing = c
        .set_claude_token_model(req(SetClaudeTokenModelRequest { name: "nope".into(), model: "opus".into() }))
        .await
        .unwrap_err();
    assert_eq!(missing.code(), tonic::Code::NotFound);
    let set = c
        .set_claude_token_model(req(SetClaudeTokenModelRequest { name: "work".into(), model: "opus".into() }))
        .await
        .unwrap()
        .into_inner()
        .tokens;
    assert_eq!((set[0].default_model.as_str(), set[1].default_model.as_str()), ("", "opus"));
    let model =
        |start: &Start| start.args.split_once("--model ").map(|(_, m)| m.split(' ').next().unwrap().to_string());
    let r = c.spawn(req(spawn(None))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(model(&nth_start(&log, 6).await).as_deref(), Some("opus"));
    let r = c.spawn(req(SpawnRequest { model: "haiku".into(), ..spawn(None) })).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(model(&nth_start(&log, 7).await).as_deref(), Some("haiku"));
    let r = c.spawn(req(spawn(Some("personal")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(model(&nth_start(&log, 8).await), None);
    let r = c.spawn(req(spawn(Some("")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(model(&nth_start(&log, 9).await), None);
    assert!(c.kill(req(kill(&id))).await.unwrap().into_inner().ok);
    session(&mut c, &id, true).await;
    let r = c.resume(req(resume(Some("work")))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    assert_eq!(model(&nth_start(&log, 10).await).as_deref(), Some("opus"));
    let cleared = c
        .set_claude_token_model(req(SetClaudeTokenModelRequest { name: "work".into(), model: String::new() }))
        .await
        .unwrap()
        .into_inner()
        .tokens;
    assert_eq!(cleared[1].default_model, "");

    // Expiry by hand, then cleared.
    let at = 1_900_000_000_000;
    let set = c
        .set_claude_token_expiry(req(SetClaudeTokenExpiryRequest { name: "work".into(), expires_ms: at }))
        .await
        .unwrap()
        .into_inner()
        .tokens;
    assert_eq!((set[1].expires_ms, set[1].expiry_set), (at, true));
    let cleared = c
        .set_claude_token_expiry(req(SetClaudeTokenExpiryRequest { name: "work".into(), expires_ms: 0 }))
        .await
        .unwrap()
        .into_inner()
        .tokens;
    assert_eq!((cleared[1].expires_ms, cleared[1].expiry_set), (cleared[1].first_seen_ms + YEAR_MS, false));
    let missing = c
        .set_claude_token_expiry(req(SetClaudeTokenExpiryRequest { name: "nope".into(), expires_ms: at }))
        .await
        .unwrap_err();
    assert_eq!(missing.code(), tonic::Code::NotFound);
    hub.stop();
}

/// A running session moves to another account between two of its API requests, through the
/// same socket, with no restart (ADR-0086, EXP-20261214-rkr4j5); an ended one resumes under
/// the account it was moved to; one under the machine's own login, and an unknown token, are
/// refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_switches_account_between_requests_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(root.join("repo")).unwrap();
    let log = dir.path().join("starts.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let claude_dir = dir.path().join(".claude");
    let (hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", TOKENS, &fake_claude_api().await);
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &claude_dir,
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = connected(&mut c).await;
    let cwd = root.canonicalize().unwrap().join("repo").to_string_lossy().into_owned();
    let spawn = |claude_token: &str| SpawnRequest {
        node_id: node.id.clone(),
        cwd: cwd.clone(),
        prompt: "hello".into(),
        claude_token: Some(claude_token.to_string()),
        ..Default::default()
    };
    let switch = |id: &str, to: &str| SwitchAccountRequest {
        node_id: node.id.clone(),
        session_id: id.to_string(),
        claude_token: to.to_string(),
    };

    let r = c.spawn(req(spawn("work"))).await.unwrap().into_inner();
    assert!(r.ok, "{}", r.error);
    let id = r.session_id.clone();
    let start = nth_start(&log, 0).await;
    under_hub_token(&start, "tok-work").await;
    session(&mut c, &id, false).await;

    // Moved: the next request through the same socket goes under personal; one process.
    let moved = c.switch_account(req(switch(&id, "personal"))).await.unwrap().into_inner();
    assert!(moved.ok, "{}", moved.error);
    under_hub_token(&start, "tok-personal").await;
    assert_eq!(starts(&log).len(), 1);
    assert_eq!(session(&mut c, &id, false).await.account, "personal");

    // An unknown token, and an empty name, are the hub's to refuse.
    let unknown = c.switch_account(req(switch(&id, "nope"))).await.unwrap_err();
    assert_eq!(unknown.code(), tonic::Code::FailedPrecondition);
    let empty = c.switch_account(req(switch(&id, ""))).await.unwrap_err();
    assert_eq!(empty.code(), tonic::Code::InvalidArgument);

    // A session under the machine's own login has its credential inside claude.
    let own = c.spawn(req(spawn(""))).await.unwrap().into_inner();
    assert!(own.ok, "{}", own.error);
    session(&mut c, &own.session_id, false).await;
    let refused = c.switch_account(req(switch(&own.session_id, "work"))).await.unwrap().into_inner();
    assert!(!refused.ok);
    assert!(refused.error.contains("own login"), "{}", refused.error);

    // Ended: it resumes under the account it was moved to.
    let transcript = saarthi_node::sessions::transcript_path(&claude_dir, &cwd, &own_id(&mut c, &id).await);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(&transcript, "").unwrap();
    assert!(
        c.kill(req(KillRequest { node_id: node.id.clone(), session_id: id.clone() })).await.unwrap().into_inner().ok
    );
    session(&mut c, &id, true).await;
    let later = c.switch_account(req(switch(&id, "work"))).await.unwrap().into_inner();
    assert!(later.ok && later.note.contains("resumes under work"), "{later:?}");
    let r = c
        .resume(req(ResumeRequest {
            node_id: node.id.clone(),
            session_id: id.clone(),
            prompt: "go on".into(),
            ..Default::default()
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(r.ok, "{}", r.error);
    // By what it says and not by its place: the one of the own login may write its line only now.
    nth_start(&log, 2).await;
    let resumed = starts(&log).into_iter().find(|s| s.args.contains("--resume")).expect("the resumed one");
    under_hub_token(&resumed, "tok-work").await;
    // The relay recorded which account served each answer, by its request id (item 22):
    // work, then personal after the switch, then work again after the resume.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", dir.path().join("hub.db").display())).await.unwrap();
    let mut served: Vec<(String, String)> = Vec::new();
    // Written down beside the answer, which does not wait for it.
    for _ in 0..500 {
        served = sqlx::query_as(
            "SELECT account, session_id FROM answer_accounts WHERE node_id = ?1 ORDER BY time_ms, rowid",
        )
        .bind(&node.id)
        .fetch_all(&pool)
        .await
        .unwrap();
        if served.len() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let of = ["work", "personal", "work"].map(|account| (account.to_string(), id.clone()));
    assert_eq!(served, of, "one per answer, under the account that served it, of the session that asked");
    // And what each answer said of the account's windows, with whose it was.
    let mut told: Vec<(String, String, i64, String)> = Vec::new();
    for _ in 0..500 {
        told = sqlx::query_as(
            "SELECT DISTINCT account, window, pct, session_id FROM readings WHERE pct IN (57, 13) ORDER BY account, pct",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        if told.len() >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let said = |account: &str, window: &str, pct| (account.to_string(), window.to_string(), pct, id.clone());
    let both = |account| [said(account, "seven_day", 13), said(account, "five_hour", 57)];
    assert_eq!(told, [both("personal"), both("work")].concat());
    hub.stop();
}

/// What an answer costs is its session's, so a node names none of another's; of its own it may name one that the hub
/// has yet to hear of.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_asks_the_api_in_its_own_sessions_alone() {
    use saarthi_proto::node::v2::{ClaudeApiHead, ClaudeApiRequest, node_service_client::NodeServiceClient};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start_relaying(&path, "127.0.0.1:0", TOKENS, &fake_claude_api().await);
    let _node = common::start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let own = connected(&mut c).await.id;
    let db = saarthi_hub::db::Db::open(&path).await.unwrap();
    let (other, _) = db.register_node("other", "0", 1).await.unwrap();
    for (node, id) in [(&own, "s_own"), (&other, "s_other")] {
        let s = Session { id: id.into(), harness: "h".into(), started_ms: 1, ..Default::default() };
        db.store_session(node, &s).await.unwrap();
    }
    let mut api = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    for (session, allowed) in [("s_own", true), ("s_new", true), ("", true), ("s_other", false)] {
        let head = ClaudeApiHead {
            account: "work".into(),
            method: "POST".into(),
            path: "/v1/messages".into(),
            session: session.into(),
            ..Default::default()
        };
        let first = ClaudeApiRequest { head: Some(head), body: b"hello".to_vec() };
        let mut request = tonic::Request::new(tokio_stream::iter([first]));
        request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
        let code = api.claude_api(request).await.map(|_| ()).map_err(|e| e.code());
        assert_eq!(code, if allowed { Ok(()) } else { Err(tonic::Code::PermissionDenied) }, "{session}");
    }
    // Nor anything of an account but the API, whatever a node hands on: here nothing stands before the hub.
    for path in OUTSIDE.into_iter().chain([
        "/v1/.\t./api/oauth/profile",
        "/v1/messages#/../x",
        "v1/messages",
        "@example.com/v1/x",
    ]) {
        let head =
            ClaudeApiHead { account: "work".into(), method: "POST".into(), path: path.into(), ..Default::default() };
        let mut request =
            tonic::Request::new(tokio_stream::iter([ClaudeApiRequest { head: Some(head), body: vec![] }]));
        request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
        let code = api.claude_api(request).await.map(|_| ()).map_err(|e| e.code());
        assert_eq!(code, Err(tonic::Code::PermissionDenied), "{path:?}");
    }
    hub.stop();
}

/// Answers a `-p` probe at once: records the token and whether it has an API socket,
/// streams the windows and a result.
const PROBE_FAKE: &str = r#"#!/bin/sh
echo "probe ${CLAUDE_CODE_OAUTH_TOKEN:-none} ${ANTHROPIC_UNIX_SOCKET:+socket} $(basename "$CLAUDE_CONFIG_DIR")" >> LOG
echo '{"type":"system","subtype":"init"}'
echo '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","unifiedWindows":{"five_hour":{"utilization":0.04,"resetsAt":1792255200},"seven_day":{"utilization":0.36,"resetsAt":1792753200}}}}'
echo '{"type":"result","subtype":"success","is_error":false}'
"#;

#[tokio::test(flavor = "multi_thread")]
async fn usage_probes_keep_every_account_fresh_without_listing_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let log = dir.path().join("probes.log");
    let fake = dir.path().join("claude");
    std::fs::write(&fake, PROBE_FAKE.replace("LOG", &format!("'{}'", log.display()))).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (hub, addr) = start_probing(dir.path());
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &dir.path().join(".claude"),
        HOLD,
        &fake.to_string_lossy(),
        std::slice::from_ref(&root),
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let mut both = None;
    for _ in 0..250 {
        let t = tokens(&mut c).await;
        if t.iter().all(|t| t.usage_ms > 0) {
            both = Some(t);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = both.expect("both accounts probed");
    for t in &t {
        assert_eq!((t.five_hour_pct, t.seven_day_pct), (Some(4.0), Some(36.0)), "{}", t.name);
    }
    // Each with the dummy and a socket to the hub (ADR-0051), in a config directory of its
    // own, and nothing listed.
    let mut lines: Vec<String> = std::fs::read_to_string(&log).unwrap().lines().map(str::to_string).collect();
    lines.sort();
    lines.dedup();
    assert_eq!(lines, ["probe saarthi-proxied socket claude"]);
    let sessions = c
        .list_sessions(req(ListSessionsRequest { node_id: String::new(), include_ended: true, ..Default::default() }))
        .await
        .unwrap()
        .into_inner()
        .sessions;
    assert!(sessions.is_empty(), "{sessions:?}");
    // The probe's directory is gone.
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("saarthi-probe-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_without_spawn_roots_takes_no_probes() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = start_probing(dir.path());
    // The stand-in that would answer a probe, so only the missing roots can stop one.
    let fake = dir.path().join("claude");
    std::fs::write(&fake, PROBE_FAKE.replace("LOG", &format!("'{}'", dir.path().join("probes.log").display())))
        .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _node = start_spawning_node(
        &addr,
        "t-node",
        &dir.path().join(".claude"),
        HOLD,
        &fake.to_string_lossy(),
        &[],
        Default::default(),
    )
    .await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    connected(&mut c).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(tokens(&mut c).await.iter().all(|t| t.usage_ms == 0));
    hub.stop();
}

/// A session started at the node's terminal (ADR-0046): `saarthi run` asks the node over its
/// wrapper socket, the node asks the hub, and the program runs under the node's default
/// account, one named, or the machine's own login; a name the hub does not hold stops it.
/// The node answers with the name and a socket, never the token (ADR-0051), and serves the
/// socket for as long as the wrapper that named it in its hello is connected.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_session_runs_under_the_node_default_or_a_named_account() {
    use saarthi_node::run::{Account, account_token};
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", TOKENS, &fake_claude_api().await);
    let node = common::start_node(&addr, "t-node", &dir.path().join(".claude"), HOLD).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let id = connected(&mut c).await.id;

    // The node's daemon, as `saarthi-node serve` runs it, with --hub and without.
    let daemon = |name: &str, hub| {
        let wrappers = saarthi_node::wrapper::Wrappers::new(node.sessions.clone(), node.pending.clone(), hub);
        let socket = dir.path().join(name).join("node.sock");
        tokio::spawn(wrappers.clone().serve(saarthi_node::wrapper::Wrappers::bind(&socket).unwrap()));
        (wrappers, socket)
    };
    let ask_at = |socket: &std::path::Path, account: Account| {
        let socket = socket.to_path_buf();
        async move { tokio::task::spawn_blocking(move || account_token(&socket, &account)).await.unwrap() }
    };

    // Without a hub the node has nothing to give: the own login, and a name is refused.
    let (_alone, alone) = daemon("alone", None);
    assert_eq!(ask_at(&alone, Account::NodeDefault).await.unwrap(), None);
    assert!(ask_at(&alone, Account::Named("work".into())).await.is_err());

    let hub_client = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let (wrappers, socket) = daemon("w", Some(hub_client));
    let ask = |account| ask_at(&socket, account);
    // No default yet: the own login.
    assert_eq!(ask(Account::NodeDefault).await.unwrap(), None);
    c.set_default_claude_token(req(SetDefaultClaudeTokenRequest { node_id: id.clone(), name: "work".into() }))
        .await
        .unwrap();
    let dir_of = |s: &str| std::path::Path::new(s).parent().unwrap().to_path_buf();
    let work = ask(Account::NodeDefault).await.unwrap().unwrap();
    assert_eq!((work.name.as_str(), work.model.as_str()), ("work", ""));
    let default_api = work.api;
    assert_eq!(dir_of(&default_api), saarthi_node::claude_api::host_socket_dir());
    let personal = ask(Account::Named("personal".into())).await.unwrap().unwrap();
    assert_eq!(personal.name, "personal");
    let api = personal.api;
    assert_ne!(api, default_api);

    // The account's default model comes with it (ADR-0079), for `saarthi run` to give as
    // ANTHROPIC_MODEL.
    c.set_claude_token_model(req(SetClaudeTokenModelRequest { name: "work".into(), model: "opus".into() }))
        .await
        .unwrap();
    assert_eq!(ask(Account::NodeDefault).await.unwrap().unwrap().model, "opus");
    assert_eq!(ask(Account::Named("personal".into())).await.unwrap().unwrap().model, "");

    // The wrapper's hello names the socket: the daemon serves it, through the hub, while the
    // wrapper is connected.
    {
        use tokio::io::AsyncWriteExt;
        let api = std::path::PathBuf::from(&api);
        assert!(!api.exists(), "nothing listens before the hello");
        let mut wrapper = tokio::net::UnixStream::connect(&socket).await.unwrap();
        let hello = serde_json::json!({
            "type": "hello", "pid": 4243, "claude_token": "personal", "api_socket": api,
        });
        wrapper.write_all(format!("{hello}\n").as_bytes()).await.unwrap();
        for _ in 0..250 {
            if api.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let (status, json) = through_socket(&api, "/v1/messages").await;
        assert!(status.contains("200"), "{status}");
        assert_eq!(json["auth"], "Bearer tok-personal");
        // It has told of no session yet; the next request is of the one it is in then.

        // Moved to work (ADR-0086): the next request through the same socket goes under it,
        // and the wrapper is told, to name it in its next hello.
        let record = saarthi_node::registry::Record {
            pid: 4243,
            session_id: "s-wrapped".into(),
            cwd: "/w".into(),
            started_at: 1,
            status: "idle".into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        node.sessions.apply_registry(std::slice::from_ref(&record)).await;
        wrappers.switch_account("s-wrapped", "work").await.unwrap();
        let (_, json) = through_socket(&api, "/v1/messages").await;
        assert_eq!(json["auth"], "Bearer tok-work");
        let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", dir.path().join("hub.db").display())).await.unwrap();
        let mut of: Vec<(String, String)> = Vec::new();
        for _ in 0..500 {
            of = sqlx::query_as("SELECT account, session_id FROM answer_accounts ORDER BY time_ms, rowid")
                .fetch_all(&db)
                .await
                .unwrap();
            if of.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(of, [("personal", ""), ("work", "s-wrapped")].map(|(a, s)| (a.to_string(), s.to_string())));
        let mut told = String::new();
        {
            use tokio::io::AsyncBufReadExt;
            let mut lines = tokio::io::BufReader::new(&mut wrapper);
            tokio::time::timeout(Duration::from_secs(5), lines.read_line(&mut told)).await.unwrap().unwrap();
        }
        assert_eq!(told.trim(), r#"{"type":"account","name":"work"}"#);
        // The node reports the session under its new account.
        let mut recorded = String::new();
        for _ in 0..250 {
            recorded = session(&mut c, "s-wrapped", false).await.account;
            if recorded == "work" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(recorded, "work");
        drop(wrapper);
        for _ in 0..250 {
            if !api.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!api.exists(), "the socket goes with the wrapper's connection");
    }
    assert_eq!(ask(Account::OwnLogin).await.unwrap(), None);
    let unknown = ask(Account::Named("nope".into())).await.unwrap_err();
    assert!(format!("{unknown:#}").contains("no account named nope"), "{unknown:#}");

    // A wrong node token gets nothing.
    let refused = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-wrong".into())
        .account(None)
        .await
        .unwrap_err();
    assert!(refused.contains("unknown node token"), "{refused}");

    // The session the wrapper starts is recorded under its account, and keeps it when the
    // node reports it again without one (a restarted node that has not heard from it yet).
    node.sessions.set_wrapped(4242, true, "personal").await;
    let record = saarthi_node::registry::Record {
        pid: 4242,
        session_id: "s-term".into(),
        cwd: "/w".into(),
        started_at: 1,
        status: "idle".into(),
        messaging_socket_path: String::new(),
        claude_dir: None,
        profile: String::new(),
    };
    node.sessions.apply_registry(std::slice::from_ref(&record)).await;
    assert_eq!(session(&mut c, "s-term", false).await.account, "personal");
    // Started at the node's terminal: the node's.
    assert_eq!(session(&mut c, "s-term", false).await.launched_by, "node:test-node");
    node.sessions.set_wrapped(4242, false, "").await;
    node.sessions.apply_registry(&[record]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(session(&mut c, "s-term", false).await.account, "personal");
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn each_account_lists_its_models_from_the_models_api() {
    let dir = tempfile::tempdir().unwrap();
    let (_hub, addr) =
        HubProc::start_relaying(&dir.path().join("hub.db"), "127.0.0.1:0", TOKENS, &fake_claude_api().await);
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();

    let list = |name: &str| req(ListModelsRequest { claude_token: name.into() });
    let personal = c.list_models(list("personal")).await.unwrap().into_inner();
    assert_eq!(personal.claude_token, "personal");
    let ids: Vec<&str> = personal.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["claude-opus-5-6"], "active models only");
    let m = &personal.models[0];
    assert_eq!(m.display_name, "Bearer tok-personal", "asked with that account's token");
    assert_eq!((m.line.as_str(), m.efforts.clone()), ("opus", vec!["low".to_string(), "max".to_string()]));

    // None named: the first account the client may see.
    let first = c.list_models(list("")).await.unwrap().into_inner();
    assert_eq!(first.claude_token, "personal");
    let err = c.list_models(list("nobody")).await.unwrap_err();
    assert!(matches!(err.code(), tonic::Code::NotFound | tonic::Code::PermissionDenied), "{err:?}");
}

/// What a client launched is its person's by its name. So nobody takes the name of what was another's, revoked or not, and
/// sees with it what that one did; one's own comes back.
#[tokio::test]
async fn nobody_takes_the_name_of_what_was_anothers() {
    use saarthi_hub::people::{Kind, add_token, onboard, revoke_token};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let hub = saarthi_hub::node_service::Hub::build(common::config(&path)).await.unwrap();
    onboard(&hub, "ana", "member", "test").await.unwrap();
    let (node, _) = hub.db.register_node("test-node", "0", 1).await.unwrap();
    let none = Default::default();
    hub.db.record_launch(&node, "s1", "client:laptop", &none, &Default::default(), &Default::default()).await.unwrap();
    let s = saarthi_proto::event::v1::Session {
        id: "s1".into(),
        harness: "claude-code".into(),
        cwd: "/w".into(),
        started_ms: 1,
        ..Default::default()
    };
    hub.db.store_session(&node, &s).await.unwrap();
    let (id, _) = add_token(&hub, Kind::Client, "laptop", "owner", "", "", "test").await.unwrap();
    revoke_token(&hub, &id, false, "test").await.unwrap();
    // One whose line is gone from the token file too, and a machine.
    hub.db.record_launch(&node, "s2", "client:old", &none, &Default::default(), &Default::default()).await.unwrap();
    hub.db.store_session(&node, &saarthi_proto::event::v1::Session { id: "s2".into(), ..s }).await.unwrap();
    for (kind, name) in [(Kind::Client, "laptop"), (Kind::Client, "old"), (Kind::Node, "test-node")] {
        if name == "test-node" {
            let file = hub.node_tokens.holders().into_iter().find(|(_, h)| h.name == name).unwrap().1;
            revoke_token(&hub, &file.id, false, "test").await.unwrap();
        }
        let taken = add_token(&hub, kind, name, "ana", "", "", "test").await;
        assert_eq!(taken.unwrap_err().code(), tonic::Code::AlreadyExists, "{name}");
    }
    add_token(&hub, Kind::Client, "laptop", "owner", "", "", "test").await.unwrap();
}
