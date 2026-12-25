//! Tool calls the node holds while a person decides on another device (EXP-20261016-rq1401), wherever
//! they come from: a hook, a harness's stream, the node's own question tool. Each is a [`Gate`] and
//! ends in a [`Decision`], which whoever opened it puts in its own words. At a terminal the dialog is
//! drawn at the same time and a keystroke waits for the hook to return, so every hold ends one of five
//! ways: a resolution from the hub, a keystroke at a wrapped terminal, the fixed hold for an unwrapped
//! session running out, the hub gone from a session with a terminal, or the session going away. All
//! but the first end in [`Decision::Leave`], which leaves the dialog to the terminal.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::{Decision, Gate, Question};
use saarthi_proto::event::v1::{PendingKind, PendingRequest, ReleaseReason, Resolution, resolution};
use tokio::sync::{Mutex, oneshot, watch};
use tokio::time::Instant;

use crate::outbox::{Outbox, now_ms};
use crate::refusal::Refusal;

/// How long the hub may be gone before the terminals get their dialogs back. A link that flaps
/// or a hub that restarts is back sooner (the link tries again after 1, 3 and 7 s), so a
/// request stays answerable on the phone through either; past it a person at the terminal is
/// kept waiting for nobody.
pub const HUB_AWAY: Duration = Duration::from_secs(10);

/// How long an answered question may still look open: claude's registry says so for 10 to 40 ms and its
/// transcript for some 120 (RUN-20261224-n6vw4q).
const JUST_ANSWERED: Duration = Duration::from_secs(5);

pub struct Pending {
    outbox: Outbox,
    /// Since when the node has had no link to the hub; None while it has one.
    unlinked: watch::Sender<Option<Instant>>,
    held: Mutex<HashMap<String, Held>>,
    /// When each session's question was last answered through its hook, which does not always say which
    /// call it is for.
    answered: std::sync::Mutex<HashMap<String, Instant>>,
}

struct Held {
    request: PendingRequest,
    questions: Vec<Question>,
    release: oneshot::Sender<(Decision, ReleaseReason)>,
}

impl Pending {
    pub fn new(outbox: Outbox) -> Arc<Self> {
        Arc::new(Self {
            outbox,
            unlinked: watch::Sender::new(None),
            held: Mutex::new(HashMap::new()),
            answered: Default::default(),
        })
    }

    /// The link to the hub came up, or is down: from the first of several failed attempts.
    pub fn linked(&self, up: bool) {
        self.unlinked.send_if_modified(|since| {
            let changed = since.is_none() != up;
            if changed {
                *since = (!up).then(Instant::now);
            }
            changed
        });
    }

