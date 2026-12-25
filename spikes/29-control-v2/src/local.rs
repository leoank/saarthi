//! The node answering for its own sessions while the hub is away (section 5.7): every call of the services
//! its socket carries, from what a [`Machine`] holds. The same code with [`Hub`] beside it stands in for the
//! hub, so that one client can be led from one to the other and back.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_stream::try_stream;
use saarthi_proto::control::v2::{failure::Why, *};
use saarthi_proto::event::v1::{self as ev, resolution::Decision as Told};
use saarthi_proto::event::v2::{self, Before, Event, Fact, Reason, Role, fact::Body};
use saarthi_proto::node::v2::{self as node, Command, CommandResult, command::Action, node_message};
use tokio::sync::watch;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::failure::fail;
use crate::machine::{Machine, tool};

type Out<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;
type Answer<T> = Result<Response<T>, Status>;

/// What only the hub has: the numbers of events, who launched what, the labels, and request ids for good.
#[derive(Default)]
struct Record {
    events: HashMap<String, Vec<Event>>,
    launched: HashMap<String, (String, HashMap<String, String>)>,
}

/// One end that answers.
struct Side {
    machine: Arc<dyn Machine>,
    record: Option<Mutex<Record>>,
    started: Mutex<HashMap<String, Started>>,
    asked: Mutex<u32>,
}

/// A machine's socket: the hub answers on it while `up`, else the node.
pub struct Socket {
    up: watch::Receiver<bool>,
    hub: Arc<Side>,
    node: Arc<Side>,
}

impl Clone for Socket {
    fn clone(&self) -> Self {
        Self { up: self.up.clone(), hub: self.hub.clone(), node: self.node.clone() }
    }
}

fn needs_hub(what: &str) -> Status {
    fail(format!("the hub is away, and {what} needs it"), Why::Away(Away { hub: true, node: String::new() }))
}

impl Side {
    fn new(machine: Arc<dyn Machine>, record: Option<Record>) -> Arc<Self> {
        Arc::new(Self {
            machine,
            record: record.map(Mutex::new),
            started: Default::default(),
            asked: Default::default(),
        })
    }

    /// The hub's record takes what the node said since: its lines first and then what had none, as an outbox
    /// sent again and a transcript read again come.
    fn ingest(&self) {
        let mut record = self.record.as_ref().unwrap().lock().unwrap();
        for s in self.machine.sessions() {
            let kept = record.events.entry(s.id.clone()).or_default();
            let mut new = self.machine.events(&s.id).split_off(kept.len());
            new.sort_by_key(|e| e.from_record.is_empty());
            for mut e in new {
                e.seq = kept.len() as u64 + 1;
                kept.push(e);
            }
        }
    }

    fn events(&self, id: &str) -> Vec<Event> {
        match &self.record {
            Some(r) => {
                self.ingest();
                r.lock().unwrap().events.get(id).cloned().unwrap_or_default()
            }
            None => self.machine.events(id),
        }
    }

    /// How many of `events` are at or before `c`, each side by its own part of the cursor.
    fn place(&self, events: &[Event], c: &Cursor) -> Option<usize> {
        if self.record.is_some() && c.seq > 0 {
            return Some((c.seq as usize).min(events.len()));
        }
        if c.record.is_empty() {
            return (c.seq == 0).then_some(0);
        }
        events.iter().rposition(|e| e.from_record == c.record).map(|i| i + 1)
    }

    fn cursor(&self, events: &[Event]) -> Option<Cursor> {
        let record = events.iter().rev().find(|e| !e.from_record.is_empty()).map(|e| e.from_record.clone());
        Some(Cursor { seq: events.last().map_or(0, |e| e.seq), reading: 0, record: record.unwrap_or_default() })
    }

