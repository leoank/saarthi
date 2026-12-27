//! Push to the phone (ADR-0008, ADR-0025, ADR-0026): a held permission request or question,
//! and a turn that finished, so the person knows a session is waiting; and the account's
//! rate limits running out (ADR-0032). Two destinations:
//!
//! - each UnifiedPush endpoint a client registered (`RegisterPush`): a JSON message the app
//!   turns into its own notification, with Allow and Deny on a permission request;
//! - the ntfy topic of `--ntfy http(s)://host/topic`, if given: title, body and priority, for
//!   anyone subscribed with the ntfy app itself;
//! - each client holding the `Notifications` stream (ADR-0075): the same JSON as an endpoint
//!   gets, and none to that client's endpoints while it holds one.
//!
//! A message about a session reaches a client's stream and endpoints only if the policies
//! give that client `Notify` on the session, and the ntfy topic only if they give it the
//! owner (phase item 10); the usage and expiry alerts are about no session and go to all.
//!
//! The PermissionRequest itself is the trigger, since Claude Code's own Notification hook
//! arrives only after it returns (EXP-20261016-rq1401). Sending never blocks the node's stream: each
//! message goes out on its own task and a failure is only logged; an endpoint that answers
//! 404 or 410 is gone and forgotten, as UnifiedPush servers signal it.

use saarthi_harness::Harness;
use saarthi_harness::fact::Call;
use saarthi_proto::event::v1::{HealthSample, Metric, PendingKind, PendingRequest, Session};
use serde_json::{Value, json};

use crate::authz::Authz;
use crate::db::Db;
use crate::node_service::now_ms;

/// How much of a command or question goes into a notification.
const BODY_CHARS: usize = 200;

pub struct Notifier {
    off: Vec<String>,
    client: reqwest::Client,
    /// For the endpoints of whoever is no admin.
    outward: reqwest::Client,
    topic_url: Option<String>,
    db: Db,
    /// How long a held request waits before its alert, which goes out only if it is still
    /// open then: a person at the terminal answers first (phase PHS-20261117-f22kxe item 5).
    hold_alerts: std::time::Duration,
    /// How long a turn must have run for its end to be worth an alert.
    long_turn: std::time::Duration,
    /// The clients' held streams (ADR-0075): every message, and how many streams each
    /// client holds.
    live: tokio::sync::broadcast::Sender<std::sync::Arc<Push>>,
    holding: std::sync::Mutex<std::collections::HashMap<String, usize>>,
    /// Who hears of a session; without it, everyone.
    authz: Option<std::sync::Arc<Authz>>,
}

/// A client's hold on the notifications stream, given up when dropped.
pub struct Held {
    notifier: std::sync::Arc<Notifier>,
    client: String,
    pub messages: tokio::sync::broadcast::Receiver<std::sync::Arc<Push>>,
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut holding = self.notifier.holding.lock().expect("the holders' lock");
        if let Some(n) = holding.get_mut(&self.client) {
            *n -= 1;
            if *n == 0 {
                holding.remove(&self.client);
            }
        }
    }
}

/// A push as it goes out, and whom the quota holds that it is about.
pub struct Push {
    pub body: String,
    pub holds: Vec<String>,
}

/// One notification: ntfy's title, body and priority (1 to 5), and what the app receives.
#[derive(Debug, PartialEq)]
pub struct Message {
    pub title: String,
    pub body: String,
    pub priority: u8,
    pub push: Value,
}

