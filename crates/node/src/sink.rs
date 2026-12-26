//! Until the hub link exists, the outbox drains to stdout as JSON lines: one object per
//! message, with the harness's own JSON embedded rather than quoted.

use saarthi_proto::event::v1::{HealthSample, Session};
use saarthi_proto::node::v2::{Arrival, NodeMessage, node_message::Body};
use serde_json::{Map, Value, json};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

pub async fn stdout(mut rx: mpsc::Receiver<NodeMessage>) {
    let mut out = tokio::io::stdout();
    while let Some(msg) = rx.recv().await {
        if print(&mut out, &msg).await.is_err() {
            return;
        }
    }
}

/// The same for as long as `until` does not say otherwise, and hands every message on.
pub async fn also_to_stdout(
    mut rx: mpsc::Receiver<NodeMessage>,
    on: mpsc::Sender<NodeMessage>,
    until: impl Fn() -> bool,
) {
    let (mut out, mut prints) = (tokio::io::stdout(), true);
    while let Some(msg) = rx.recv().await {
        prints = prints && !until() && print(&mut out, &msg).await.is_ok();
        if on.send(msg).await.is_err() {
            return;
        }
    }
}

async fn print(out: &mut tokio::io::Stdout, msg: &NodeMessage) -> std::io::Result<()> {
    let Some(body) = &msg.body else { return Ok(()) };
    let mut bytes = to_json(body).to_string().into_bytes();
    bytes.push(b'\n');
    out.write_all(&bytes).await?;
    out.flush().await
}

pub fn to_json(body: &Body) -> Value {
    match body {
        Body::Event(e) => event(e),
        Body::Session(s) => session(s),
        Body::Health(h) => health(h),
        other => json!({ "type": "other", "debug": format!("{other:?}") }),
    }
}

fn event(a: &Arrival) -> Value {
    let event = a.event.clone().unwrap_or_default();
    let record = a.record.as_ref().map(|r| {
        serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into_owned()))
    });
    let facts: Vec<String> = event.facts.iter().filter_map(|f| f.body.as_ref()).map(|b| format!("{b:?}")).collect();
    json!({
        "type": "event", "seq": a.seq, "time_ms": event.time_ms, "session_id": event.session,
        "facts": facts, "record": record,
    })
}

fn session(s: &Session) -> Value {
    json!({
        "type": "session", "id": s.id, "harness": s.harness, "cwd": s.cwd,
        "transcript_path": s.transcript_path, "launch": s.launch().as_str_name(), "pid": s.pid,
        "status": s.status().as_str_name(), "started_ms": s.started_ms, "ended_ms": s.ended_ms,
    })
}

fn health(h: &HealthSample) -> Value {
    let metrics: Map<String, Value> = h.metrics.iter().map(|m| (m.name.clone(), json!(m.value))).collect();
    json!({ "type": "health", "time_ms": h.time_ms, "metrics": metrics })
}