    fn view(&self, s: ev::Session) -> Session {
        let events = self.events(&s.id);
        let waits = self.machine.pending().iter().any(|p| p.session_id == s.id);
        let state = match (s.ended_ms, s.status()) {
            (Some(_), _) => State::Ended,
            _ if waits => State::Waiting,
            (_, ev::SessionStatus::Busy) => State::Busy,
            _ => State::Idle,
        };
        let ended = events.iter().rev().flat_map(|e| &e.facts).find_map(|f| match &f.body {
            Some(Body::Turn(v2::Turn { ended: Some(e), .. })) => Some(e.clone()),
            _ => None,
        });
        let mut can = vec![Act::Read];
        match state {
            State::Ended => can.push(Act::Resume),
            _ => can.extend([Act::Send, Act::Interrupt, Act::Kill, Act::SetModel, Act::SetMode]),
        }
        let (launched_by, labels) = match &self.record {
            Some(r) => r.lock().unwrap().launched.get(&s.id).cloned().unwrap_or_default(),
            None => Default::default(),
        };
        let label = |value| Label { value, set: Setter::App.into(), by: launched_by.clone() };
        Session {
            id: s.id,
            node: "n1".into(),
            harness: s.harness,
            harness_session: s.harness_session,
            cwd: s.cwd,
            origin: s.launch,
            state: state.into(),
            ended_ms: s.ended_ms.unwrap_or_default(),
            title: s.title,
            mode: s.permission_mode,
            last_turn: ended.map(|e| LastTurn { reason: e.reason, error: e.error, ended_ms: 0 }),
            labels: labels.into_iter().map(|(k, v)| (k, label(v))).collect(),
            launched_by,
            caps: s.caps,
            can: can.into_iter().map(Into::into).collect(),
            ..Default::default()
        }
    }

    fn sessions(&self) -> Vec<Session> {
        self.machine.sessions().into_iter().map(|s| self.view(s)).collect()
    }

    fn session(&self, id: &str) -> Result<Session, Status> {
        self.sessions().into_iter().find(|s| s.id == id).ok_or_else(|| Status::not_found("no such session"))
    }

    fn open(&self, p: ev::PendingRequest) -> OpenRequest {
        OpenRequest {
            tool: Some(tool(&p)),
            id: p.id,
            session: p.session_id,
            kind: p.kind,
            input_json: p.tool_input_json,
            created_ms: p.created_ms,
            can_resolve: true,
            ..Default::default()
        }
    }

    /// A filter a node cannot judge is refused, not passed over: a list that lacks its filter is wrong.
    fn judge(&self, f: &Filter) -> Result<(), Status> {
        let labels = !f.labels.is_empty() || !f.without.is_empty();
        if self.record.is_none() && (labels || !f.launched_by.is_empty() || !f.text.is_empty()) {
            return Err(needs_hub("a filter by label, launcher or words"));
        }
        Ok(())
    }

    fn keeps(&self, f: &Filter, s: &Session) -> bool {
        let ended = s.state() == State::Ended;
        (match f.life() {
            Life::Live => !ended,
            Life::Ended => ended,
            Life::Unspecified | Life::Both => true,
        }) && (f.session.is_empty() || f.session == s.id)
            && (f.node.is_empty() || f.node == "n1" || f.node == "ghost001")
            && (f.launched_by.is_empty() || f.launched_by == "me" || f.launched_by == s.launched_by)
            && f.labels.iter().all(|(k, v)| s.labels.get(k).is_some_and(|l| l.value == *v))
    }

    async fn act(&self, id: &str, action: Action) -> Result<CommandResult, Status> {
        if !matches!(action, Action::Spawn(_) | Action::Fork(_) | Action::Resume(_) | Action::SetKeepAwake(_))
            && self.session(id)?.state() == State::Ended
        {
            return Err(fail("the session has ended", Why::State(WrongState { is: State::Ended.into() })));
        }
        let id = id.to_string();
        let r =
            self.machine.act(Command { id: uuid::Uuid::new_v4().to_string(), session_id: id, action: Some(action) });
        let r = r.await;
        // A node says why in words alone: what a program is to know of it has to come with them.
        if r.ok { Ok(r) } else { Err(Status::failed_precondition(r.error)) }
    }

    /// Asked twice, done once.
    fn before(&self, request_id: &str) -> Option<Started> {
        self.started.lock().unwrap().get(request_id).filter(|_| !request_id.is_empty()).cloned()
    }