impl Notifier {
    /// `off` names the kinds not to send: `permission`, `question`, `turn`, `ended`
    /// (ADR-0029), `usage` (ADR-0032).
    pub fn new(topic_url: Option<String>, db: Db, off: Vec<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            outward: outward(),
            topic_url,
            db,
            off,
            hold_alerts: std::time::Duration::from_secs(10),
            long_turn: std::time::Duration::from_secs(60),
            live: tokio::sync::broadcast::channel(64).0,
            holding: Default::default(),
            authz: None,
        }
    }

    /// Sends a message only to whom the policies let hear of what it is about.
    pub fn heard_by(mut self, authz: std::sync::Arc<Authz>) -> Self {
        self.authz = Some(authz);
        self
    }

    /// Whether `client` (or with `None` the owner, for the ntfy topic) hears this message.
    pub fn hears(&self, client: Option<&str>, push: &Value, holds: &[String]) -> bool {
        hears(self.authz.as_deref(), client, push, holds)
    }

    /// Holds the notifications stream for `client` until the returned hold is dropped.
    pub fn hold(self: &std::sync::Arc<Self>, client: &str) -> Held {
        *self.holding.lock().expect("the holders' lock").entry(client.to_string()).or_default() += 1;
        Held { notifier: self.clone(), client: client.to_string(), messages: self.live.subscribe() }
    }

    /// Other delays than 10 s for a held request and a minute for a turn; zero for both
    /// alerts at once, for every turn.
    pub fn quiet(mut self, hold_alerts: std::time::Duration, long_turn: std::time::Duration) -> Self {
        self.hold_alerts = hold_alerts;
        self.long_turn = long_turn;
        self
    }

    /// A session that ended, by exit or by a kill.
    pub fn ended(&self, node: &str, node_id: &str, s: &Session) {
        self.send(for_ended(node, node_id, s));
    }

    /// A held request, `by` the agent or an app, alerted after [`Notifier::hold_alerts`] if nobody answered it by then.
    /// Of a session of the harness called so.
    pub fn pending(
        self: &std::sync::Arc<Self>,
        node: &str,
        node_id: &str,
        harness: &str,
        p: &PendingRequest,
        by: &str,
    ) {
        let m = for_pending(node, node_id, harness, p, by);
        if self.hold_alerts.is_zero() {
            return self.send(m);
        }
        let (this, node_id, id) = (self.clone(), node_id.to_string(), p.id.clone());
        tokio::spawn(async move {
            tokio::time::sleep(this.hold_alerts).await;
            if matches!(this.db.open_pending(&node_id, &id).await, Ok(Some(_))) {
                this.send(m);
            }
        });
    }

    /// Tells what is to be told of a session at `now_ms`: that something somebody asked of it is done
    /// ([`crate::finished`]).
    pub async fn finished(&self, id: &str, now_ms: i64) -> anyhow::Result<()> {
        let long_ms = self.long_turn.as_millis() as i64;
        if let Some(t) = self.db.finished(id, now_ms, long_ms).await? {
            self.send(for_turn(&t.node, &t.node_id, id, &t.cwd, t.due.failed.as_deref()));
        }
        Ok(())
    }

    /// The same of every session where time alone may bring something.
    pub async fn look(&self, now_ms: i64) -> anyhow::Result<()> {
        for id in self.db.waiting().await? {
            // One that cannot be read keeps none of the others waiting.
            if let Err(e) = self.finished(&id, now_ms).await {
                tracing::error!(session = %id, error = %format!("{e:#}"), "whether a session is done could not be told");
            }
        }
        Ok(())
    }

    /// Rate-limit alerts from a health sample, each sent once whichever node reports it.
    pub async fn health(&self, node: &str, node_id: &str, h: &HealthSample) {
        let now = now_ms();
        // The machines of one person may have one login, and each tells of its windows. Another person's say nothing of it.
        let person = self.authz.as_ref().map(|a| (a.owner_of(&format!("nodeid:{node_id}")), a.owner()));
        let person = person.filter(|(p, owner)| p != owner).map(|(p, _)| p);
        for (key, mut m) in for_usage(node, node_id, &h.metrics, now / 1000) {
            let key = person.as_ref().map_or(key.clone(), |p| format!("{p}:{key}"));
            m.push["key"] = json!(key);
            match self.db.claim_usage_alert(&key, node_id, now).await {
                Ok(true) => self.send(m),
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "recording a usage alert failed"),
            }
        }
    }

    /// Rate-limit alerts for the account behind a Claude token (ADR-0042), from the windows
    /// a session under it reported; each once, keyed by the token, whichever node reports it.
    pub async fn token_usage(&self, name: &str, node_id: &str, w: &crate::accounts::Windows) {
        let now = now_ms();
        for (key, m) in for_token_usage(name, node_id, w, now / 1000) {
            match self.db.claim_usage_alert(&key, node_id, now).await {
                Ok(true) => self.send(m),
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "recording a usage alert failed"),
            }
        }
    }

    /// A quota that is nearly used up, and one that is, each once in its period. `holds` are the people and apps that it holds.
    pub async fn quota(&self, s: &crate::quotas::Stand, holds: Vec<String>) {
        let Some((key, m)) = for_quota(s) else { return };
        match self.db.claim_usage_alert(&key, "", now_ms()).await {
            Ok(true) => self.send_to(m, holds),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "recording a quota's alert failed"),
        }
    }

    /// To somebody: an account of another's is theirs to use as well, up to a quota where they have one (ADR-0113).
    pub fn shared(&self, account: &str, person: &str, owner: &str, quota: Option<&crate::quotas::Quota>) {
        self.send(for_shared(account, person, owner, quota));
    }

    /// To somebody whose sessions are under an account that they may use no more.
    pub fn shared_no_more(&self, account: &str, person: &str, theirs: &[&Session]) {
        if let Some(m) = for_shared_no_more(account, person, theirs) {
            self.send(m);
        }
    }

    /// The reminder that a Claude token expires soon (ADR-0039).
    pub fn token_expiry(&self, name: &str, expires_ms: i64, now_ms: i64) {
        self.send(for_token_expiry(name, expires_ms, now_ms));
    }

    fn send(&self, m: Message) {
        self.send_to(m, Vec::new());
    }

    fn send_to(&self, m: Message, holds: Vec<String>) {
        if m.push["kind"].as_str().is_some_and(|k| self.off.iter().any(|o| o == k)) {
            return;
        }
        let body = m.push.to_string();
        let _ = self.live.send(std::sync::Arc::new(Push { body: body.clone(), holds: holds.clone() }));
        let topic = self.topic_url.clone().filter(|_| self.hears(None, &m.push, &holds));
        let (client, outward) = (self.client.clone(), self.outward.clone());
        let (db, authz) = (self.db.clone(), self.authz.clone());
        // A client holding the stream has it there; its endpoints would only repeat it.
        let skip: Vec<String> = self.holding.lock().expect("the holders' lock").keys().cloned().collect();
        tokio::spawn(async move {
            if let Some(topic) = topic {
                let sent = client
                    .post(&topic)
                    .header("Title", &m.title)
                    .header("Priority", m.priority.to_string())
                    .body(m.body.clone())
                    .send()
                    .await
                    .and_then(|r| r.error_for_status());
                if let Err(e) = sent {
                    tracing::warn!(error = %e, "ntfy publish failed");
                }
            }
            let endpoints = db.push_endpoints_by_client().await.unwrap_or_default();
            let endpoints = endpoints
                .into_iter()
                .filter(|(_, c)| !skip.contains(c) && hears(authz.as_deref(), Some(c), &m.push, &holds));
            for (endpoint, to) in endpoints {
                let admins = authz.as_ref().is_none_or(|a| a.is_admin(&to));
                // An address in numbers is never looked up, so [`outward`] does not see it; and who was an admin as it was
                // registered may be none now.
                if !admins && reqwest::Url::parse(&endpoint).is_ok_and(|url| names_this_machine(&url)) {
                    tracing::warn!(client = %to, "a push endpoint on the hub's own machine is passed over");
                    continue;
                }
                let by = if admins { &client } else { &outward };
                match by.post(&endpoint).body(body.clone()).send().await {
                    Ok(r) if r.status() == 404 || r.status() == 410 => {
                        tracing::info!(%endpoint, "push endpoint gone; forgetting it");
                        let _ = db.remove_push_endpoint(&endpoint).await;
                    }
                    Ok(r) if !r.status().is_success() => {
                        tracing::warn!(%endpoint, status = %r.status(), "push failed")
                    }
                    Ok(_) => {}
                    Err(e) => tracing::warn!(%endpoint, error = %e, "push failed"),
                }
            }
        });
    }
}

