//! The node answering for its own sessions, for as many calls as the run needs; the rest say that they need the hub.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_node::refusal::Refusal;
use saarthi_node::spawner::Given;
use saarthi_proto::control::v2::{self as c, *, failure::Why};
use saarthi_proto::event::v1::{self as ev, resolution::Decision};
use saarthi_proto::event::v2::{Before, Event, Fact, Role, Tool, Turn, fact::Body};
use saarthi_proto::failure::fail;
use tokio::time::Instant;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status};

use crate::node::Node;

type Answer<T> = Result<Response<T>, Status>;
type Out<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

#[derive(Clone)]
pub struct Local {
    pub node: Arc<Node>,
    pub started: Arc<Mutex<HashMap<String, Started>>>,
}

fn away<T>(what: &str) -> Answer<T> {
    Err(fail(format!("the hub is away, and {what} needs it"), Why::Away(Away { hub: true, node: String::new() })))
}

fn said(r: Refusal) -> Status {
    match r.why {
        Some(why) => fail(r.message, why),
        None => Status::new(r.code, r.message),
    }
}

fn ended(e: &Event) -> Option<Turn> {
    e.facts.iter().find_map(|f| match &f.body {
        Some(Body::Turn(t)) if t.ended.is_some() => Some(t.clone()),
        _ => None,
    })
}

impl Local {
    fn session(&self, s: ev::Session, waits: bool) -> Session {
        let state = match (s.ended_ms, s.status()) {
            (Some(_), _) => State::Ended,
            _ if waits => State::Waiting,
            (_, ev::SessionStatus::Busy) => State::Busy,
            _ => State::Idle,
        };
        Session {
            id: self.node.outbox.ids().id(&s.harness_session),
            harness: s.harness,
            harness_session: s.harness_session,
            cwd: s.cwd,
            origin: s.launch,
            state: state.into(),
            started_ms: s.started_ms,
            title: s.title,
            mode: s.permission_mode,
            account: "local".into(),
            can: vec![Act::Read.into(), Act::Send.into()],
            ..Default::default()
        }
    }

    async fn sessions(&self) -> Vec<Session> {
        let held = self.node.pending.snapshot().await;
        let mut out = Vec::new();
        for s in self.node.sessions.snapshot().await {
            let waits = held.iter().any(|p| p.session_id == s.harness_session);
            out.push(self.session(s, waits));
        }
        out
    }

    fn own(&self, id: &str) -> Result<String, Status> {
        self.node.outbox.ids().own(id).ok_or_else(|| Status::not_found("no such session on this machine"))
    }

    /// Where a client is: the last record and, after a `+`, the last turn that was over. A turn's end is of no record of
    /// its own and comes after its last one, so by the record alone a prompt's `Wait` meets the end of the turn before.
    fn cursor(events: &[Event]) -> Option<Cursor> {
        let record = events.iter().rev().find(|e| !e.from_record.is_empty()).map(|e| e.from_record.as_str());
        let turn = events.iter().rev().find_map(ended).map(|t| t.id).unwrap_or_default();
        Some(Cursor { record: format!("{}+{turn}", record.unwrap_or_default()), ..Default::default() })
    }

    async fn requests(&self) -> Vec<OpenRequest> {
        let ids = self.node.outbox.ids();
        let held = self.node.pending.snapshot().await;
        held.into_iter()
            .map(|p| OpenRequest {
                id: p.id,
                session: ids.id(&p.session_id),
                kind: p.kind,
                tool: Some(Tool { name: p.tool_name, ..Default::default() }),
                input_json: p.tool_input_json,
                created_ms: p.created_ms,
                can_resolve: true,
                ..Default::default()
            })
            .collect()
    }
}

#[tonic::async_trait]
impl hub_server::Hub for Local {
    async fn hello(&self, _: Request<HelloRequest>) -> Answer<HelloResponse> {
        let version = env!("CARGO_PKG_VERSION").into();
        Ok(Response::new(HelloResponse { version, revision: c::REVISION, oldest: 1, hub_away: true, you: None }))
    }
}