    async fn start(&self, r: StartRequest) -> Result<Started, Status> {
        if let Some(s) = self.before(&r.request_id) {
            return Ok(s);
        }
        // `slow …`: the machine is still at it, then its answer is lost, then it is there.
        if r.prompt.starts_with("slow") {
            let mut asked = self.asked.lock().unwrap();
            *asked += 1;
            match *asked {
                1 => return Ok(Started { starting: true, ..Default::default() }),
                2 => return Err(fail("no answer in time", Why::Unsure(Unsure {}))),
                _ => {}
            }
        }
        if self.record.is_none() && !matches!(r.account.as_str(), "" | "local") {
            return Err(needs_hub("one of its accounts"));
        }
        let id = format!("s_{}", &uuid::Uuid::new_v4().simple().to_string()[..24]);
        if let Some(record) = &self.record {
            record.lock().unwrap().launched.insert(id.clone(), ("client:yajna".into(), r.labels));
        }
        let profile = if r.profile == "host" { String::new() } else { r.profile };
        let action = match r.from {
            None => Action::Spawn(node::Spawn {
                cwd: r.cwd,
                prompt: r.prompt,
                model: r.model,
                create: r.create,
                permission_mode: r.mode,
                profile,
                harness: r.harness,
                ..Default::default()
            }),
            Some(from) => {
                // `spawner::for_a_fork` has the standing and the memory; the point is a turn's last record.
                let point =
                    self.events(&from.session).iter().rev().flat_map(|e| &e.facts).find_map(|f| match &f.body {
                        Some(Body::Turn(v2::Turn { ended: Some(e), .. })) => Some(e.last_record.clone()),
                        _ => None,
                    });
                let at = if from.at.is_empty() { point } else { Some(from.at) };
                let line = at.ok_or_else(|| Status::failed_precondition("it has finished no turn yet"))?;
                Action::Fork(node::Fork { cwd: r.cwd, prompt: r.prompt, last_line_id: line, ..Default::default() })
            }
        };
        self.act(&id, action).await?;
        let started = Started { session: id, cursor: Some(Cursor::default()), ..Default::default() };
        self.started.lock().unwrap().insert(r.request_id, started.clone());
        Ok(started)
    }

    async fn resume(&self, r: ResumeRequest) -> Result<Started, Status> {
        if let Some(s) = self.before(&r.request_id) {
            return Ok(s);
        }
        if self.session(&r.session)?.state() != State::Ended {
            let is = self.session(&r.session)?.state;
            return Err(fail("the session is still running", Why::State(WrongState { is })));
        }
        let cursor = self.cursor(&self.events(&r.session));
        self.act(&r.session, Action::Resume(node::Resume { prompt: r.prompt, model: r.model, ..Default::default() }))
            .await?;
        let started = Started { session: r.session, cursor, ..Default::default() };
        self.started.lock().unwrap().insert(r.request_id, started.clone());
        Ok(started)
    }

    async fn send(&self, r: SendRequest) -> Result<SendResponse, Status> {
        let cursor = self.cursor(&self.events(&r.session));
        let queue = r.when() == When::Queued;
        if r.when() == When::Interrupt {
            self.act(&r.session, Action::Interrupt(node::Interrupt { then_prompt: Some(r.text) })).await?;
            return Ok(SendResponse { cursor, ..Default::default() });
        }
        let attachments = r.attachments.into_iter().map(|a| node::Attachment { name: a.name, data: a.data }).collect();
        let done = self.act(&r.session, Action::Prompt(node::Prompt { text: r.text, queue, attachments })).await?;
        Ok(SendResponse { queued: if done.queued { "q".into() } else { String::new() }, note: done.note, cursor })
    }

    /// Where a stream begins, and what the first event says of it.
    fn begin(&self, r: &EventsRequest) -> (usize, Event) {
        let events = self.events(&r.session);
        let mut before = Event { session: r.session.clone(), ..Default::default() };
        before.facts = vec![Fact { body: Some(Body::Before(Before::default())) }];
        if let Some(c) = &r.after
            && let Some(at) = self.place(&events, c)
        {
            // Told by the part of the cursor it went by.
            if self.record.is_some() && c.seq > 0 {
                before.seq = at as u64
            } else {
                before.from_record = c.record.clone()
            }
            return (at, before);
        }
        let end =
            r.before.as_ref().and_then(|c| self.place(&events, c)).map_or(events.len(), |at| at.saturating_sub(1));
        let at = if r.tail == 0 { 0 } else { end.saturating_sub(r.tail as usize) };
        if self.record.is_some() {
            before.seq = at as u64;
        }
        (at, before)
    }

