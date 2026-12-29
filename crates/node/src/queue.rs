//! Prompts queued while a session works (phase PHS-20261117-f22kxe item 7). A client sends a
//! prompt with `queue` set; if the session is busy the node holds it here instead of handing
//! it to Claude Code, whose own queue nobody could see or take back, and delivers the oldest
//! when the session is next idle, one per turn. Each change goes out as the session's state,
//! the whole list, so a client shows it from the conversation it streams. A
//! queued prompt can be sent at once (Claude Code takes it at its next step) or discarded.
//!
//! The queue is in memory, as the node's other session state: after a restart the last
//! `queue` may list prompts the node no longer holds, and taking one of them sends the
//! queue as it is now, which clears the client's.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use saarthi_harness::wire;
use saarthi_proto::event::v2::{self as event, fact::Body as Fact};
use tokio::sync::Mutex;

use crate::sessions::Sessions;

/// How often the node looks for a queued prompt whose session went idle.
const TICK: Duration = Duration::from_secs(1);
/// After a delivery, the next waits until the session was seen busy, or this long: a turn
/// that started and ended between two looks would otherwise hold the queue for good.
const SETTLE: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub id: String,
    pub text: String,
    pub time_ms: i64,
    /// Whoever sent it asked for that; else it was to go at once, and could not.
    asked: bool,
}

#[derive(Default)]
struct Line {
    items: VecDeque<Queued>,
    /// When the last prompt went from here and the session's latest turn before it, until the session was seen busy
    /// after it.
    delivered: Option<(Instant, String)>,
}

pub struct Queue {
    sessions: Arc<Sessions>,
    lines: Mutex<HashMap<String, Line>>,
}

impl Queue {
    pub fn new(sessions: Arc<Sessions>) -> Arc<Self> {
        Arc::new(Self { sessions, lines: Mutex::new(HashMap::new()) })
    }

    /// Holds `text` for session `id`; its queue id.
    pub async fn push(&self, id: &str, text: &str, asked: bool) -> String {
        self.hold(id, text, asked, false).await
    }

    /// Whether what it holds for a session goes before a prompt that comes now: it is about to go, or something in it was
    /// to go at once itself. What was only queued is overtaken by one that joins the turn at work.
    pub async fn goes_first(&self, id: &str) -> bool {
        let idle = self.sessions.idle(id).await == Some(true);
        self.lines
            .lock()
            .await
            .get(id)
            .is_some_and(|l| !l.items.is_empty() && (idle || l.items.iter().any(|q| !q.asked)))
    }

    /// The same before all that it holds.
    pub async fn push_first(&self, id: &str, text: &str) -> String {
        self.hold(id, text, false, true).await
    }

    async fn hold(&self, id: &str, text: &str, asked: bool, first: bool) -> String {
        let q = Queued {
            id: uuid::Uuid::new_v4().simple().to_string(),
            text: text.to_string(),
            time_ms: crate::outbox::now_ms(),
            asked,
        };
        let mut lines = self.lines.lock().await;
        let line = lines.entry(id.to_string()).or_default();
        match first {
            true => line.items.push_front(q.clone()),
            false => line.items.push_back(q.clone()),
        }
        self.report(id, &line.items).await;
        q.id
    }

    /// Takes queued prompt `queued_id` off session `id`'s queue. When it is not there (sent
    /// already, or lost with a restart) the queue as it is goes out again.
    pub async fn take(&self, id: &str, queued_id: &str) -> Option<Queued> {
        let mut lines = self.lines.lock().await;
        let line = lines.entry(id.to_string()).or_default();
        let found = line.items.iter().position(|q| q.id == queued_id).and_then(|i| line.items.remove(i));
        self.report(id, &line.items).await;
        found
    }

    #[cfg(test)]
    pub(crate) async fn first(&self, id: &str) -> Option<String> {
        self.lines.lock().await.get(id)?.items.front().map(|q| q.id.clone())
    }

    /// The prompts due now: the oldest of each live, idle session's queue, if the last one
    /// delivered from it has been taken up; a session that ended loses its queue.
    async fn due(&self) -> Vec<(String, Queued)> {
        let mut lines = self.lines.lock().await;
        let mut due = Vec::new();
        let mut gone = Vec::new();
        let heard = self.sessions.outbox().heard();
        // A command that is no turn of the model's is over before anybody looks.
        let over = |id: &str, turn: &str| heard.turn_end_after(id, turn).is_some();
        for (id, line) in lines.iter_mut() {
            match self.sessions.idle(id).await {
                None => {
                    self.lose(id, line, "the session ended before this went in").await;
                    gone.push(id.clone());
                }
                Some(false) => line.delivered = None,
                Some(true) if line.items.is_empty() => {}
                // Idle at the last scan, and at a dialog since.
                Some(true) if self.sessions.dialog(id).await.is_some() => line.delivered = None,
                Some(true)
                    if line.delivered.as_ref().is_some_and(|(at, turn)| at.elapsed() < SETTLE && !over(id, turn)) => {}
                Some(true) => {
                    let q = line.items.pop_front().expect("not empty");
                    line.delivered = Some((Instant::now(), heard.cursor(id, false).turn));
                    self.report(id, &line.items).await;
                    due.push((id.clone(), q));
                }
            }
        }
        lines.retain(|id, l| !gone.contains(id) && (!l.items.is_empty() || l.delivered.is_some()));
        due
    }