#[tonic::async_trait]
impl requests_server::Requests for Local {
    async fn list(&self, _: Request<ListRequestsRequest>) -> Answer<ListRequestsResponse> {
        Ok(Response::new(ListRequestsResponse { requests: self.requests().await }))
    }

    async fn resolve(&self, r: Request<ResolveRequest>) -> Answer<ResolveResponse> {
        let r = r.into_inner();
        let Some(resolve_request::Which::Request(id)) = r.which else {
            return Err(Status::unimplemented("not in the spike"));
        };
        let decision = match r.decision {
            Some(resolve_request::Decision::Allow(_)) => Decision::Allow(Default::default()),
            Some(resolve_request::Decision::Deny(d)) => Decision::Deny(ev::Deny { message: d.message }),
            _ => return Err(Status::unimplemented("not in the spike")),
        };
        let resolution = ev::Resolution { pending_id: id, decision: Some(decision) };
        self.node.pending.resolve(&resolution).await.map_err(said)?;
        Ok(Response::new(ResolveResponse::default()))
    }
}

#[tonic::async_trait]
impl sessions_server::Sessions for Local {
    async fn start(&self, r: Request<StartRequest>) -> Answer<Started> {
        let r = r.into_inner();
        if !matches!(r.account.as_str(), "" | "local") {
            return away("one of its accounts");
        }
        if let Some(s) = self.started.lock().unwrap().get(&r.request_id).filter(|_| !r.request_id.is_empty()) {
            return Ok(Response::new(s.clone()));
        }
        let (own, id) = (uuid::Uuid::new_v4().to_string(), format!("s_{}", &uuid::Uuid::new_v4().simple().to_string()[..24]));
        self.node.outbox.ids().bind(&own, &id);
        let given = Given::new(&r.bounds, &r.extras);
        let went = self.node.spawner.spawn(&r.harness, &own, &r.cwd, &r.prompt, &r.model, r.create, &r.mode, "", None, &given);
        went.await.map_err(said)?;
        let started = Started { session: id, cursor: Some(Cursor::default()), ..Default::default() };
        self.started.lock().unwrap().insert(r.request_id, started.clone());
        Ok(Response::new(started))
    }

    async fn send(&self, r: Request<SendRequest>) -> Answer<SendResponse> {
        let r = r.into_inner();
        let (own, cursor) = (self.own(&r.session)?, Self::cursor(&self.node.events(&r.session)));
        let session = self.node.controls.of(&own, Instant::now() + Duration::from_secs(9)).await;
        let note = session.prompt(&r.text).await.map_err(said)?;
        Ok(Response::new(SendResponse { note, cursor, ..Default::default() }))
    }

    async fn list(&self, _: Request<ListRequest>) -> Answer<ListResponse> {
        let found = self.sessions().await.into_iter().map(|s| Found { session: Some(s), ..Default::default() }).collect();
        Ok(Response::new(ListResponse { found, next: String::new() }))
    }