    fn stream(self: Arc<Self>, r: EventsRequest) -> Out<Event> {
        Box::pin(try_stream! {
            // Listened to before the record is read, so that nothing falls between.
            let mut said = self.machine.said();
            let (mut at, before) = self.begin(&r);
            yield before;
            let end = r.before.as_ref().and_then(|c| self.place(&self.events(&r.session), c)).map(|at| at - 1);
            loop {
                let events = self.events(&r.session);
                for e in &events[at..end.unwrap_or(events.len())] {
                    yield e.clone();
                }
                at = events.len();
                if !r.follow || end.is_some() || said.recv().await.is_err() {
                    break;
                }
            }
        })
    }

    async fn awaits(&self, r: WaitRequest) -> Result<WaitResponse, Status> {
        let mut said = self.machine.said();
        let asks = |e: &Event| {
            e.facts
                .iter()
                .any(|f| matches!(&f.body, Some(Body::Item(i)) if i.role() == Role::User && i.parent.is_empty()))
        };
        let events = self.events(&r.session);
        let after = match &r.after {
            Some(c) => self.place(&events, c).unwrap_or(0),
            None => events.iter().rposition(asks).unwrap_or(0),
        };
        let over = tokio::time::sleep(Duration::from_secs(if r.timeout_s == 0 { 300 } else { r.timeout_s.into() }));
        tokio::pin!(over);
        loop {
            let events = self.events(&r.session);
            for (i, e) in events.iter().enumerate().skip(after) {
                if let Some(turn) = e.facts.iter().find_map(|f| match &f.body {
                    Some(Body::Turn(t)) if t.ended.is_some() => Some(t.clone()),
                    _ => None,
                }) {
                    let what = Some(wait_response::What::Turn(turn));
                    return Ok(WaitResponse { what, cursor: self.cursor(&events[..=i]), time_ms: e.time_ms });
                }
            }
            if r.or_request
                && let Some(p) = self.machine.pending().into_iter().find(|p| p.session_id == r.session)
            {
                let what = Some(wait_response::What::Request(self.open(p)));
                return Ok(WaitResponse { what, cursor: self.cursor(&events), ..Default::default() });
            }
            if self.session(&r.session)?.state() == State::Ended {
                let ended = v2::Ended { reason: Reason::Ended.into(), ..Default::default() };
                let what = Some(wait_response::What::Turn(v2::Turn { ended: Some(ended), ..Default::default() }));
                return Ok(WaitResponse { what, cursor: self.cursor(&events), ..Default::default() });
            }
            tokio::select! {
                _ = said.recv() => {}
                _ = &mut over => return Ok(WaitResponse { cursor: self.cursor(&events[..after]), ..Default::default() }),
            }
        }
    }

    fn requests(&self, f: &Filter) -> Vec<OpenRequest> {
        let kept: HashSet<String> = self.sessions().into_iter().filter(|s| self.keeps(f, s)).map(|s| s.id).collect();
        self.machine.pending().into_iter().filter(|p| kept.contains(&p.session_id)).map(|p| self.open(p)).collect()
    }

    fn watch(self: Arc<Self>, f: Filter) -> Out<Update> {
        use update::Body as U;
        let up = |body| Update { body: Some(body) };
        Box::pin(try_stream! {
            let mut said = self.machine.said();
            yield up(U::Node(self.this()));
            let mut shown = HashSet::new();
            for s in self.sessions() {
                if self.keeps(&f, &s) && (f.life() != Life::Unspecified || s.state() != State::Ended) {
                    shown.insert(s.id.clone());
                    yield up(U::Session(s));
                }
            }
            for r in self.requests(&f) {
                yield up(U::Request(r));
            }
            yield up(U::Ready(Ready {}));
            while let Ok(m) = said.recv().await {
                match m.body {
                    Some(node_message::Body::Session(s)) => {
                        let s = self.view(s);
                        if self.keeps(&f, &s) {
                            shown.insert(s.id.clone());
                            yield up(U::Session(s));
                        } else if shown.remove(&s.id) {
                            yield up(U::Left(s.id));
                        }
                    }
                    Some(node_message::Body::Pending(p)) if shown.contains(&p.session_id) => yield up(U::Request(self.open(p))),
                    Some(node_message::Body::PendingClosed(p)) => {
                        let reason = v2::CloseReason::Resolved.into();
                        yield up(U::Closed(v2::RequestClosed { id: p.pending_id, reason, ..Default::default() }));
                    }
                    _ => {}
                }
            }
        })
    }