    /// Returns once the hub has been gone for [`HUB_AWAY`], now or later.
    async fn hub_away(&self) {
        let mut unlinked = self.unlinked.subscribe();
        loop {
            let since = *unlinked.borrow_and_update();
            let away = async {
                match since {
                    Some(since) => tokio::time::sleep_until(since + HUB_AWAY).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = away => return,
                _ = unlinked.changed() => {}
            }
        }
    }

    /// Holds a call of `session` for at most `hold` and returns what was decided. With a `terminal` to
    /// answer at, it is held only while the hub is there.
    pub async fn hold(self: &Arc<Self>, session: &str, gate: &Gate, hold: Duration, terminal: bool) -> Decision {
        let away = self.unlinked.borrow().is_some_and(|since| since.elapsed() >= HUB_AWAY);
        if terminal && away {
            return Decision::Leave;
        }
        let kind = if gate.questions.is_empty() { PendingKind::Permission } else { PendingKind::Question };
        let request = PendingRequest {
            id: uuid::Uuid::new_v4().simple().to_string(),
            session_id: session.to_string(),
            kind: kind.into(),
            tool_name: gate.tool.clone(),
            tool_input_json: gate.input.to_string(),
            created_ms: now_ms(),
        };
        let id = request.id.clone();
        let (release, released) = oneshot::channel();
        let held = Held { request: request.clone(), questions: gate.questions.clone(), release };
        self.held.lock().await.insert(id.clone(), held);
        self.outbox.pending(request).await;

        // If the harness gives up on it (it exited, or its own timeout fired), this
        // future is dropped and the guard closes the request.
        let mut guard = Guard { pending: self.clone(), id: Some(id.clone()) };
        let (decision, reason) = tokio::select! {
            released = released => released.unwrap_or((Decision::Leave, ReleaseReason::SessionEnded)),
            _ = async {
                tokio::select! {
                    _ = tokio::time::sleep(hold) => {}
                    _ = self.hub_away(), if terminal => {}
                }
            } => {
                self.held.lock().await.remove(&id);
                (Decision::Leave, ReleaseReason::Timeout)
            }
        };
        guard.id = None;
        self.outbox.pending_closed(&id, reason).await;
        decision
    }

    /// Applies a resolution from the hub. An error says why it was refused and leaves the
    /// request held.
    pub async fn resolve(&self, resolution: &Resolution) -> Result<(), Refusal> {
        let mut held = self.held.lock().await;
        let Some(h) = held.get(&resolution.pending_id) else {
            return Err(Refusal::missing("no such pending request on this node; it may have been released"));
        };
        let decision = match &resolution.decision {
            Some(resolution::Decision::Allow(_)) => Decision::Allow,
            Some(resolution::Decision::Deny(deny)) => Decision::Deny(deny.message.clone()),
            Some(resolution::Decision::Answers(answers)) => {
                if h.request.kind() != PendingKind::Question {
                    return Err(Refusal::invalid("answers apply only to a question"));
                }
                Decision::Answers(checked(&h.questions, answers).map_err(Refusal::invalid)?)
            }
            None => return Err(Refusal::invalid("the resolution has no decision")),
        };
        let h = held.remove(&resolution.pending_id).expect("checked above");
        if h.request.kind() == PendingKind::Question {
            let mut answered = self.answered.lock().expect("not poisoned");
            answered.retain(|_, at| at.elapsed() < JUST_ANSWERED);
            answered.insert(h.request.session_id.clone(), Instant::now());
        }
        let _ = h.release.send((decision, ReleaseReason::Resolved));
        Ok(())
    }

    /// Releases every request held for a session, leaving the decision to its terminal.
    pub async fn release_session(&self, session_id: &str, reason: ReleaseReason) {
        let mut held = self.held.lock().await;
        let ids: Vec<String> =
            held.iter().filter(|(_, h)| h.request.session_id == session_id).map(|(id, _)| id.clone()).collect();
        for id in ids {
            if let Some(h) = held.remove(&id) {
                let _ = h.release.send((Decision::Leave, reason));
            }
        }
    }

    /// Whether a question of the session was answered through its hook just now, though the harness may
    /// not have said so yet. Another it asks since is held first.
    pub fn just_answered(&self, session_id: &str) -> bool {
        let answered = self.answered.lock().expect("not poisoned");
        answered.get(session_id).is_some_and(|at| at.elapsed() < JUST_ANSWERED)
    }

    /// Whether a request of the session is held.
    pub async fn holds(&self, session_id: &str) -> bool {
        self.held.lock().await.values().any(|h| h.request.session_id == session_id)
    }

    /// The requests held now, for the registration after a (re)connect.
    pub async fn snapshot(&self) -> Vec<PendingRequest> {
        self.held.lock().await.values().map(|h| h.request.clone()).collect()
    }
}

struct Guard {
    pending: Arc<Pending>,
    id: Option<String>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            let pending = self.pending.clone();
            tokio::spawn(async move {
                pending.held.lock().await.remove(&id);
                pending.outbox.pending_closed(&id, ReleaseReason::SessionEnded).await;
            });
        }
    }
}