    /// Lets go what a line holds, and says so where it was to be said.
    async fn lose(&self, id: &str, line: &mut Line, why: &str) {
        if line.items.is_empty() {
            return;
        }
        let lost = line.items.drain(..).map(|q| crate::spawner::notice(format!("{why}: {}", q.text))).collect();
        self.sessions.outbox().said(id, lost).await;
        self.report(id, &line.items).await;
    }

    /// The node stops, and keeps none of it.
    pub async fn stops(&self) {
        for (id, line) in self.lines.lock().await.iter_mut() {
            self.lose(id, line, "saarthi's node stopped before this went in").await;
        }
    }

    /// Puts back a prompt whose delivery failed, at the front, for the person to see.
    pub async fn unshift(&self, id: &str, q: Queued) {
        let mut lines = self.lines.lock().await;
        let line = lines.entry(id.to_string()).or_default();
        line.items.push_front(q);
        line.delivered = None;
        self.report(id, &line.items).await;
    }

    async fn report(&self, id: &str, items: &VecDeque<Queued>) {
        let queued = |q: &Queued| event::Queued { id: q.id.clone(), text: q.text.clone(), time_ms: q.time_ms };
        let queue = event::Queue { items: items.iter().map(queued).collect() };
        let state = event::State { queue: Some(queue), ..Default::default() };
        self.sessions.outbox().said(id, vec![wire::fact(Fact::State(state))]).await;
    }
}

/// Delivers queued prompts as their sessions go idle, with `deliver` (the link's prompt
/// delivery), until the node stops.
pub async fn run<F, Fut>(queue: Arc<Queue>, deliver: F)
where
    F: Fn(String, String) -> Fut,
    Fut: std::future::Future<Output = crate::control::Outcome>,
{
    let mut tick = tokio::time::interval(TICK);
    loop {
        tick.tick().await;
        for (id, q) in queue.due().await {
            if let Err(e) = deliver(id.clone(), q.text.clone()).await {
                tracing::warn!(session = %id, error = %e, "a queued prompt could not be delivered");
                queue.unshift(&id, q).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use crate::registry::Record;

    fn record(id: &str, status: &str) -> Record {
        Record {
            pid: std::process::id(),
            session_id: id.into(),
            cwd: "/w".into(),
            started_at: 1,
            status: status.into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        }
    }

    #[tokio::test]
    async fn a_queued_prompt_goes_when_its_session_is_idle_and_one_per_turn() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(64);
        let sessions = Arc::new(Sessions::new(dir.path().into(), outbox, Duration::from_secs(60), Vec::new()));
        sessions.apply_registry(&[record("s", "busy")]).await;
        let queue = Queue::new(sessions.clone());
        queue.push("s", "one", true).await;
        let two = queue.push("s", "two", true).await;
        assert!(queue.due().await.is_empty(), "busy: nothing goes");

        sessions.apply_registry(&[record("s", "idle")]).await;
        let due = queue.due().await;
        assert_eq!(due.iter().map(|(_, q)| q.text.as_str()).collect::<Vec<_>>(), ["one"]);
        // Still idle a moment later: the first has not been taken up yet, so the second waits.
        assert!(queue.due().await.is_empty());
        sessions.apply_registry(&[record("s", "busy")]).await;
        assert!(queue.due().await.is_empty());
        sessions.apply_registry(&[record("s", "idle")]).await;
        assert_eq!(queue.due().await[0].1.id, two);

        // Taken off: sent now or discarded, and gone from the queue either way.
        let three = queue.push("s", "three", true).await;
        assert_eq!(queue.take("s", &three).await.map(|q| q.text).as_deref(), Some("three"));
        assert_eq!(queue.take("s", &three).await, None);

        // A session that ends loses its queue.
        queue.push("s", "four", true).await;
        sessions.apply_registry(&[]).await;
        assert!(queue.due().await.is_empty());
        assert!(queue.lines.lock().await.get("s").is_none());
    }
}