    fn this(&self) -> Node {
        Node {
            id: "n1".into(),
            name: "ghost001".into(),
            version: "0.30.0".into(),
            connected: self.record.is_some(),
            spawn_roots: vec!["/srv".into()],
            harnesses: vec![Harness { name: "claude-code".into(), caps: None }],
            can: vec![NodeAct::Start.into()],
            ..Default::default()
        }
    }
}

impl Socket {
    pub fn new(machine: Arc<dyn Machine>) -> (Self, watch::Sender<bool>) {
        let (tx, up) = watch::channel(true);
        let hub = Side::new(machine.clone(), Some(Record::default()));
        (Self { up, hub, node: Side::new(machine, None) }, tx)
    }

    fn side(&self) -> Arc<Side> {
        if *self.up.borrow() { self.hub.clone() } else { self.node.clone() }
    }

    fn away(&self) -> bool {
        !*self.up.borrow()
    }

    /// A call that is the hub's alone.
    fn hub_only<T>(&self, what: &str) -> Answer<T> {
        if self.away() { Err(needs_hub(what)) } else { Err(Status::unimplemented("not in this stand-in")) }
    }

    /// A stream of the side that answers now, ended when the other one does.
    fn on_this_side<T: Send + 'static>(&self, mut inner: Out<T>) -> Out<T> {
        let mut up = self.up.clone();
        up.mark_unchanged();
        Box::pin(try_stream! {
            loop {
                let next = tokio::select! {
                    m = inner.next() => m,
                    _ = up.changed() => Some(Err(fail("another answers here now", Why::Again(Again {})))),
                };
                let Some(next) = next else { break };
                yield next?;
            }
        })
    }

    async fn on(&self, id: &str, action: Action) -> Result<CommandResult, Status> {
        self.side().act(id, action).await
    }

    pub async fn serve(self, listener: tokio::net::TcpListener) {
        tonic::transport::Server::builder()
            .add_service(hub_server::HubServer::new(self.clone()))
            .add_service(sessions_server::SessionsServer::new(self.clone()))
            .add_service(requests_server::RequestsServer::new(self.clone()))
            .add_service(watch_server::WatchServer::new(self.clone()))
            .add_service(nodes_server::NodesServer::new(self))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await
            .unwrap();
    }
}

#[tonic::async_trait]
impl hub_server::Hub for Socket {
    async fn hello(&self, _: Request<HelloRequest>) -> Answer<HelloResponse> {
        let launcher = if self.away() { "" } else { "client:yajna" }.into();
        let you = You { launcher, node: "n1".into(), ..Default::default() };
        let (hub_away, revision) = (self.away(), 1);
        Ok(Response::new(HelloResponse { version: "0.30.0".into(), revision, oldest: 1, hub_away, you: Some(you) }))
    }
}