/// What the pushes go out by to whoever is no admin. They name where to and have a say in what is sent, so it goes to no
/// service of the hub's own machine, by whatever name, and is led nowhere else.
fn outward() -> reqwest::Client {
    struct Outward;
    impl reqwest::dns::Resolve for Outward {
        fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
            Box::pin(async move {
                let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
                let found: Vec<_> = found.filter(|a| !is_here(a.ip())).collect();
                if found.is_empty() {
                    return Err("it is this machine itself".into());
                }
                Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs)
            })
        }
    }
    let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    client.dns_resolver(std::sync::Arc::new(Outward)).build().expect("a client")
}

/// Whether an endpoint is on the hub's own machine by what it says; what its name says is known as it is sent to.
pub(crate) fn names_this_machine(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_start_matches('[').trim_end_matches(']');
    host.parse().is_ok_and(is_here)
}

/// An address of the machine itself, or of its link alone, where clouds have their secrets.
fn is_here(ip: std::net::IpAddr) -> bool {
    match ip.to_canonical() {
        std::net::IpAddr::V4(ip) => ip.is_loopback() || ip.is_unspecified() || ip.is_link_local(),
        std::net::IpAddr::V6(ip) => ip.is_loopback() || ip.is_unspecified() || ip.is_unicast_link_local(),
    }
}

fn hears(authz: Option<&Authz>, client: Option<&str>, push: &Value, holds: &[String]) -> bool {
    authz.is_none_or(|authz| authz.notifies_of(client, push, holds))
}

/// All of a call that a person is to allow, in its harness's words where that is not known here.
pub fn asks(harness: Option<&dyn Harness>, tool: &str, input: &Value) -> Call {
    harness.map_or_else(|| Call::of(input, "", &[], ""), |h| h.asks(tool, input))
}