    async fn wait(&self, r: Request<WaitRequest>) -> Answer<WaitResponse> {
        let r = r.into_inner();
        let mut told = self.node.said.subscribe();
        let over = tokio::time::sleep(Duration::from_secs(if r.timeout_s == 0 { 300 } else { r.timeout_s.into() }));
        tokio::pin!(over);
        loop {
            let events = self.node.events(&r.session);
            let asked = |e: &Event| {
                e.facts.iter().any(|f| matches!(&f.body, Some(Body::Item(i)) if i.role() == Role::User && i.parent.is_empty()))
            };
            let (record, over_before) = r.after.as_ref().and_then(|a| a.record.split_once('+')).unwrap_or_default();
            let after = match Some(record).filter(|a| !a.is_empty()) {
                Some(a) => events.iter().rposition(|e| e.from_record == a).map_or(0, |i| i + 1),
                None => events.iter().rposition(asked).unwrap_or(0),
            };
            if let Some((i, turn)) = events.iter().enumerate().skip(after).find_map(|(i, e)| Some((i, ended(e).filter(|t| t.id != over_before)?))) {
                let cursor = Self::cursor(&events[..=i]);
                return Ok(Response::new(WaitResponse { what: Some(wait_response::What::Turn(turn)), cursor, ..Default::default() }));
            }
            if r.or_request
                && let Some(p) = self.requests().await.into_iter().find(|p| p.session == r.session)
            {
                let what = Some(wait_response::What::Request(p));
                return Ok(Response::new(WaitResponse { what, cursor: Self::cursor(&events), ..Default::default() }));
            }
            tokio::select! {
                _ = told.recv() => {}
                _ = &mut over => return Ok(Response::new(WaitResponse::default())),
            }
        }
    }

    type EventsStream = Out<Event>;
    async fn events(&self, r: Request<EventsRequest>) -> Answer<Out<Event>> {
        let r = r.into_inner();
        self.own(&r.session)?;
        let (node, mut told) = (self.node.clone(), self.node.said.subscribe());
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        tokio::spawn(async move {
            let events = node.events(&r.session);
            let record = r.after.map(|a| a.record).unwrap_or_default();
            let found = events.iter().rposition(|e| !record.is_empty() && e.from_record == record);
            let mut at = found.map_or(0, |i| i + 1);
            let before = Event {
                session: r.session.clone(),
                from_record: found.map(|_| record).unwrap_or_default(),
                facts: vec![Fact { body: Some(Body::Before(Before::default())) }],
                ..Default::default()
            };
            if tx.send(Ok(before)).await.is_err() {
                return;
            }
            loop {
                let events = node.events(&r.session);
                for e in &events[at..] {
                    if tx.send(Ok(e.clone())).await.is_err() {
                        return;
                    }
                }
                at = events.len();
                if !r.follow {
                    return;
                }
                let _ = told.recv().await;
            }
        });
        Ok(Response::new(Box::pin(tokio_stream::wrappers::ReceiverStream::new(rx).map(|e| e))))
    }

    // What section 5.7 gives the node beside these is not built here, and the hub's alone are refused by it.
    async fn resume(&self, _: Request<ResumeRequest>) -> Answer<Started> { Err(Status::unimplemented("not in the spike")) }
    async fn unqueue(&self, _: Request<UnqueueRequest>) -> Answer<UnqueueResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn interrupt(&self, _: Request<InterruptRequest>) -> Answer<InterruptResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn kill(&self, _: Request<KillRequest>) -> Answer<KillResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn set_model(&self, _: Request<SetModelRequest>) -> Answer<SetModelResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn set_mode(&self, _: Request<SetModeRequest>) -> Answer<SetModeResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn set_account(&self, _: Request<SetAccountRequest>) -> Answer<SetAccountResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn task_output(&self, _: Request<TaskOutputRequest>) -> Answer<TaskOutputResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn stop_task(&self, _: Request<StopTaskRequest>) -> Answer<StopTaskResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn get(&self, _: Request<GetRequest>) -> Answer<GetResponse> { Err(Status::unimplemented("not in the spike")) }
    async fn set_labels(&self, _: Request<SetLabelsRequest>) -> Answer<SetLabelsResponse> { away("a label") }
    async fn delete(&self, _: Request<DeleteRequest>) -> Answer<DeleteResponse> { away("deleting from the record") }
    async fn get_draft(&self, _: Request<GetDraftRequest>) -> Answer<Draft> { away("a draft") }
    async fn set_draft(&self, _: Request<SetDraftRequest>) -> Answer<Draft> { away("a draft") }
    async fn ask(&self, _: Request<AskRequest>) -> Answer<AskResponse> { away("a question to people") }
}