#[tonic::async_trait]
impl sessions_server::Sessions for Socket {
    async fn start(&self, r: Request<StartRequest>) -> Answer<Started> {
        self.side().start(r.into_inner()).await.map(Response::new)
    }
    async fn resume(&self, r: Request<ResumeRequest>) -> Answer<Started> {
        self.side().resume(r.into_inner()).await.map(Response::new)
    }
    async fn send(&self, r: Request<SendRequest>) -> Answer<SendResponse> {
        self.side().send(r.into_inner()).await.map(Response::new)
    }
    async fn unqueue(&self, r: Request<UnqueueRequest>) -> Answer<UnqueueResponse> {
        let r = r.into_inner();
        self.on(&r.session, Action::Unqueue(node::Unqueue { queued_id: r.queued, send: r.send })).await?;
        Ok(Response::new(UnqueueResponse::default()))
    }
    async fn interrupt(&self, r: Request<InterruptRequest>) -> Answer<InterruptResponse> {
        self.on(&r.into_inner().session, Action::Interrupt(node::Interrupt { then_prompt: None })).await?;
        Ok(Response::new(InterruptResponse {}))
    }
    async fn kill(&self, r: Request<KillRequest>) -> Answer<KillResponse> {
        let done = self.on(&r.into_inner().session, Action::Kill(node::Kill {})).await?;
        Ok(Response::new(KillResponse { was_over: done.gone }))
    }
    async fn set_model(&self, r: Request<SetModelRequest>) -> Answer<SetModelResponse> {
        let r = r.into_inner();
        let done = self.on(&r.session, Action::SetModel(node::SetModel { model: r.model, effort: r.effort })).await?;
        Ok(Response::new(SetModelResponse { note: done.note }))
    }
    async fn set_mode(&self, r: Request<SetModeRequest>) -> Answer<SetModeResponse> {
        let r = r.into_inner();
        let done = self.on(&r.session, Action::SetPermissionMode(node::SetPermissionMode { mode: r.mode })).await?;
        Ok(Response::new(SetModeResponse { note: done.note }))
    }
    async fn set_account(&self, r: Request<SetAccountRequest>) -> Answer<SetAccountResponse> {
        let r = r.into_inner();
        if self.away() && r.account != "local" {
            return self.hub_only("one of its accounts");
        }
        let action = Action::SwitchAccount(node::SwitchAccount { claude_token: r.account });
        self.on(&r.session, action).await?;
        Ok(Response::new(SetAccountResponse { at_resume: false }))
    }
    async fn task_output(&self, r: Request<TaskOutputRequest>) -> Answer<TaskOutputResponse> {
        let r = r.into_inner();
        let done = self.on(&r.session, Action::TaskOutput(node::TaskOutput { task_id: r.task })).await?;
        Ok(Response::new(TaskOutputResponse { output: done.output, truncated: done.truncated }))
    }
    async fn stop_task(&self, r: Request<StopTaskRequest>) -> Answer<StopTaskResponse> {
        let r = r.into_inner();
        let done = self.on(&r.session, Action::StopTask(node::StopTask { task_id: r.task })).await?;
        Ok(Response::new(StopTaskResponse { note: done.note }))
    }
    async fn get(&self, r: Request<GetRequest>) -> Answer<GetResponse> {
        let session = Some(self.side().session(&r.into_inner().session)?);
        Ok(Response::new(GetResponse { session, ..Default::default() }))
    }
    async fn list(&self, r: Request<ListRequest>) -> Answer<ListResponse> {
        let (side, f) = (self.side(), r.into_inner().filter.unwrap_or_default());
        side.judge(&f)?;
        let found = side.sessions().into_iter().filter(|s| side.keeps(&f, s));
        let found = found.map(|s| Found { session: Some(s), ..Default::default() }).collect();
        Ok(Response::new(ListResponse { found, next: String::new() }))
    }
    type EventsStream = Out<Event>;
    async fn events(&self, r: Request<EventsRequest>) -> Answer<Out<Event>> {
        let (side, r) = (self.side(), r.into_inner());
        side.session(&r.session)?;
        Ok(Response::new(self.on_this_side(side.stream(r))))
    }
    async fn wait(&self, r: Request<WaitRequest>) -> Answer<WaitResponse> {
        let (side, mut up) = (self.side(), self.up.clone());
        up.mark_unchanged();
        tokio::select! {
            r = side.awaits(r.into_inner()) => r.map(Response::new),
            _ = up.changed() => Err(fail("another answers here now", Why::Again(Again {}))),
        }
    }
    async fn set_labels(&self, _: Request<SetLabelsRequest>) -> Answer<SetLabelsResponse> {
        self.hub_only("labelling a session")
    }
    async fn delete(&self, _: Request<DeleteRequest>) -> Answer<DeleteResponse> {
        self.hub_only("deleting from its record")
    }
    async fn get_draft(&self, _: Request<GetDraftRequest>) -> Answer<Draft> {
        self.hub_only("a draft")
    }
    async fn set_draft(&self, _: Request<SetDraftRequest>) -> Answer<Draft> {
        self.hub_only("a draft")
    }
    async fn ask(&self, _: Request<AskRequest>) -> Answer<AskResponse> {
        self.hub_only("an app's question")
    }
}