/// A call as a notification has it, and what of it is not there.
fn held(call: Call) -> (String, Vec<String>) {
    let mut others = call.others.into_iter();
    let what = match call.what.is_empty() {
        false => call.what,
        true => others.next().map(|(name, value)| format!("{name}: {value}")).unwrap_or_default(),
    };
    let more = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
    let cut = more(what.chars().count().saturating_sub(BODY_CHARS), "character");
    let change = call.change.as_ref().map(|_| "what is written".to_string());
    let how = [
        call.everywhere.then(|| "it is in every place that has the text".to_string()),
        call.background.then(|| "it runs in the background".to_string()),
        call.timeout_ms.map(|ms| match (ms / 1000) as i64 {
            s @ ..60 => format!("it may take {s} s"),
            s => format!("it may take {}", span(s)),
        }),
    ];
    let missing = cut.into_iter().chain(more(others.count(), "input")).chain(change).chain(how.into_iter().flatten());
    (clip(&what), missing.collect())
}

pub fn for_pending(node: &str, node_id: &str, harness: &str, p: &PendingRequest, by: &str) -> Message {
    let input: Value = serde_json::from_str(&p.tool_input_json).unwrap_or_default();
    let mut more = json!({});
    let (kind, title, body) = if p.kind() == PendingKind::Question {
        let q = input["questions"][0]["question"].as_str().unwrap_or("a question");
        ("question", format!("{node}: {by} asks"), clip(q))
    } else {
        let call = asks(saarthi_harness::named(harness), &p.tool_name, &input);
        let outside = if call.sandbox_off { " without its sandbox" } else { "" };
        more = json!({"sandbox_off": call.sandbox_off});
        let (what, missing) = held(call);
        more["whole"] = missing.is_empty().into();
        // It may be allowed from the notification: what is not there is said before the rest.
        let body = match &missing[..] {
            [] => what,
            missing => format!("Not all of it is here ({}), open it to see: {what}", missing.join(", ")),
        };
        ("permission", format!("{node}: allow {}{outside}?", p.tool_name), body)
    };
    let mut push = json!({
        "kind": kind,
        "node_id": node_id, "node": node, "pending_id": p.id, "session_id": p.session_id,
        "tool": p.tool_name, "title": title, "body": body,
    });
    push.as_object_mut().expect("just made").extend(more.as_object().cloned().unwrap_or_default());
    Message { title, body, priority: 4, push }
}

/// A session that ended: the person may be waiting for it, or it may have died.
pub fn for_ended(node: &str, node_id: &str, s: &Session) -> Message {
    let title = format!("{node}: session ended");
    let body = clip(if s.cwd.is_empty() { &s.id } else { &s.cwd });
    let push = json!({
        "kind": "ended", "node_id": node_id, "node": node, "session_id": s.id,
        "title": title, "body": body,
    });
    Message { title, body, priority: 3, push }
}

/// What was asked is done, or `failed` with the API's words for it.
pub fn for_turn(node: &str, node_id: &str, session_id: &str, cwd: &str, failed: Option<&str>) -> Message {
    let place = if cwd.is_empty() { session_id } else { cwd };
    let (title, body) = match failed {
        None => (format!("{node}: turn finished"), clip(place)),
        Some(error) => (format!("{node}: turn failed"), clip(&format!("{error} ({place})"))),
    };
    let push = json!({
        "kind": "turn", "node_id": node_id, "node": node, "session_id": session_id,
        "title": title, "body": body,
    });
    Message { title, body, priority: 3, push }
}

/// The rate-limit windows the node reports: the metric's middle, its name in a message, its
/// length in seconds, and whether its pace is watched (a week's is; a 5-hour window spent in
/// one sitting is how it is meant to be used).
const WINDOWS: [(&str, &str, i64, bool); 3] = [
    ("five_hour", "5-hour limit", 5 * 3600, false),
    ("seven_day", "7-day limit", 7 * 86400, true),
    ("seven_day_fable", "7-day Fable limit", 7 * 86400, true),
];
/// Percent used from which a window is near its limit, highest first.
const NEAR: [f64; 2] = [95.0, 80.0];
/// Below this much used, a fast start to the week is not worth a notification.
const PACE_FROM: f64 = 20.0;

