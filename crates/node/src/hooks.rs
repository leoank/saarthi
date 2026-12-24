//! The HTTP endpoint a harness posts its hooks to (EXP-20261016-rq1401). Every event is recorded and
//! answered at once with what leaves the harness's own behaviour unchanged, except one that opens a
//! [`saarthi_harness::Gate`] under a hub: that is held until a person decides on another device or the
//! hold runs out (`pending`).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use saarthi_harness::claude::Claude;
use saarthi_harness::fact::Body;
use saarthi_harness::{Decision, HookEndpoint, Observer, Origin, wire};
use saarthi_proto::event::v1::ReleaseReason;
use saarthi_proto::event::v2::{Record, RecordKind, fact::Body as Said};
use serde_json::{Value, json};

use crate::disk::Disk;
use crate::outbox::{Outbox, now_ms};
use crate::pending::Pending;
use crate::sessions::Sessions;

/// PermissionRequest hooks are held only when someone can resolve them: with a hub, and for
/// a session with a terminal only while the hub is there ([`crate::pending::HUB_AWAY`]).
#[derive(Clone)]
pub struct Hold {
    pub pending: Arc<Pending>,
    /// How long an unwrapped session's dialog waits for a resolution before it falls
    /// through to the terminal.
    pub duration: Duration,
    /// The same for a session under `saarthi run`, where a keystroke at the terminal releases
    /// the hold at once, and for a spawned one, which has no terminal; bounded only so it
    /// ends before Claude Code's hook timeout.
    pub wrapped_duration: Duration,
    /// Where the node saves photos sent with prompts (ADR-0071): a session's `Read` of one
    /// saved for it is allowed without asking anyone.
    pub upload_roots: Vec<std::path::PathBuf>,
}

#[derive(Clone)]
struct Hooks {
    outbox: Outbox,
    sessions: Arc<Sessions>,
    hold: Option<Hold>,
}

pub fn router(outbox: Outbox, sessions: Arc<Sessions>, hold: Option<Hold>) -> Router {
    Router::new().route("/hook", post(hook)).with_state(Hooks { outbox, sessions, hold })
}

async fn hook(State(h): State<Hooks>, body: String) -> impl IntoResponse {
    let json = [(header::CONTENT_TYPE, "application/json")];
    let observer = h.sessions.harness().observer();
    let input = serde_json::from_str::<Value>(&body).ok();
    let Some((observer, event)) = observer.and_then(|o| Some((o, o.hook(&input?, &Disk)?))) else {
        return (StatusCode::BAD_REQUEST, json, "{}".to_string());
    };
    if h.sessions.ignored(event.cwd.as_deref().unwrap_or_default()) {
        // Not ours: nothing recorded, nothing held, so a dialog falls through at once.
        return (StatusCode::OK, json, "{}".to_string());
    }
    let session = &event.session;
    h.sessions.apply(&event).await;
    // What no line has: how a call was made, a notice, and the bodies whose turns are told from them.
    let id = format!("hook-{}", uuid::Uuid::new_v4().simple());
    let items = event.facts.iter().filter_map(|f| if let Body::Item(i) = &f.body { Some(i) } else { None });
    let facts: Vec<_> = items.map(|i| wire::fact(Said::Item(wire::item(i, &id)))).collect();
    if event.keep {
        let record = Record { kind: RecordKind::Hook.into(), id, body: body.into() };
        h.outbox.record(session, record, facts, now_ms(), None).await;
    } else if !facts.is_empty() {
        h.outbox.said(session, facts).await;
    }
    let mut response = json!({});
    if let Some(hold) = &h.hold {
        if let Some(gate) = &event.gate {
            let saved = |p| crate::uploads::saved_for(p, session, &hold.upload_roots);
            let decision = if gate.reads.as_deref().is_some_and(saved) {
                Decision::Allow
            } else {
                // A spawned session has no terminal to fall through to (ADR-0034).
                let origin = h.sessions.origin(session).await;
                let duration = if origin == Origin::Bare { hold.duration } else { hold.wrapped_duration };
                hold.pending.hold(session, gate, duration, origin != Origin::Spawned).await
            };
            response = observer.decision(gate, &decision);
        }
        if event.ended {
            hold.pending.release_session(session, ReleaseReason::SessionEnded).await;
        }
    }
    (StatusCode::OK, json, response.to_string())
}

/// The settings for a sandboxed session (ADR-0038): loopback TCP is closed inside, so its hooks come
/// to the node's unix socket (EXP-20261107-413q82).
pub fn socket_settings(socket: &std::path::Path, timeout_secs: u32) -> Value {
    Claude.settings(HookEndpoint::Socket { path: socket }, timeout_secs)
}

/// The settings that point every hook at the node. SessionStart fires only from the settings file, not
/// from `--settings` (EXP-20261016-rq1401).
pub fn settings(addr: SocketAddr, timeout_secs: u32) -> Value {
    Claude.settings(HookEndpoint::Http { url: &format!("http://{addr}/hook") }, timeout_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_posted_hook_is_recorded_and_answered_empty() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let sessions =
            Arc::new(Sessions::new(dir.path().to_path_buf(), outbox.clone(), Duration::from_millis(10), Vec::new()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router(outbox, sessions, None)).await });

        let body = r#"{"hook_event_name":"SessionEnd","session_id":"s1","cwd":"/w"}"#;
        let reply = post_raw(addr, body).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        assert!(reply.ends_with("{}"), "{reply}");
        assert!(post_raw(addr, "nope").await.starts_with("HTTP/1.1 400"));

        let mut events = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Event(e)) = msg.body {
                events.push(e);
            }
        }
        assert_eq!(events.len(), 1);
        let record = events[0].record.as_ref().unwrap();
        assert_eq!((record.kind(), record.body.as_slice()), (RecordKind::Hook, body.as_bytes()));
    }

    /// A bare HTTP/1.1 POST, so the test needs no HTTP client.
    #[tokio::test]
    async fn a_hook_from_an_ignored_directory_is_answered_empty_and_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let sessions = Arc::new(Sessions::new(
            dir.path().to_path_buf(),
            outbox.clone(),
            Duration::from_millis(10),
            vec![glob::Pattern::new("*/target/live-work-*").unwrap()],
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let shared = sessions.clone();
        tokio::spawn(async move { axum::serve(listener, router(outbox, shared, None)).await });

        let body = r#"{"hook_event_name":"PermissionRequest","session_id":"t1","cwd":"/w/target/live-work-3","tool_name":"Bash"}"#;
        let reply = post_raw(addr, body).await;
        assert!(reply.starts_with("HTTP/1.1 200") && reply.ends_with("{}"), "{reply}");
        assert!(rx.try_recv().is_err(), "nothing recorded");
        assert!(sessions.snapshot().await.is_empty());
    }

    async fn post_raw(addr: SocketAddr, body: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let request = format!(
            "POST /hook HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).await.unwrap();
        reply
    }
}