#[tonic::async_trait]
impl requests_server::Requests for Socket {
    async fn list(&self, r: Request<ListRequestsRequest>) -> Answer<ListRequestsResponse> {
        let (side, f) = (self.side(), r.into_inner().filter.unwrap_or_default());
        side.judge(&f)?;
        Ok(Response::new(ListRequestsResponse { requests: side.requests(&f) }))
    }

    async fn resolve(&self, r: Request<ResolveRequest>) -> Answer<ResolveResponse> {
        use resolve_request::{Decision, Which};
        let (side, r) = (self.side(), r.into_inner());
        let picks = |a: Answers| {
            let of = |(q, p): (String, Picks)| (q, ev::AnswerValue { values: p.values });
            ev::Answers { answers: a.answers.into_iter().map(of).collect() }
        };
        let (session, action) = match (r.which, r.decision) {
            (Some(Which::Session(s)), Some(Decision::Answers(a))) => {
                (s, Action::AnswerQuestion(node::AnswerQuestion { answers: Some(picks(a)) }))
            }
            (Some(Which::Request(id)), Some(d)) => {
                let Some(open) = side.machine.pending().into_iter().find(|p| p.id == id) else {
                    let closed = v2::RequestClosed { id, by: "client:phone".into(), ..Default::default() };
                    return Err(fail("it is no longer asked", Why::Closed(closed)));
                };
                let decision = Some(match d {
                    Decision::Allow(_) => Told::Allow(ev::Allow {}),
                    Decision::Deny(d) => Told::Deny(ev::Deny { message: d.message }),
                    Decision::Answers(a) => Told::Answers(picks(a)),
                    Decision::Withdraw(_) => return self.hub_only("an app's question"),
                });
                (open.session_id, Action::Resolve(ev::Resolution { pending_id: id, decision }))
            }
            _ => return Err(Status::invalid_argument("a request and its decision, or a session and its answers")),
        };
        let done = side.act(&session, action).await?;
        Ok(Response::new(ResolveResponse { note: done.note }))
    }
}

#[tonic::async_trait]
impl watch_server::Watch for Socket {
    type WatchStream = Out<Update>;
    async fn watch(&self, r: Request<WatchRequest>) -> Answer<Out<Update>> {
        let (side, f) = (self.side(), r.into_inner().filter.unwrap_or_default());
        side.judge(&f)?;
        Ok(Response::new(self.on_this_side(side.watch(f))))
    }
}

#[tonic::async_trait]
impl nodes_server::Nodes for Socket {
    async fn list(&self, _: Request<ListNodesRequest>) -> Answer<ListNodesResponse> {
        Ok(Response::new(ListNodesResponse { nodes: vec![self.side().this()] }))
    }
    async fn health(&self, _: Request<HealthRequest>) -> Answer<HealthResponse> {
        // `health::sample`, once: the node keeps none.
        let metrics = [("cpu.util".to_string(), 0.5)].into();
        Ok(Response::new(HealthResponse { samples: vec![Sample { time_ms: 1, metrics }] }))
    }
    async fn set(&self, r: Request<SetNodeRequest>) -> Answer<SetNodeResponse> {
        match r.into_inner().change {
            Some(set_node_request::Change::KeepAwake(on)) => {
                self.on("", Action::SetKeepAwake(node::SetKeepAwake { on })).await?;
                Ok(Response::new(SetNodeResponse::default()))
            }
            _ => self.hub_only("a machine's account"),
        }
    }
    async fn shells(&self, _: Request<ShellsRequest>) -> Answer<ShellsResponse> {
        self.hub_only("a shell")
    }
    async fn kill_shell(&self, _: Request<KillShellRequest>) -> Answer<KillShellResponse> {
        self.hub_only("a shell")
    }
    type TerminalStream = Out<TerminalDown>;
    async fn terminal(&self, _: Request<tonic::Streaming<TerminalUp>>) -> Answer<Out<TerminalDown>> {
        self.hub_only("a shell")
    }
    type ExecStream = Out<ExecDown>;
    async fn exec(&self, _: Request<tonic::Streaming<ExecUp>>) -> Answer<Out<ExecDown>> {
        self.hub_only("a shell")
    }
    type ServiceStream = Out<ServiceDown>;
    async fn service(&self, _: Request<tonic::Streaming<ServiceUp>>) -> Answer<Out<ServiceDown>> {
        self.hub_only("a service")
    }
}
