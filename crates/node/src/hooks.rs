//! The HTTP endpoint a harness posts its hooks to (EXP-20261016-rq1401). Every event is recorded and
//! answered at once with what leaves the harness's own behaviour unchanged, except one that opens a
//! [`saarthi_harness::Gate`] under a hub: that is held until a person decides on another device or the
//! hold runs out (`pending`).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use saarthi_harness::claude::Claude;
use saarthi_harness::{Decision, Files, HookEndpoint, HookEvent, Observer, Origin, wire};
use saarthi_proto::event::v1::ReleaseReason;
use saarthi_proto::event::v2::{Record, RecordKind};
use serde_json::{Value, json};

use crate::containment::{HOOK_SOCKET, Own};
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
    pub upload_roots: Vec<PathBuf>,
}

#[derive(Clone)]
pub struct Hooks {
    outbox: Outbox,
    sessions: Arc<Sessions>,
    hold: Option<Hold>,
    /// The one session that comes by this way, and its own directory; any, when none is named.
    only: Option<Arc<(String, Own)>>,
}

/// The endpoint that every session on the host posts to.
pub fn router(outbox: Outbox, sessions: Arc<Sessions>, hold: Option<Hold>) -> Router {
    Hooks::new(outbox, sessions, hold).router()
}

impl Hooks {
    pub fn new(outbox: Outbox, sessions: Arc<Sessions>, hold: Option<Hold>) -> Self {
        Self { outbox, sessions, hold, only: None }
    }

    pub fn router(self) -> Router {
        Router::new().route("/hook", post(hook)).with_state(self)
    }

    /// What a hook says of its session, for the node and the hub.
    async fn take(&self, event: &HookEvent, body: String) {
        self.sessions.apply(event).await;
        // What no line has: how a call was made, a notice, which agents work, and the bodies whose turns are told from them.
        let id = format!("hook-{}", uuid::Uuid::new_v4().simple());
        let facts = wire::of_hook(&event.facts, &id);
        if event.keep {
            let record = Record { kind: RecordKind::Hook.into(), id, body: body.into() };
            self.outbox.record(&event.session, record, facts, now_ms(), None).await;
        } else if !facts.is_empty() {
            self.outbox.said(&event.session, facts).await;
        }
        if event.ended
            && let Some(hold) = &self.hold
        {
            hold.pending.release_session(&event.session, ReleaseReason::SessionEnded).await;
        }
    }

    /// Takes the hooks of session `id` on the socket in its own directory, and no other session's there.
    pub fn serve_only(&self, id: &str, own: Own) -> std::io::Result<Served> {
        let path = own.hook_socket();
        let listener = crate::sockets::bind(&path)?;
        let mut hooks = self.clone();
        if let Some(hold) = &mut hooks.hold {
            hold.upload_roots = vec![crate::uploads::own_root(&own.dir)];
        }
        hooks.only = Some(Arc::new((id.to_string(), own)));
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, hooks.router()).await;
        });
        Ok(Served { path, task })
    }
}