/// The answers by question, checked: keys are the exact question texts and every question is answered
/// (EXP-20261016-rq1404), one that takes one answer with one, another with at most its options and one
/// in the person's own words.
fn checked(
    questions: &[Question],
    answers: &saarthi_proto::event::v1::Answers,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut out = BTreeMap::new();
    for q in questions {
        let text = &q.text;
        let Some(answer) = answers.answers.get(text) else {
            return Err(format!("no answer for the question {text:?}"));
        };
        let (given, most) = (answer.values.len(), if q.multi { q.options.len() + 1 } else { 1 });
        if q.multi && (given == 0 || given > most) {
            return Err(format!("{text:?} takes between 1 and {most} answers"));
        }
        if !q.multi && given != 1 {
            return Err(format!("{text:?} takes exactly one answer"));
        }
        out.insert(text.clone(), answer.values.clone());
    }
    if let Some(extra) = answers.answers.keys().find(|k| !questions.iter().any(|q| q.text == **k)) {
        return Err(format!("{extra:?} is not one of the questions"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v1::{AnswerValue, Answers, Deny};
    use saarthi_proto::node::v2::{NodeMessage, node_message::Body};
    use serde_json::json;

    fn permission() -> Gate {
        Gate { tool: "Bash".into(), input: json!({"command": "rm -rf build"}), ..Default::default() }
    }

    fn question() -> Gate {
        let ask = |text: &str, multi, options: &[&str]| Question {
            text: text.into(),
            multi,
            options: options.iter().map(|o| (o.to_string(), String::new())).collect(),
            ..Default::default()
        };
        let questions =
            vec![ask("Which db?", false, &["sqlite", "postgres"]), ask("Which targets?", true, &["darwin", "linux"])];
        Gate { tool: "AskUserQuestion".into(), questions, ..Default::default() }
    }

    /// Waits for the request the node reported to the hub.
    async fn reported(rx: &mut tokio::sync::mpsc::Receiver<NodeMessage>) -> PendingRequest {
        loop {
            if let Some(Body::Pending(p)) = rx.recv().await.unwrap().body {
                return p;
            }
        }
    }

    async fn closed(rx: &mut tokio::sync::mpsc::Receiver<NodeMessage>) -> ReleaseReason {
        loop {
            if let Some(Body::PendingClosed(c)) = rx.recv().await.unwrap().body {
                return c.reason();
            }
        }
    }

    fn resolution(id: &str, decision: resolution::Decision) -> Resolution {
        Resolution { pending_id: id.to_string(), decision: Some(decision) }
    }

    fn answers(pairs: &[(&str, &[&str])]) -> resolution::Decision {
        resolution::Decision::Answers(Answers {
            answers: pairs
                .iter()
                .map(|(q, v)| {
                    let values = v.iter().map(|s| s.to_string()).collect();
                    (q.to_string(), AnswerValue { values })
                })
                .collect(),
        })
    }

    #[tokio::test]
    async fn a_resolution_answers_the_hook() {
        let (outbox, mut rx) = Outbox::new(16);
        let pending = Pending::new(outbox);
        let hold = {
            let pending = pending.clone();
            tokio::spawn(async move { pending.hold("s1", &permission(), Duration::from_secs(10), true).await })
        };
        let p = reported(&mut rx).await;
        assert_eq!(p.kind(), PendingKind::Permission);
        assert_eq!(pending.snapshot().await.len(), 1);
        let deny = Deny { message: "not now".into() };
        pending.resolve(&resolution(&p.id, resolution::Decision::Deny(deny))).await.unwrap();
        assert_eq!(hold.await.unwrap(), Decision::Deny("not now".into()));
        assert_eq!(closed(&mut rx).await, ReleaseReason::Resolved);
        assert!(pending.snapshot().await.is_empty());
        let again = resolution(&p.id, resolution::Decision::Allow(Default::default()));
        assert!(pending.resolve(&again).await.is_err());
    }

    #[tokio::test]
    async fn an_unanswered_hold_falls_through_to_the_terminal() {
        let (outbox, mut rx) = Outbox::new(16);
        let pending = Pending::new(outbox);
        let decision = pending.hold("s1", &permission(), Duration::from_millis(50), true).await;
        assert_eq!(decision, Decision::Leave);
        reported(&mut rx).await;
        assert_eq!(closed(&mut rx).await, ReleaseReason::Timeout);
        assert!(pending.snapshot().await.is_empty());
    }

    /// A hold as a spawned task, once reported.
    async fn holding(
        pending: &Arc<Pending>,
        rx: &mut tokio::sync::mpsc::Receiver<NodeMessage>,
        terminal: bool,
    ) -> tokio::task::JoinHandle<Decision> {
        let pending = pending.clone();
        let hold =
            tokio::spawn(async move { pending.hold("s1", &permission(), Duration::from_secs(120), terminal).await });
        reported(rx).await;
        hold
    }

    #[tokio::test(start_paused = true)]
    async fn a_terminal_gets_its_dialog_back_once_the_hub_is_away() {
        let (outbox, mut rx) = Outbox::new(16);
        let pending = Pending::new(outbox);
        let start = Instant::now();
        let bare = holding(&pending, &mut rx, true).await;
        let spawned = holding(&pending, &mut rx, false).await;

        // A link that flaps lets go of nothing, however often it does.
        for _ in 0..10 {
            pending.linked(false);
            tokio::time::sleep(Duration::from_secs(1)).await;
            pending.linked(true);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        assert!(!bare.is_finished());

        // Gone, through attempts that fail: held no longer than the grace, from the drop on.
        pending.linked(false);
        let gone = Instant::now();
        tokio::time::sleep(Duration::from_secs(3)).await;
        pending.linked(false);
        assert_eq!(bare.await.unwrap(), Decision::Leave);
        assert_eq!(gone.elapsed().as_secs(), HUB_AWAY.as_secs());
        assert_eq!(closed(&mut rx).await, ReleaseReason::Timeout);

        // Meanwhile one from a terminal is neither held nor reported; one with none is.
        let asked = Instant::now();
        assert_eq!(pending.hold("s1", &permission(), Duration::from_secs(120), true).await, Decision::Leave);
        assert_eq!(asked.elapsed(), Duration::ZERO);
        assert!(rx.try_recv().is_err());
        assert!(!spawned.is_finished());

        // Back: held again.
        pending.linked(true);
        let again = holding(&pending, &mut rx, true).await;
        tokio::time::sleep(Duration::from_secs(60)).await;
        assert!(!again.is_finished());
        // The spawned session's had its whole hold.
        spawned.await.unwrap();
        assert_eq!(start.elapsed().as_secs(), 120);
    }

    #[tokio::test]
    async fn releasing_a_session_and_dropping_a_hold_close_it() {
        let (outbox, mut rx) = Outbox::new(16);
        let pending = Pending::new(outbox);
        let hold = {
            let pending = pending.clone();
            tokio::spawn(async move { pending.hold("s1", &permission(), Duration::from_secs(10), true).await })
        };
        reported(&mut rx).await;
        pending.release_session("s1", ReleaseReason::Keystroke).await;
        assert_eq!(hold.await.unwrap(), Decision::Leave);
        assert_eq!(closed(&mut rx).await, ReleaseReason::Keystroke);

        // Claude Code giving up on the hook drops the handler's future.
        let hold = {
            let pending = pending.clone();
            tokio::spawn(async move { pending.hold("s2", &permission(), Duration::from_secs(10), true).await })
        };
        reported(&mut rx).await;
        hold.abort();
        assert_eq!(closed(&mut rx).await, ReleaseReason::SessionEnded);
        assert!(pending.snapshot().await.is_empty());
    }

    #[tokio::test]
    async fn answers_are_checked_against_the_questions() {
        let (outbox, mut rx) = Outbox::new(16);
        let pending = Pending::new(outbox);
        let hold = {
            let pending = pending.clone();
            tokio::spawn(async move { pending.hold("s1", &question(), Duration::from_secs(10), true).await })
        };
        let p = reported(&mut rx).await;
        assert_eq!(p.kind(), PendingKind::Question);
        let bad = [
            answers(&[("Which db?", &["sqlite"])]),
            answers(&[("Which db?", &["sqlite", "postgres"]), ("Which targets?", &["linux"])]),
            answers(&[("Which db?", &["a"]), ("Which targets?", &["a", "b", "c", "d"])]),
            answers(&[("Which db?", &["a"]), ("Which targets?", &["a"]), ("Other?", &["a"])]),
        ];
        for decision in bad {
            assert!(pending.resolve(&resolution(&p.id, decision)).await.is_err());
        }
        let good = answers(&[("Which db?", &["a key-value store"]), ("Which targets?", &["darwin", "linux"])]);
        pending.resolve(&resolution(&p.id, good)).await.unwrap();
        let Decision::Answers(given) = hold.await.unwrap() else { panic!("not answered") };
        assert_eq!(given["Which db?"], ["a key-value store"]);
        assert_eq!(given["Which targets?"], ["darwin", "linux"]);
    }
}