/// The rate-limit alerts a health sample calls for, each with the key that makes it once per
/// window, reset and rule (ADR-0032): a window at its limit, one past 95% or 80%, and a week
/// used faster than it lasts, on course to run out before it resets.
pub fn for_usage(node: &str, node_id: &str, metrics: &[Metric], now_s: i64) -> Vec<(String, Message)> {
    let get = |name: String| metrics.iter().find(|m| m.name == name).map(|m| m.value);
    let mut out = Vec::new();
    for (window, label, length, pace) in WINDOWS {
        let (Some(pct), Some(resets)) = (get(format!("usage.{window}_pct")), get(format!("usage.{window}_resets_s")))
        else {
            continue;
        };
        let left = resets as i64 - now_s;
        if left <= 0 {
            // A cached value from before the window reset.
            continue;
        }
        let alert = if pct >= 100.0 {
            Some((
                "hit".to_string(),
                format!("{node}: Claude {label} reached"),
                format!("Resets in {}.", span(left)),
                5,
            ))
        } else if let Some(near) = NEAR.iter().find(|n| pct >= **n) {
            Some((
                format!("near{near}"),
                format!("{node}: Claude {label} at {pct:.0}%"),
                format!("Resets in {}.", span(left)),
                4,
            ))
        } else if pace && pct >= PACE_FROM {
            // At the rate so far, the time until the rest is used.
            let elapsed = (length - left).max(1);
            let to_full = ((100.0 - pct) * elapsed as f64 / pct) as i64;
            (to_full < left).then(|| {
                (
                    "pace".to_string(),
                    format!("{node}: Claude {label} going fast"),
                    format!("{pct:.0}% used with {} to go; at this pace it runs out in {}.", span(left), span(to_full)),
                    4,
                )
            })
        } else {
            None
        };
        if let Some((rule, title, body, priority)) = alert {
            let key = format!("{window}:{}:{rule}", (resets as i64 + 30) / 60);
            let push = json!({
                "kind": "usage", "node_id": node_id, "node": node, "window": window,
                "key": key, "title": title, "body": body, "used_up": pct >= 100.0,
            });
            out.push((key, Message { title, body, priority, push }));
        }
    }
    out
}

/// The alerts of `for_usage` for the account behind a Claude token: titled with the token's
/// name and keyed by it, so two accounts whose windows reset together alert separately.
pub fn for_token_usage(name: &str, node_id: &str, w: &crate::accounts::Windows, now_s: i64) -> Vec<(String, Message)> {
    let mut metrics = Vec::new();
    let mut add = |n: &str, v: Option<f64>| {
        if let Some(value) = v {
            metrics.push(Metric { name: n.to_string(), value });
        }
    };
    add("usage.five_hour_pct", w.five_hour_pct);
    add("usage.five_hour_resets_s", w.five_hour_resets_s.map(|s| s as f64));
    add("usage.seven_day_pct", w.seven_day_pct);
    add("usage.seven_day_resets_s", w.seven_day_resets_s.map(|s| s as f64));
    for_usage(&format!("{name} account"), node_id, &metrics, now_s)
        .into_iter()
        .map(|(key, mut m)| {
            let key = format!("token:{name}:{key}");
            m.push["key"] = json!(key);
            m.push["account"] = json!(name);
            // Its name until 0.29, which an app may read.
            m.push["claude_token"] = json!(name);
            (key, m)
        })
        .collect()
}

/// At four fifths of a quota, and at the whole of it. One that is used up at once tells of that alone.
fn for_quota(s: &crate::quotas::Stand) -> Option<(String, Message)> {
    let q = &s.quota;
    let mark = match s.used / q.most {
        part if part >= 1.0 => 100,
        part if part >= 0.8 => 80,
        _ => return None,
    };
    // A window's end is not said to the same second each time.
    let period = s.until_ms.unwrap_or_default() / 600_000;
    let key = format!("quota:{}:{}:{period}:{mark}", q.id, q.most);
    let (title, body) = s.told(mark == 100);
    let push = json!({
        "kind": "usage", "account": q.account, "quota": q.id, "most": q.most, "used": s.used, "key": key,
        "title": title, "body": body,
    });
    Some((key, Message { title, body, priority: if mark == 100 { 5 } else { 4 }, push }))
}

/// "maya shares the account work with you", and how much of it they may use.
fn for_shared(account: &str, person: &str, owner: &str, quota: Option<&crate::quotas::Quota>) -> Message {
    let body = quota.map_or("You may use all of it.".into(), |q| format!("You may use {}.", q.much()));
    let title = format!("{owner} shares the account {account} with you");
    let push = json!({
        "kind": "sharing", "to": person, "account": account, "key": format!("shared:{account}"), "title": title, "body": body,
    });
    Message { title, body, priority: 3, push }
}

/// Nothing without a session of theirs under it.
fn for_shared_no_more(account: &str, person: &str, theirs: &[&Session]) -> Option<Message> {
    let title = format!("The account {account} is not shared with you any more");
    let mut push = json!({"kind": "sharing", "to": person, "account": account, "key": format!("shared:{account}")});
    let body = match theirs {
        [] => return None,
        [one] => {
            (push["node_id"], push["session_id"]) = (one.node_id.clone().into(), one.id.clone().into());
            let what = if one.title.is_empty() {
                one.cwd.rsplit('/').next().unwrap_or_default().to_string()
            } else {
                clip(&one.title)
            };
            format!("{what} stops at its next request. It can go on under another account.")
        }
        more => format!(
            "{} sessions of yours stop at their next request. They can go on under another account.",
            more.len()
        ),
    };
    (push["title"], push["body"]) = (title.clone().into(), body.clone().into());
    Some(Message { title, body, priority: 4, push })
}

