//! What a node holds, by the five things of it that answer for its sessions, and one made up of memory.
//! Each names the function of `crates/node` or `crates/harness` it stands for.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use saarthi_proto::event::v1::{self as ev, PendingClosed, PendingRequest, SessionStatus, resolution::Decision};
use saarthi_proto::event::v2::{self, Ended, Event, Fact, Item, Reason, Role, Turn, fact::Body};
use saarthi_proto::node::v2::{Arrival, Command, CommandResult, NodeMessage, command::Action, node_message};
use tokio::sync::broadcast;

#[tonic::async_trait]
pub trait Machine: Send + Sync + 'static {
    /// `link::act`, behind `commands::Commands`.
    async fn act(&self, command: Command) -> CommandResult;
    /// `sessions::Sessions::snapshot`.
    fn sessions(&self) -> Vec<ev::Session>;
    /// `pending::Pending::snapshot`.
    fn pending(&self) -> Vec<PendingRequest>;
    /// `Records::read` and `Records::facts` over the session's own transcript, and what the node said of it
    /// with no record: turns, state. No `seq` in any.
    fn events(&self, session: &str) -> Vec<Event>;
    /// What the node tells the hub as it happens: `outbox::Outbox`, which has one reader today.
    fn said(&self) -> broadcast::Receiver<NodeMessage>;
}

pub struct Fake {
    sessions: Mutex<BTreeMap<String, ev::Session>>,
    pending: Mutex<Vec<PendingRequest>>,
    events: Mutex<HashMap<String, Vec<Event>>>,
    said: broadcast::Sender<NodeMessage>,
}

impl Fake {
    pub fn new() -> Arc<Self> {
        let said = broadcast::channel(1024).0;
        Arc::new(Self { sessions: Default::default(), pending: Default::default(), events: Default::default(), said })
    }

    fn tell(&self, body: node_message::Body) {
        let _ = self.said.send(NodeMessage { body: Some(body) });
    }

    pub fn say(&self, id: &str, record: &str, body: Body) {
        let facts = vec![Fact { body: Some(body) }];
        let event = Event { session: id.into(), from_record: record.into(), facts, ..Default::default() };
        self.events.lock().unwrap().entry(id.into()).or_default().push(event.clone());
        self.tell(node_message::Body::Event(Arrival { event: Some(event), ..Default::default() }));
    }

    /// A line of the transcript with one item.
    pub fn line(&self, id: &str, role: Role, text: &str) {
        let record = uuid::Uuid::new_v4().to_string();
        self.say(
            id,
            &record,
            Body::Item(Item { id: record.clone(), role: role.into(), text: text.into(), ..Default::default() }),
        );
    }

    fn set(&self, id: &str, change: impl FnOnce(&mut ev::Session)) {
        let session = {
            let mut all = self.sessions.lock().unwrap();
            let s = all.get_mut(id).unwrap();
            change(s);
            s.clone()
        };
        self.tell(node_message::Body::Session(session));
    }

    fn end(&self, id: &str, reason: Reason, reply: &str, error: &str) {
        let ended = Ended { reason: reason.into(), reply: reply.into(), error: error.into(), ..Default::default() };
        let id_ = format!("t{}", self.events(id).len());
        self.say(id, "", Body::Turn(Turn { id: id_, ended: Some(ended) }));
        self.set(id, |s| s.status = SessionStatus::Idle.into());
    }

    /// A turn: `ask …` has a call held, `fail …` is refused by the API, `long …` goes on until it is ended.
    fn turn(&self, id: &str, prompt: &str) {
        self.set(id, |s| s.status = SessionStatus::Busy.into());
        self.line(id, Role::User, prompt);
        match prompt.split(' ').next() {
            Some("ask") => {
                let request = PendingRequest {
                    id: uuid::Uuid::new_v4().simple().to_string(),
                    session_id: id.into(),
                    kind: ev::PendingKind::Permission.into(),
                    tool_name: "Bash".into(),
                    tool_input_json: r#"{"command":"make"}"#.into(),
                    created_ms: 1,
                };
                self.pending.lock().unwrap().push(request.clone());
                self.tell(node_message::Body::Pending(request));
            }
            Some("fail") => self.end(id, Reason::Error, "", "You've hit your 5-hour limit"),
            Some("long") => {}
            _ => {
                self.line(id, Role::Assistant, &format!("did: {prompt}"));
                self.end(id, Reason::Done, &format!("did: {prompt}"), "");
            }
        }
    }

    pub fn finish(&self, id: &str) {
        self.end(id, Reason::Done, "at last", "");
    }
}

#[tonic::async_trait]
impl Machine for Fake {
    async fn act(&self, c: Command) -> CommandResult {
        let done = CommandResult { command_id: c.id.clone(), ok: true, ..Default::default() };
        let no = |why: &str| CommandResult { command_id: c.id.clone(), error: why.into(), ..Default::default() };
        let id = c.session_id.as_str();
        let live = self.sessions.lock().unwrap().get(id).is_some_and(|s| s.ended_ms.is_none());
        match c.action {
            Some(Action::Spawn(s)) => {
                let new = ev::Session {
                    id: id.into(),
                    harness: "claude-code".into(),
                    cwd: s.cwd,
                    launch: ev::Launch::Spawned.into(),
                    status: SessionStatus::Idle.into(),
                    permission_mode: s.permission_mode,
                    ..Default::default()
                };
                self.sessions.lock().unwrap().insert(id.into(), new);
                self.turn(id, &s.prompt);
            }
            Some(Action::Resume(r)) => {
                self.set(id, |s| s.ended_ms = None);
                self.turn(id, &r.prompt);
            }
            _ if !live && !matches!(c.action, Some(Action::SetKeepAwake(_))) => return no("it is not running"),
            Some(Action::Prompt(p)) => self.turn(id, &p.text),
            Some(Action::Interrupt(_)) => self.end(id, Reason::Interrupted, "", ""),
            Some(Action::Kill(_)) => self.set(id, |s| s.ended_ms = Some(9)),
            Some(Action::Resolve(r)) => {
                let held = {
                    let mut all = self.pending.lock().unwrap();
                    let Some(i) = all.iter().position(|p| p.id == r.pending_id) else { return no("no such request") };
                    all.remove(i)
                };
                let reason = ev::ReleaseReason::Resolved.into();
                self.tell(node_message::Body::PendingClosed(PendingClosed { pending_id: held.id, reason }));
                let said = if matches!(r.decision, Some(Decision::Allow(_))) { "made it" } else { "was not allowed" };
                self.line(id, Role::Assistant, said);
                self.end(id, Reason::Done, said, "");
            }
            _ => {}
        }
        done
    }

    fn sessions(&self) -> Vec<ev::Session> {
        self.sessions.lock().unwrap().values().cloned().collect()
    }

    fn pending(&self) -> Vec<PendingRequest> {
        self.pending.lock().unwrap().clone()
    }

    fn events(&self, session: &str) -> Vec<Event> {
        self.events.lock().unwrap().get(session).cloned().unwrap_or_default()
    }

    fn said(&self) -> broadcast::Receiver<NodeMessage> {
        self.said.subscribe()
    }
}

/// Nothing of a hook's or a line's is read here: a call as an item shows it, from its name and input.
pub fn tool(p: &PendingRequest) -> v2::Tool {
    v2::Tool { kind: v2::ToolKind::Shell.into(), name: p.tool_name.clone(), input: "make".into(), ..Default::default() }
}