/// A session's hook socket, gone when this is dropped.
pub struct Served {
    path: PathBuf,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Served {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn hook(State(h): State<Hooks>, body: String) -> impl IntoResponse {
    let json = [(header::CONTENT_TYPE, "application/json")];
    let observer = h.sessions.harness().observer();
    let input = serde_json::from_str::<Value>(&body).ok();
    // The node reads what a hook names, and is not confined.
    let files: &dyn Files = h.only.as_deref().map_or(&Disk, |(_, own)| own);
    let Some((observer, mut event)) = observer.and_then(|o| Some((o, o.hook(&input?, files)?))) else {
        return (StatusCode::BAD_REQUEST, json, "{}".to_string());
    };
    if let Some((id, own)) = h.only.as_deref() {
        if event.session != *id {
            tracing::warn!(session = %id, says = %event.session, "a hook of a sandboxed session names another; refused");
            return (StatusCode::FORBIDDEN, json, "{}".to_string());
        }
        event.file = event.file.filter(|f| own.has(f));
    }
    if h.sessions.ignored(event.cwd.as_deref().unwrap_or_default()) {
        // Not ours: nothing recorded, nothing held, so a dialog falls through at once.
        return (StatusCode::OK, json, "{}".to_string());
    }
    // Whoever posted it may be gone, and then this request is dropped at its next wait, which a busy machine makes long. What
    // the hook says is taken in all the same: the end of a session is told by a program that ends.
    let taken = tokio::spawn({
        let h = h.clone();
        async move {
            h.take(&event, body).await;
            event
        }
    });
    let Ok(event) = taken.await else { return (StatusCode::INTERNAL_SERVER_ERROR, json, "{}".to_string()) };
    let session = &event.session;
    let mut response = json!({});
    if let Some(hold) = &h.hold
        && let Some(gate) = &event.gate
    {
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
    (StatusCode::OK, json, response.to_string())
}

/// The settings for a sandboxed session (ADR-0038): loopback TCP is closed inside, so its hooks come
/// to a unix socket of its own (EXP-20261107-413q82, ADR-0105).
pub fn socket_settings(curl: &std::path::Path, timeout_secs: u32) -> Value {
    Claude.settings(HookEndpoint::Socket { variable: HOOK_SOCKET, curl }, timeout_secs)
}

/// What a sandboxed session's hooks are posted with: macOS has one, and on NixOS it is in the store alone.
pub fn curl() -> PathBuf {
    let own = PathBuf::from("/usr/bin/curl");
    if own.exists() {
        return own;
    }
    crate::containment::bubblewrap::on_the_path("curl").and_then(|c| c.canonicalize().ok()).unwrap_or(own)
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

    /// What comes on a sandboxed session's own socket is that session's, whatever it says; and a file it names is
    /// followed only in its own directory.
    #[tokio::test]
    async fn a_sandboxed_sessions_socket_takes_no_other_sessions_hook() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::Builder::new().prefix("h").tempdir_in("/tmp").unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let sessions =
            Arc::new(Sessions::new(dir.path().join("host"), outbox.clone(), Duration::from_millis(10), Vec::new()));
        let own = Own { dir: dir.path().join("own"), shared: dir.path().join("shared") };
        own.prepare(&saarthi_harness::claude::Claude, &[], dir.path()).unwrap();
        let served = Hooks::new(outbox, sessions.clone(), None).serve_only("s1", own.clone()).unwrap();
        let post = async |session: &str, file: &std::path::Path| {
            let body =
                json!({"hook_event_name": "SessionStart", "session_id": session, "cwd": "/w", "transcript_path": file});
            let body = body.to_string();
            let mut to = tokio::net::UnixStream::connect(own.hook_socket()).await.unwrap();
            let head = format!("POST /hook HTTP/1.1\r\nHost: h\r\nConnection: close\r\nContent-Length: {}", body.len());
            to.write_all(format!("{head}\r\n\r\n{body}").as_bytes()).await.unwrap();
            let mut said = String::new();
            to.read_to_string(&mut said).await.unwrap();
            said.split(' ').nth(1).unwrap().to_string()
        };
        let secret = dir.path().join("host/secret.jsonl");
        assert_eq!(post("s2", &secret).await, "403");
        assert!(sessions.snapshot().await.is_empty() && rx.try_recv().is_err());
        assert_eq!(post("s1", &secret).await, "200");
        assert_ne!(sessions.transcript_path("s1").await.unwrap(), secret);
        // A name that leads out once the directory in the middle of it is there, and is no way out before.
        let later = own.claude().join("later/../../../host/secret.jsonl");
        assert_eq!(post("s1", &later).await, "200");
        assert_ne!(sessions.transcript_path("s1").await.unwrap(), later);
        let its = own.claude().join("projects/-w/s1.jsonl");
        assert_eq!(post("s1", &its).await, "200");
        assert_eq!(sessions.transcript_path("s1").await.unwrap(), its);
        drop(served);
        assert!(!own.hook_socket().exists());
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