/// "Claude token work expires in 30 days": the reminder, sent once per expiry date.
pub fn for_token_expiry(name: &str, expires_ms: i64, now_ms: i64) -> Message {
    let left = (expires_ms - now_ms) / 1000;
    let (title, body) = if left > 0 {
        (
            format!("Claude token {name} expires in {}", span(left)),
            "Make a new one with `claude setup-token` and replace it in the hub's token file.".to_string(),
        )
    } else {
        (
            format!("Claude token {name} has expired"),
            "Sessions under it will fail. Make a new one with `claude setup-token`.".to_string(),
        )
    };
    let push = json!({
        "kind": "token", "account": name, "claude_token": name, "expires_ms": expires_ms,
        "key": format!("token-expiry:{name}:{expires_ms}"),
        "title": title, "body": body,
    });
    Message { title, body, priority: 4, push }
}

/// "3 days" (to the nearest day), "1 day 4 h", "2 h 20 min", "40 min".
fn span(secs: i64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    match (d, h, m) {
        (2.., _, _) => format!("{} days", (secs + 43200) / 86400),
        (1, 0, _) => "1 day".into(),
        (1, _, _) => format!("1 day {h} h"),
        (0, 1.., 0) => format!("{h} h"),
        (0, 1.., _) => format!("{h} h {m} min"),
        _ => format!("{m} min"),
    }
}

