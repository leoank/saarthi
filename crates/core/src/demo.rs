//! What the app shows with no hub: a recorded session (phase PHS-20261117-f22kxe item 13).

use crate::conversation::{Conversation, Item, ModelTotals, Role};
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1 as ev;
use saarthi_proto::event::v2::Event;
use serde_json::Value;

use super::core_version;
use super::error::CoreError;
use super::types::{NodeInfo, SessionInfo, node, session};

/// What the app's demo shows (phase PHS-20261117-f22kxe item 13): a node, a session on it
/// and its conversation, from a recorded session.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Demo {
    pub node: NodeInfo,
    pub session: SessionInfo,
    pub items: Vec<Item>,
    pub usage: Vec<ModelTotals>,
}

/// The demo from a recording: `{"node": name, "session": {id, cwd, title, git_branch}, "events":
/// [saarthi.event.v2.Event]}`, its events read as a stream of the session would be and moved in time so
/// it ended a few minutes before `now_ms`.
#[uniffi::export]
pub fn demo(recording: String, now_ms: i64) -> Result<Demo, CoreError> {
    let bad = |what: &str| CoreError::Hub { reason: format!("the demo recording {what}") };
    let mut v: Value = serde_json::from_str(&recording).map_err(|e| bad(&format!("is not JSON: {e}")))?;
    let events: Vec<Event> = serde_json::from_value(v["events"].take()).map_err(|e| bad(&format!("has: {e}")))?;
    let last = events.iter().map(|e| e.time_ms).max().ok_or_else(|| bad("has no events"))?;
    let shift = now_ms - 5 * 60_000 - last;
    let first = events.iter().map(|e| e.time_ms).min().unwrap_or(last) + shift;
    let (mut conversation, mut items, mut usage) = (Conversation::default(), Vec::new(), Vec::new());
    for mut e in events {
        e.time_ms += shift;
        let heard = conversation.push(&e);
        items.extend(heard.items);
        usage = heard.usage.unwrap_or(usage);
    }
    let s = &v["session"];
    let text = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    let session = session(ev::Session {
        node_id: "demo".into(),
        id: text("id"),
        cwd: text("cwd"),
        title: text("title"),
        title_source: "ai".into(),
        git_branch: text("git_branch"),
        launch: ev::Launch::Spawned.into(),
        caps: serde_json::from_value(s["caps"].clone()).ok(),
        status: ev::SessionStatus::Idle.into(),
        // as a session started from the app would show it
        permission_mode: "acceptEdits".into(),
        started_ms: first,
        last_reply: items.iter().rev().find(|i| i.role == Role::Assistant).map(|i| i.text.clone()).unwrap_or_default(),
        ..Default::default()
    });
    let node = node(Node {
        id: "demo".into(),
        name: v["node"].as_str().unwrap_or("demo").into(),
        version: core_version(),
        connected: true,
        last_seen_ms: now_ms,
        ..Default::default()
    });
    Ok(Demo { node, session, items, usage })
}