fn clip(s: &str) -> String {
    match s.char_indices().nth(BODY_CHARS) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of the owner's own machine was taken by a hub of 0.30, or while its client's person was an admin.
    #[tokio::test]
    async fn an_endpoint_that_is_stored_is_asked_again_where_it_leads() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let authz = Authz::new(crate::authz::DEFAULT_POLICIES, ["phone"], []).unwrap();
        authz.set_person("ana", "member").unwrap();
        authz.set_client("anas", "ana", false).unwrap();
        authz.set_account_of("work", crate::authz::OWNER, &["ana".into()]).unwrap();
        let (mut hers, mut owners) = (Vec::new(), Vec::new());
        for (client, all) in [("anas", &mut hers), ("phone", &mut owners)] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/up", listener.local_addr().unwrap());
            db.add_push_endpoint(client, &endpoint, 1).await.unwrap();
            all.push(listener);
        }
        let notifier = Notifier::new(None, db, Vec::new()).heard_by(std::sync::Arc::new(authz));
        let push = json!({"kind": "usage", "account": "work", "used_up": true});
        assert!(notifier.hears(Some("anas"), &push, &[]), "it is about an account of hers too");
        notifier.send(Message { title: "t".into(), body: "b".into(), priority: 3, push });
        let within = |l: tokio::net::TcpListener, ms| async move {
            tokio::time::timeout(std::time::Duration::from_millis(ms), l.accept()).await.is_ok()
        };
        // The pushes go one after the other, hers first.
        assert!(!within(hers.remove(0), 1000).await, "a member's push came to the hub's own machine");
        assert!(within(owners.remove(0), 5000).await, "an admin's goes where it was sent before");
    }

    #[tokio::test]
    async fn a_members_push_goes_to_nothing_on_the_hubs_machine() {
        let heard = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = heard.local_addr().unwrap().port();
        for (host, here) in [
            ("127.0.0.1", true),
            ("2130706433", true),
            ("0.0.0.0", true),
            ("[::1]", true),
            ("[::ffff:127.0.0.1]", true),
            ("169.254.169.254", true),
            ("100.64.0.7", false),
            ("push.example.org", false),
        ] {
            let url = reqwest::Url::parse(&format!("http://{host}:{port}/up")).unwrap();
            assert_eq!(names_this_machine(&url), here, "{host}");
        }
        assert!(outward().post(format!("http://localhost:{port}/up")).send().await.is_err());
        let came = tokio::time::timeout(std::time::Duration::from_millis(200), heard.accept()).await;
        assert!(came.is_err(), "it was reached by its name");
    }

    fn pending(kind: PendingKind, tool: &str, input: &str) -> PendingRequest {
        PendingRequest {
            id: "p1".into(),
            session_id: "s1".into(),
            kind: kind.into(),
            tool_name: tool.into(),
            tool_input_json: input.into(),
            ..Default::default()
        }
    }

    fn usage(metrics: &[(&str, f64)]) -> Vec<Metric> {
        metrics.iter().map(|(n, v)| Metric { name: n.to_string(), value: *v }).collect()
    }

    #[test]
    fn a_week_used_faster_than_it_lasts_alerts_once_per_reset() {
        let day = 86400;
        let resets = 1_793_358_000.0;
        // 40% used two days into the week: at that rate the rest goes in three days, two
        // before the reset. The 5-hour window's pace is not watched.
        let now = resets as i64 - 5 * day;
        let m = usage(&[
            ("usage.five_hour_pct", 70.0),
            ("usage.five_hour_resets_s", (now + 3600) as f64),
            ("usage.seven_day_pct", 40.0),
            ("usage.seven_day_resets_s", resets),
        ]);
        let got = for_usage("rogue", "n1", &m, now);
        assert_eq!(got.len(), 1);
        let (key, msg) = &got[0];
        assert_eq!(key, &format!("seven_day:{}:pace", 1_793_358_000 / 60));
        assert_eq!(msg.title, "rogue: Claude 7-day limit going fast");
        assert_eq!(msg.body, "40% used with 5 days to go; at this pace it runs out in 3 days.");
        assert_eq!(msg.push["kind"], json!("usage"));
        // The same share five days in is on course; under 20% a fast start is not news.
        assert!(for_usage("rogue", "n1", &m, resets as i64 - 2 * day).is_empty());
        let early = usage(&[("usage.seven_day_pct", 15.0), ("usage.seven_day_resets_s", resets)]);
        assert!(for_usage("rogue", "n1", &early, resets as i64 - 6 * day - 3600).is_empty());
        assert_eq!(span(5 * day - 3600), "5 days");
    }

    #[test]
    fn a_window_near_or_at_its_limit_alerts_by_level_and_a_stale_one_not_at_all() {
        let now = 1_000_000;
        let m = usage(&[
            ("usage.five_hour_pct", 100.0),
            ("usage.five_hour_resets_s", (now + 2 * 3600 + 20 * 60) as f64),
            ("usage.seven_day_fable_pct", 83.0),
            ("usage.seven_day_fable_resets_s", (now + 86400 + 4 * 3600) as f64),
            ("usage.seven_day_pct", 99.0),
            ("usage.seven_day_resets_s", (now - 60) as f64),
        ]);
        let got = for_usage("rogue", "n1", &m, now);
        let shown: Vec<_> = got
            .iter()
            .map(|(k, m)| (k.rsplit(':').next().unwrap(), m.title.as_str(), m.body.as_str(), m.priority))
            .collect();
        assert_eq!(
            shown,
            [
                ("hit", "rogue: Claude 5-hour limit reached", "Resets in 2 h 20 min.", 5),
                ("near80", "rogue: Claude 7-day Fable limit at 83%", "Resets in 1 day 4 h.", 4),
            ]
        );
    }

    #[test]
    fn an_ended_session_is_a_message_of_its_own_kind() {
        let s = Session { id: "s9".into(), cwd: "/w/saarthi".into(), ended_ms: Some(5), ..Default::default() };
        let m = for_ended("mac", "n1", &s);
        assert_eq!((m.title.as_str(), m.body.as_str()), ("mac: session ended", "/w/saarthi"));
        assert_eq!(m.push["kind"], json!("ended"));
        assert_eq!(m.push["session_id"], json!("s9"));
    }

    #[test]
    fn messages_say_what_waits_and_where() {
        let p = pending(PendingKind::Permission, "Bash", r#"{"command":"make deploy"}"#);
        let m = for_pending("mac", "n1", "claude-code", &p, "Claude");
        assert_eq!((m.title.as_str(), m.body.as_str(), m.priority), ("mac: allow Bash?", "make deploy", 4));
        assert_eq!(
            m.push,
            json!({"kind": "permission", "node_id": "n1", "node": "mac", "pending_id": "p1",
                   "session_id": "s1", "tool": "Bash", "title": "mac: allow Bash?",
                   "body": "make deploy", "whole": true, "sandbox_off": false})
        );
        let q = pending(PendingKind::Question, "AskUserQuestion", r#"{"questions":[{"question":"Ship it?"}]}"#);
        let m = for_pending("mac", "n1", "claude-code", &q, "Claude");
        assert_eq!((m.body.as_str(), &m.push["kind"]), ("Ship it?", &json!("question")));
        let long = format!(r#"{{"command":"{}"}}"#, "x".repeat(500));
        let held = |tool: &str, input: &str| {
            for_pending("mac", "n1", "claude-code", &pending(PendingKind::Permission, tool, input), "Claude")
        };
        let m = held("Bash", &long);
        // What is left out is said first, as it can be allowed from there.
        let left = m.body.strip_prefix("Not all of it is here (300 characters), open it to see: ").expect("said first");
        assert_eq!((left.chars().count(), &m.push["whole"]), (BODY_CHARS + 1, &json!(false)));
        // Its own words of it are no part of it, and hide nothing.
        let m = held("Bash", r#"{"command":"ls","description":"Look around"}"#);
        assert_eq!((m.body.as_str(), &m.push["whole"]), ("ls", &json!(true)));
        let m = held("Bash", r#"{"command":"ls","dangerouslyDisableSandbox":true,"timeout":600000,"x":1}"#);
        assert_eq!(m.title, "mac: allow Bash without its sandbox?");
        assert_eq!(m.body, "Not all of it is here (1 input, it may take 10 min), open it to see: ls");
        assert_eq!((&m.push["sandbox_off"], &m.push["whole"]), (&json!(true), &json!(false)));
        let m = held("Edit", r#"{"file_path":"/a","old_string":"x","new_string":"y"}"#);
        assert_eq!(m.body, "Not all of it is here (what is written), open it to see: /a");
        let m = held("mcp__mail__send", r#"{"to":"crew@example.org","url":"https://x","body":"b"}"#);
        assert_eq!(m.body, "Not all of it is here (2 inputs), open it to see: to: crew@example.org");

        let m = for_turn("mac", "n1", "s1", "/w/saarthi", None);
        assert_eq!((m.body.as_str(), &m.push["kind"]), ("/w/saarthi", &json!("turn")));
    }

    #[test]
    fn a_token_s_usage_alerts_name_the_account_and_are_keyed_by_it() {
        let now = 1_800_000_000;
        let w = crate::accounts::Windows {
            time_ms: 0,
            five_hour_pct: Some(96.0),
            five_hour_resets_s: Some(now + 3600),
            seven_day_pct: Some(10.0),
            seven_day_resets_s: Some(now + 6 * 86400),
        };
        let got = for_token_usage("work", "n1", &w, now);
        assert_eq!(got.len(), 1, "{got:?}");
        let (key, m) = &got[0];
        assert!(key.starts_with("token:work:five_hour:"), "{key}");
        assert_eq!(m.title, "work account: Claude 5-hour limit at 96%");
        assert_eq!((&m.push["account"], &m.push["claude_token"]), (&json!("work"), &json!("work")));
        assert_eq!(m.push["key"], key.as_str());
        let other = for_token_usage("personal", "n1", &w, now);
        assert_ne!(other[0].0, *key);
    }

    #[test]
    fn whom_an_account_is_shared_with_hears_how_much_and_at_its_end_what_stops() {
        use crate::quotas::{Period, Quota, Whom};
        let quota = |period, most| Quota {
            id: "q".into(),
            account: "work".into(),
            whom: Whom::Person("ana".into()),
            period,
            most,
            zone: "UTC".into(),
            warns: false,
            set_by: String::new(),
            set_ms: 0,
        };
        let all = for_shared("work", "ana", "maya", None);
        assert_eq!((&*all.title, &*all.body), ("maya shares the account work with you", "You may use all of it."));
        assert_eq!((&all.push["to"], &all.push["kind"]), (&json!("ana"), &json!("sharing")));
        for (period, most, says) in [
            (Period::SevenDay, 20.0, "20% of its week"),
            (Period::FiveHour, 12.5, "12.5% of its five hours"),
            (Period::Month, 2e6, "2,000,000 fresh tokens a month"),
        ] {
            assert_eq!(
                for_shared("work", "ana", "maya", Some(&quota(period, most))).body,
                format!("You may use {says}.")
            );
        }

        let s = |id: &str, title: &str| Session {
            id: id.into(),
            node_id: "n1".into(),
            title: title.into(),
            cwd: "/w/app".into(),
            ..Default::default()
        };
        let (named, other) = (s("s1", "Keep uploads"), s("s2", ""));
        assert_eq!(for_shared_no_more("work", "ana", &[]), None);
        let one = for_shared_no_more("work", "ana", &[&named]).unwrap();
        assert_eq!(one.title, "The account work is not shared with you any more");
        assert_eq!(one.body, "Keep uploads stops at its next request. It can go on under another account.");
        assert_eq!((&one.push["session_id"], &one.push["to"]), (&json!("s1"), &json!("ana")));
        assert!(for_shared_no_more("work", "ana", &[&other]).unwrap().body.starts_with("app stops"));
        let two = for_shared_no_more("work", "ana", &[&named, &other]).unwrap();
        assert!(two.body.starts_with("2 sessions of yours stop") && two.push["session_id"].is_null());
    }

    #[test]
    fn the_expiry_reminder_says_when() {
        let day = 86_400_000;
        let m = for_token_expiry("work", 30 * day, 0);
        assert_eq!(m.title, "Claude token work expires in 30 days");
        assert_eq!(m.push["kind"], "token");
        assert_eq!(for_token_expiry("work", 0, day).title, "Claude token work has expired");
    }
}
