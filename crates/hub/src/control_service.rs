//! The client-facing API: the hub's view across every node, a session's events as they
//! happen, health history, and the commands a person sends from the phone. Clients
//! authenticate with a pre-shared token, as nodes do, from their own token file.

use std::pin::Pin;
use std::time::{Duration, Instant};

use saarthi_proto::control::v1::control_service_server::ControlService;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{Launch, SessionStatus, resolution};
use saarthi_proto::event::v2::{Ended, Event, Reason};
use saarthi_proto::node::v2::{
    self as node, CommandResult, Interrupt, Kill, KillShell, ListShells, Prompt, ReadMemory, Resume, SetKeepAwake,
    SetModel, SetPermissionMode, Spawn, StopTask, SwitchAccount, TaskOutput, Unqueue, command,
};
use tokio::sync::broadcast::error::RecvError;
use tokio_stream::Stream;
use tonic::{Request, Response, Status};

use crate::authz::{Res, account_context, spawn_context};
use crate::live::CARRY_TIMEOUT;
use crate::node_service::Hub;
use serde_json::json;

/// How long a fork waits for the last lines of its session to come from the node.
const LINE_WAIT: Duration = Duration::from_secs(5);

type Stream_<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

impl Hub {
    fn client<T>(&self, request: &Request<T>) -> Result<String, Status> {
        let auth = request.metadata().get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default();
        self.client_tokens.name_for(auth).ok_or_else(|| Status::unauthenticated("unknown client token"))
    }
}

impl Hub {
    /// The session joins the entity set from its record, if it has not yet.
    pub(crate) async fn know_session(&self, node: &str, id: &str) -> Result<(), Status> {
        if !self.authz.knows_session(node, id)
            && let Some(s) = self.db.session(node, id).await.map_err(internal)?
        {
            self.authz.set_session(node, &s).map_err(internal)?;
        }
        Ok(())
    }

    /// Whether `client` may do `action` on a session (ADR-0081); a session the entity set
    /// lacks yet joins it from its record first.
    pub(crate) async fn may_session(
        &self,
        client: &str,
        action: &str,
        node: &str,
        id: &str,
        context: serde_json::Value,
    ) -> Result<(), Status> {
        self.know_session(node, id).await?;
        // The id alone names a session: with another node's beside it, a rule for one would be asked of
        // the other.
        if !self.authz.knows_session(node, id) {
            return Err(Status::not_found("no such session on this node"));
        }
        self.authz.check(client, action, Res::Session { node, id }, context)
    }

    /// Waits up to [`LINE_WAIT`] for a line of a session's transcript to reach the hub;
    /// whether it did.
    async fn holds_line(&self, id: &str, line_id: &str) -> Result<bool, Status> {
        let until = Instant::now() + LINE_WAIT;
        loop {
            if self.db.has_line(id, line_id).await.map_err(internal)? {
                return Ok(true);
            }
            if Instant::now() >= until {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Notes a prompt about to be sent to a session started by hand, which takes it as another session's
    /// message (ADR-0014): when it comes back in its lines it is what the person asked.
    async fn sending(&self, node: &str, id: &str, text: &str, photos: bool) -> Result<Option<i64>, Status> {
        match self.db.session(node, id).await.map_err(internal)? {
            Some(s) if s.launch() == Launch::Bare && !text.trim().is_empty() => {
                self.db.note_sent(id, text, photos, crate::node_service::now_ms()).await.map(Some).map_err(internal)
            }
            _ => Ok(None),
        }
    }

    /// Forgets the note of a prompt that did not go.
    async fn sent(&self, note: Option<i64>, result: &Result<CommandResult, Status>) -> Result<(), Status> {
        match note {
            Some(note) if !result.as_ref().is_ok_and(|r| r.ok) => self.db.forget_sent(note).await.map_err(internal),
            _ => Ok(()),
        }
    }

    /// The policies in force, the bootstrap set and the stored ones (phase item 8).
    async fn policy_list(&self) -> Result<Response<ListPoliciesResponse>, Status> {
        let (bootstrap, bootstrap_source) = self.authz.bootstrap();
        let stored = self
            .db
            .policies()
            .await
            .map_err(internal)?
            .into_iter()
            .map(|(id, text, updated_ms, updated_by)| Policy { id, text, updated_ms, updated_by })
            .collect();
        Ok(Response::new(ListPoliciesResponse { bootstrap, bootstrap_source, stored }))
    }

    /// Puts `stored` in force, then records the change in the database; a change that does
    /// not fit the schema is refused, and one the database does not take is undone.
    async fn change_policies(
        &self,
        stored: Vec<(String, String)>,
        write: impl std::future::Future<Output = anyhow::Result<()>>,
    ) -> Result<(), Status> {
        let before: Vec<(String, String)> =
            self.db.policies().await.map_err(internal)?.into_iter().map(|(id, text, ..)| (id, text)).collect();
        self.authz.set_stored(stored).map_err(|e| Status::invalid_argument(format!("{e:#}")))?;
        if let Err(e) = write.await {
            let _ = self.authz.set_stored(before);
            return Err(internal(e));
        }
        Ok(())
    }

    /// The stored policies with `id` set to `text` (added or replaced), or without it; checked
    /// as a whole against the schema, in force at once.
    pub(crate) fn stored_with(&self, id: &str, text: Option<&str>) -> Vec<(String, String)> {
        let mut stored: Vec<(String, String)> = self.authz.stored().into_iter().filter(|(i, _)| i != id).collect();
        if let Some(text) = text {
            stored.push((id.to_string(), text.to_string()));
        }
        stored.sort();
        stored
    }

    /// Stores a policy under `id`, replacing one there, once the set it makes fits the schema;
    /// `by` is who set it (ADR-0081, phase item 8; the admin page's, item 21).
    pub(crate) async fn store_policy(&self, id: &str, text: &str, by: &str) -> Result<(), Status> {
        if !(1..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(Status::invalid_argument("a policy id is 1 to 64 letters, digits, - or _"));
        }
        let stored = self.stored_with(id, Some(text));
        self.change_policies(stored, self.db.set_policy(id, text, crate::node_service::now_ms(), by)).await?;
        tracing::info!(%by, policy = %id, "policy set");
        Ok(())
    }

    /// Removes a stored policy.
    pub(crate) async fn remove_policy(&self, id: &str, by: &str) -> Result<(), Status> {
        if !self.authz.stored().iter().any(|(i, _)| i == id) {
            return Err(Status::not_found(format!("no stored policy {id}")));
        }
        let stored = self.stored_with(id, None);
        let db = self.db.clone();
        let owned = id.to_string();
        self.change_policies(stored, async move { db.delete_policy(&owned).await.map(|_| ()) }).await?;
        tracing::info!(%by, policy = %id, "policy removed");
        Ok(())
    }

    /// Whether a list shows `client` the session `s`.
    fn sees(&self, client: &str, s: &saarthi_proto::event::v1::Session) -> bool {
        if !self.authz.knows_session(&s.node_id, &s.id) {
            let _ = self.authz.set_session(&s.node_id, s);
        }
        self.authz.allows(client, "ViewSession", Res::Session { node: &s.node_id, id: &s.id }, json!({}))
    }

    /// A node as clients see it: its record, and what its live link registered.
    pub(crate) async fn node_view(&self, row: crate::db::NodeRow) -> Node {
        let crate::db::NodeRow { id, name, version, last_seen_ms, default_claude_token, tailnet, tailnet_peer, app } =
            row;
        let spawning = self.live.spawning(&id).await;
        let connected = spawning.is_some();
        let (spawn_roots, profiles) = spawning.unwrap_or_default();
        let services = self.live.services(&id).await.unwrap_or_default();
        let terminal = self.live.terminal(&id).await;
        Node {
            id,
            name,
            version,
            connected,
            last_seen_ms,
            spawn_roots,
            profiles,
            default_claude_token,
            tailnet,
            tailnet_peer,
            services,
            terminal,
            app,
        }
    }

    /// The token to name to a node for a spawn or resume under `name`, without its value
    /// (ADR-0051); None for the node's own login (the empty name). `why` says where the
    /// name came from, for the error.
    fn claude_token(&self, name: &str, why: &str) -> Result<Option<node::ClaudeToken>, Status> {
        if name.is_empty() {
            return Ok(None);
        }
        match self.claude_tokens.get(name) {
            Some(_) => Ok(Some(node::ClaudeToken { name: name.to_string(), token: String::new() })),
            None => Err(Status::failed_precondition(format!("the hub holds no Claude token named {name} ({why})"))),
        }
    }

    /// The model a spawn or resume runs on: the one picked, else the default of the token it
    /// runs under (ADR-0079), else none, for Claude Code's own default.
    async fn model(&self, picked: String, token: &str) -> Result<String, Status> {
        if !picked.is_empty() || token.is_empty() {
            return Ok(picked);
        }
        self.db.claude_token_model(token).await.map_err(internal)
    }

    /// The Claude tokens `client` may see, by name with their dates and usage.
    async fn token_list(&self, client: &str) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let names: Vec<String> = self
            .claude_tokens
            .names()
            .into_iter()
            .filter(|n| self.authz.allows(client, "ViewAccount", Res::Account(n), json!({})))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let tokens = self.db.claude_tokens(&names).await.map_err(internal)?;
        Ok(Response::new(ListClaudeTokensResponse { tokens }))
    }
}

/// A model as `--model` takes it, the node's check (`/model`): an alias or an id, empty for
/// none.
fn valid_model(m: &str) -> bool {
    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-_.[]".contains(c))
}

fn internal(e: anyhow::Error) -> Status {
    tracing::warn!(error = %format!("{e:#}"), "control request failed");
    Status::internal("the hub could not read its record")
}

impl Hub {
    /// The person a client is a device of, else the client itself.
    fn person(&self, client: &str) -> String {
        self.client_tokens.person_of(client).unwrap_or_else(|| client.to_string())
    }

    /// Keeps a draft and tells every watcher (item 7).
    async fn write_draft(&self, client: &str, node_id: &str, session_id: &str, text: &str) -> Result<Draft, Status> {
        let key = crate::drafts::key(node_id, session_id, &self.person(client));
        let now = crate::node_service::now_ms();
        self.db.set_draft(&key, text, client, now).await.map_err(internal)?;
        let draft = Draft {
            node_id: node_id.into(),
            session_id: session_id.into(),
            text: text.into(),
            updated_ms: now,
            by: client.into(),
        };
        self.live.publish(Update { body: Some(update::Body::Draft(draft.clone())) });
        Ok(draft)
    }
}

/// A draft names a session by both its ids, or the new-session form by neither; one id
/// alone would skip the session's check (pre-review T8).
fn draft_ids(node_id: &str, session_id: &str) -> Result<(), Status> {
    if node_id.is_empty() != session_id.is_empty() {
        return Err(Status::invalid_argument(
            "a draft names a session by its node and id, or the new-session form by neither",
        ));
    }
    Ok(())
}

/// The home of the machine a session ran on, from where its transcript was (`<home>/.claude/
/// projects/…`); empty when its config directory is elsewhere, and its home not rewritten.
fn home_of(transcript_path: &str) -> String {
    transcript_path.find("/.claude/projects/").map(|i| transcript_path[..i].to_string()).unwrap_or_default()
}

/// The name of the directory a session's transcript is in (`…/projects/<name>/<id>.jsonl`).
fn project_of(transcript_path: &str) -> String {
    let dir = std::path::Path::new(transcript_path).parent().and_then(|d| d.file_name());
    dir.map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

fn response(r: CommandResult) -> Response<CommandResponse> {
    Response::new(CommandResponse {
        ok: r.ok,
        error: r.error,
        note: r.note,
        session_id: String::new(),
        queued: r.queued,
    })
}

#[tonic::async_trait]
impl ControlService for Hub {
    async fn list_nodes(&self, request: Request<ListNodesRequest>) -> Result<Response<ListNodesResponse>, Status> {
        let client = self.client(&request)?;
        let tailnet = request
            .extensions()
            .get::<saarthi_tailnet::Remote>()
            .map(|r| r.tailnet_name().to_string())
            .unwrap_or_default();
        let mut nodes = Vec::new();
        for row in self.db.nodes().await.map_err(internal)? {
            if self.authz.allows(&client, "ViewNode", Res::Node(&row.id), json!({})) {
                nodes.push(self.node_view(row).await);
            }
        }
        Ok(Response::new(ListNodesResponse { nodes, tailnet, you: format!("client:{client}") }))
    }

    async fn list_sessions(
        &self,
        request: Request<ListSessionsRequest>,
    ) -> Result<Response<ListSessionsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let filter = filter(r.launched_by, r.labels)?;
        let mut sessions = self.db.sessions(&r.node_id, r.include_ended, &filter).await.map_err(internal)?;
        sessions.retain(|s| self.sees(&client, s));
        Ok(Response::new(ListSessionsResponse { sessions }))
    }

    async fn list_pending(
        &self,
        request: Request<ListPendingRequest>,
    ) -> Result<Response<ListPendingResponse>, Status> {
        let client = self.client(&request)?;
        let mut pending = Vec::new();
        for (node_id, request) in self.db.open_pendings().await.map_err(internal)? {
            // A request is seen by those who may see its session; one left out is no refusal.
            if self.know_session(&node_id, &request.session_id).await.is_ok()
                && self.authz.allows(
                    &client,
                    "ViewSession",
                    Res::Session { node: &node_id, id: &request.session_id },
                    json!({}),
                )
            {
                pending.push(PendingOnNode { node_id, request: Some(request) });
            }
        }
        Ok(Response::new(ListPendingResponse { pending }))
    }

    type WatchStream = Stream_<Update>;

    async fn watch(&self, request: Request<WatchRequest>) -> Result<Response<Self::WatchStream>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let filter = filter(r.launched_by, r.labels)?;
        let mut updates = self.live.subscribe();
        let authz = self.authz.clone();
        let tokens = self.client_tokens.clone();
        let person_of = move |client: &str| tokens.person_of(client).unwrap_or_else(|| client.to_string());
        let stream = async_stream(move |tx| async move {
            // Only what the client may see (ADR-0081): a node it may view, a session or a
            // request on a session it may view.
            let sees = |node: &str, session: &str| {
                authz.allows(&client, "ViewSession", Res::Session { node, id: session }, json!({}))
            };
            loop {
                match updates.recv().await {
                    // Sessions the filter leaves out are not sent; nodes and requests are.
                    Ok(Update { body: Some(update::Body::Session(s)) })
                        if !filter.matches(&s) || !sees(&s.node_id, &s.id) => {}
                    Ok(Update { body: Some(update::Body::Node(n)) })
                        if !authz.allows(&client, "ViewNode", Res::Node(&n.id), json!({})) => {}
                    Ok(Update { body: Some(update::Body::Pending(p)) })
                        if !sees(&p.node_id, p.request.as_ref().map(|r| r.session_id.as_str()).unwrap_or_default()) => {
                    }
                    // A session's draft to those who see it; a new-session form's to its person's clients.
                    Ok(Update { body: Some(update::Body::Draft(d)) })
                        if (d.node_id.is_empty()
                            && d.session_id.is_empty()
                            && person_of(&d.by) != person_of(&client))
                            || (!d.session_id.is_empty() && !sees(&d.node_id, &d.session_id)) => {}
                    Ok(u) => {
                        if tx.send(Ok(u)).await.is_err() {
                            return;
                        }
                    }
                    // A client too slow for the stream lists again and resubscribes.
                    Err(RecvError::Lagged(n)) => {
                        tracing::info!(%client, missed = n, "watcher lagged");
                        let _ = tx.send(Err(Status::data_loss("missed updates; list again"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
        Ok(Response::new(stream))
    }

    type NotificationsStream = Stream_<Notification>;

    async fn notifications(
        &self,
        request: Request<NotificationsRequest>,
    ) -> Result<Response<Self::NotificationsStream>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "Notifications", Res::Hub, json!({}))?;
        let mut held = self.notifier.hold(&client);
        let notifier = self.notifier.clone();
        tracing::info!(%client, "holds the notifications stream");
        let stream = async_stream(move |tx| async move {
            let mut beat = tokio::time::interval(NOTIFICATION_BEAT);
            loop {
                let next = tokio::select! {
                    m = held.messages.recv() => match m {
                        // Only what the policies let this client hear of (phase item 10).
                        Ok(m) => match serde_json::from_str(&m) {
                            Ok(push) if !notifier.hears(Some(&client), &push) => continue,
                            _ => m.to_string(),
                        },
                        // Missed some: carry on with the next; what was missed shows in the app.
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => return,
                    },
                    _ = beat.tick() => String::new(),
                    // Gone: let go at once, so the next message goes to its endpoints.
                    _ = tx.closed() => {
                        tracing::info!(%client, "let go of the notifications stream");
                        return;
                    }
                };
                if tx.send(Ok(Notification { push_json: next })).await.is_err() {
                    tracing::info!(%client, "let go of the notifications stream");
                    return;
                }
            }
        });
        Ok(Response::new(stream))
    }

    type StreamSessionStream = Stream_<saarthi_proto::event::v1::Event>;

    async fn stream_session(
        &self,
        request: Request<StreamSessionRequest>,
    ) -> Result<Response<Self::StreamSessionStream>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "StreamSession", &r.node_id, &r.session_id, json!({})).await?;
        // Subscribe before reading the record, so nothing stored in between is missed; the
        // live part skips what the stored part already sent.
        let mut live = self.live.subscribe_events();
        let db = self.db.clone();
        let stream = async_stream(move |tx| async move {
            let id = r.session_id.as_str();
            // A page: from its first line, after the reports it needs; a page asked for by
            // its end stops there.
            let paged = r.after_seq == 0 && (r.tail > 0 || r.before_seq > 0);
            let end = if r.before_seq > 0 { r.before_seq } else { u64::MAX };
            let begin = async {
                let start = if paged { db.page_start(id, r.before_seq, r.tail).await? } else { 0 };
                let last = r.after_seq.max(start.saturating_sub(1));
                let shown = crate::v1::Shown::after(db.messages_before(id, last + 1).await?);
                let state = if start > 0 && end == u64::MAX { db.session_state(id).await? } else { Default::default() };
                let seeds = if start > 0 { shown.seeds(id, last, &state) } else { Vec::new() };
                anyhow::Ok((last, shown, seeds))
            };
            let (mut last, mut shown, seeds) = match begin.await {
                Ok(begun) => begun,
                Err(e) => {
                    let _ = tx.send(Err(internal(e))).await;
                    return;
                }
            };
            for e in seeds {
                if tx.send(Ok(e)).await.is_err() {
                    return;
                }
            }
            loop {
                let stored = match db.session_events(id, last, 500).await {
                    Ok(stored) => stored,
                    Err(e) => {
                        let _ = tx.send(Err(internal(e))).await;
                        return;
                    }
                };
                let done = stored.len() < 500;
                for (e, record) in stored {
                    if e.seq >= end {
                        return;
                    }
                    last = e.seq;
                    for e in shown.show(&e, record.as_ref()) {
                        if tx.send(Ok(e)).await.is_err() {
                            return;
                        }
                    }
                }
                if done {
                    break;
                }
            }
            if end != u64::MAX {
                return;
            }
            loop {
                match live.recv().await {
                    Ok(s) => {
                        if s.event.session == id && s.event.seq > last {
                            last = s.event.seq;
                            for e in shown.show(&s.event, s.record.as_ref()) {
                                if tx.send(Ok(e)).await.is_err() {
                                    return;
                                }
                            }
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        let _ = tx.send(Err(Status::data_loss("fell behind; stream again from the last seq"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
        Ok(Response::new(stream))
    }

    async fn await_turn(&self, request: Request<AwaitTurnRequest>) -> Result<Response<AwaitTurnResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "AwaitTurn", &r.node_id, &r.session_id, json!({})).await?;
        let timeout = std::time::Duration::from_secs(match r.timeout_s {
            0 => 300,
            n => n.min(3600).into(),
        });
        // Subscribe before reading the record, so an end stored in between is not missed.
        let (mut events, mut updates) = (self.live.subscribe_events(), self.live.subscribe());
        let (db, id) = (&self.db, r.session_id.as_str());
        let after = match r.after_seq {
            0 => db.latest_turn(id).await.map_err(internal)?,
            n => n,
        };
        let answer = |e: &Event, end: &Ended| {
            let how = match end.reason() {
                Reason::Done | Reason::Unspecified => "stopped",
                Reason::Interrupted => "interrupted",
                Reason::Error => "error",
                Reason::Killed => "killed",
                Reason::Ended => "ended",
            };
            Response::new(AwaitTurnResponse {
                done: true,
                end: how.into(),
                reply: end.reply.clone(),
                error: end.error.clone(),
                seq: e.seq,
                time_ms: e.time_ms,
            })
        };
        let ended = |time_ms: i64| {
            let end = "ended".into();
            Response::new(AwaitTurnResponse { done: true, end, seq: after, time_ms, ..Default::default() })
        };
        if let Some((e, end)) = db.turn_end_after(id, after).await.map_err(internal)? {
            return Ok(answer(&e, &end));
        }
        // A session's end comes ahead of its last lines, and of the end of the turn it was in.
        let session = db.session(&r.node_id, id).await.map_err(internal)?;
        let mut over = session.and_then(|s| s.ended_ms);
        if over.is_some() && !db.in_a_turn(id, after).await.map_err(internal)? {
            return Ok(ended(over.unwrap_or_default()));
        }
        let deadline = tokio::time::sleep(timeout);
        let last_words = tokio::time::sleep(LINE_WAIT);
        tokio::pin!(deadline, last_words);
        loop {
            tokio::select! {
                e = events.recv() => match e {
                    Ok(s) => {
                        // An end said again is not another turn's.
                        if s.event.session == id && s.event.seq > after && s.turn_began_ms.is_some()
                            && let Some(end) = s.ended()
                        {
                            return Ok(answer(&s.event, end));
                        }
                    }
                    // Behind: the record has whatever was missed.
                    Err(RecvError::Lagged(_)) => {
                        if let Some((e, end)) = db.turn_end_after(id, after).await.map_err(internal)? {
                            return Ok(answer(&e, &end));
                        }
                    }
                    Err(RecvError::Closed) => return Err(Status::unavailable("the hub is stopping")),
                },
                u = updates.recv(), if over.is_none() => {
                    // A session that ends without its SessionEnd hook, as a process that dies.
                    if let Ok(Update { body: Some(update::Body::Session(s)) }) = u
                        && s.id == id
                        && let Some(ended_ms) = s.ended_ms
                    {
                        if !db.in_a_turn(id, after).await.map_err(internal)? {
                            return Ok(ended(ended_ms));
                        }
                        over = Some(ended_ms);
                        last_words.as_mut().reset(tokio::time::Instant::now() + LINE_WAIT);
                    }
                }
                _ = &mut last_words, if over.is_some() => return Ok(ended(over.unwrap_or_default())),
                _ = &mut deadline => return Ok(Response::new(AwaitTurnResponse { seq: after, ..Default::default() })),
            }
        }
    }

    async fn get_health(&self, request: Request<GetHealthRequest>) -> Result<Response<GetHealthResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "GetHealth", Res::Node(&r.node_id), json!({}))?;
        let samples = self.db.health_since(&r.node_id, r.since_ms).await.map_err(internal)?;
        Ok(Response::new(GetHealthResponse { samples }))
    }

    async fn resolve(&self, request: Request<ResolveRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let resolution = r.resolution.ok_or_else(|| Status::invalid_argument("no resolution"))?;
        let Some(pending) = self.db.open_pending(&r.node_id, &resolution.pending_id).await.map_err(internal)? else {
            return Err(Status::not_found("no such open request"));
        };
        self.may_session(&client, "Resolve", &r.node_id, &pending.session_id, json!({})).await?;
        let decision = match &resolution.decision {
            Some(resolution::Decision::Allow(_)) => "allow",
            Some(resolution::Decision::Deny(_)) => "deny",
            Some(resolution::Decision::Answers(_)) => "answers",
            None => "none",
        };
        let result =
            self.live.command(&r.node_id, &pending.session_id, command::Action::Resolve(resolution.clone())).await?;
        if result.ok {
            self.db.record_resolution(&resolution.pending_id, &client, decision).await.map_err(internal)?;
        }
        Ok(response(result))
    }

    async fn prompt(&self, request: Request<PromptRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "Prompt", &r.node_id, &r.session_id, json!({})).await?;
        let note = self.sending(&r.node_id, &r.session_id, &r.text, !r.attachments.is_empty()).await?;
        let action = command::Action::Prompt(Prompt { text: r.text, queue: r.queue, attachments: r.attachments });
        let result = self.live.command(&r.node_id, &r.session_id, action).await;
        self.sent(note, &result).await?;
        let result = result?;
        // Sent: the box is empty everywhere (item 7).
        if result.ok {
            self.write_draft(&client, &r.node_id, &r.session_id, "").await?;
        }
        Ok(response(result))
    }

    /// A session's open question answered (item 27): the node answers through its hold on
    /// the question's hook, or types into the dialog of a session under `saarthi run`. Allowed
    /// as resolving the session's requests is.
    async fn answer_question(
        &self,
        request: Request<AnswerQuestionRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "Resolve", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::AnswerQuestion(saarthi_proto::node::v2::AnswerQuestion { answers: r.answers });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn interrupt(&self, request: Request<InterruptRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "Interrupt", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::Interrupt(Interrupt { then_prompt: r.then_prompt });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn delete_session(
        &self,
        request: Request<DeleteSessionRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "DeleteSession", &r.node_id, &r.session_id, json!({})).await?;
        let refused = |error: &str| CommandResponse { ok: false, error: error.into(), ..Default::default() };
        let done =
            self.db.delete_session(&r.node_id, &r.session_id, crate::node_service::now_ms()).await.map_err(internal)?;
        Ok(Response::new(match done {
            crate::keep::Deleted::Done => {
                tracing::info!(node = %r.node_id, session = %r.session_id, "session deleted");
                CommandResponse { ok: true, ..Default::default() }
            }
            crate::keep::Deleted::Live => refused("the session is still running: end it first"),
            crate::keep::Deleted::Missing => refused("the hub has no such session"),
        }))
    }

    async fn session_about(
        &self,
        request: Request<SessionAboutRequest>,
    ) -> Result<Response<SessionAboutResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "SessionAbout", &r.node_id, &r.session_id, json!({})).await?;
        let (events, bytes, transcript_lines, first_ms, last_ms) =
            self.db.session_about(&r.session_id).await.map_err(internal)?;
        Ok(Response::new(SessionAboutResponse { events, bytes, transcript_lines, first_ms, last_ms }))
    }

    async fn set_model(&self, request: Request<SetModelRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "SetModel", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::SetModel(SetModel { model: r.model, effort: r.effort });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn set_permission_mode(
        &self,
        request: Request<SetPermissionModeRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "SetPermissionMode", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::SetPermissionMode(SetPermissionMode { mode: r.mode });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn switch_account(
        &self,
        request: Request<SwitchAccountRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        if r.claude_token.is_empty() {
            return Err(Status::invalid_argument("name one of the hub's Claude tokens to move the session to"));
        }
        let Some(session) = self.db.session(&r.node_id, &r.session_id).await.map_err(internal)? else {
            return Err(Status::not_found("no such session on this node"));
        };
        self.may_session(&client, "SwitchAccount", &r.node_id, &r.session_id, account_context(&r.claude_token)).await?;
        self.claude_token(&r.claude_token, "picked")?;
        if session.claude_token == r.claude_token {
            return Ok(Response::new(CommandResponse {
                ok: true,
                note: format!("already under {}", r.claude_token),
                ..Default::default()
            }));
        }
        // An ended session runs under it from its next resume, which takes the last token.
        if session.ended_ms.is_some() {
            self.db.set_session_claude_token(&r.node_id, &r.session_id, &r.claude_token).await.map_err(internal)?;
            return Ok(Response::new(CommandResponse {
                ok: true,
                note: format!("it resumes under {}", r.claude_token),
                ..Default::default()
            }));
        }
        // A running one from its next API request ([[EXP-20261214-rkr4j5]]); the node refuses
        // one under the machine's own login.
        let action = command::Action::SwitchAccount(SwitchAccount { claude_token: r.claude_token.clone() });
        let result = self.live.command(&r.node_id, &r.session_id, action).await?;
        if result.ok {
            self.db.set_session_claude_token(&r.node_id, &r.session_id, &r.claude_token).await.map_err(internal)?;
        }
        Ok(response(result))
    }

    async fn task_output(&self, request: Request<TaskOutputRequest>) -> Result<Response<TaskOutputResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "TaskOutput", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::TaskOutput(TaskOutput { task_id: r.task_id });
        let result = self.live.command(&r.node_id, &r.session_id, action).await?;
        if !result.ok {
            return Err(Status::failed_precondition(result.error));
        }
        Ok(Response::new(TaskOutputResponse { output: result.output, truncated: result.truncated }))
    }

    async fn stop_task(&self, request: Request<StopTaskRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "StopTask", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::StopTask(StopTask { task_id: r.task_id });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn unqueue(&self, request: Request<UnqueueRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "Unqueue", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::Unqueue(Unqueue { queued_id: r.queued_id, send: r.send });
        Ok(response(self.live.command(&r.node_id, &r.session_id, action).await?))
    }

    async fn kill(&self, request: Request<KillRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.may_session(&client, "Kill", &r.node_id, &r.session_id, json!({})).await?;
        let action = command::Action::Kill(Kill {});
        let result = self.live.command(&r.node_id, &r.session_id, action).await?;
        // The node has nothing of it running: it ends here, so it can be resumed.
        if result.gone
            && let Some(mut session) = self.db.session(&r.node_id, &r.session_id).await.map_err(internal)?
            && session.ended_ms.is_none()
        {
            session.ended_ms = Some(crate::node_service::now_ms());
            self.db.store_session(&r.node_id, &session).await.map_err(internal)?;
            let now = crate::node_service::now_ms();
            for s in self.db.end_turns(&r.node_id, &r.session_id, now).await.map_err(internal)? {
                self.live.publish_event(std::sync::Arc::new(s));
            }
            session.node_id = r.node_id.clone();
            self.live.publish(Update { body: Some(update::Body::Session(session)) });
        }
        Ok(response(result))
    }

    async fn list_shells(&self, request: Request<ListShellsRequest>) -> Result<Response<ListShellsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "ListShells", Res::Node(&r.node_id), json!({}))?;
        let result = self.live.command(&r.node_id, "", command::Action::ListShells(ListShells {})).await?;
        if !result.ok {
            return Err(Status::failed_precondition(result.error));
        }
        Ok(Response::new(ListShellsResponse { shells: result.shells }))
    }

    async fn kill_shell(&self, request: Request<KillShellRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.set_shell(&r.node_id, &r.shell_id).map_err(internal)?;
        self.authz.check(&client, "KillShell", Res::Shell { node: &r.node_id, id: &r.shell_id }, json!({}))?;
        let action = command::Action::KillShell(KillShell { shell_id: r.shell_id });
        Ok(response(self.live.command(&r.node_id, "", action).await?))
    }

    async fn spawn(&self, request: Request<SpawnRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        check_labels(&r.labels)?;
        // A token picked, else the node's default (ADR-0039).
        let (name, why) = match r.claude_token {
            Some(name) => (name, "picked"),
            None => {
                let default = self.db.default_claude_token(&r.node_id).await.map_err(internal)?;
                (default.unwrap_or_default(), "the node's default; pick another or change it")
            }
        };
        let claude_token = self.claude_token(&name, why)?;
        let model = self.model(r.model, &name).await?;
        self.authz.check(
            &client,
            "Spawn",
            Res::Node(&r.node_id),
            spawn_context(&r.node_id, &r.profile, &name, &model),
        )?;
        // The hub names the session, so the client can open it as soon as this returns.
        let session_id = crate::db::new_session_id();
        self.db
            .record_launch(&r.node_id, &session_id, &format!("client:{client}"), &r.labels)
            .await
            .map_err(internal)?;
        let action = command::Action::Spawn(Spawn {
            cwd: r.cwd,
            prompt: r.prompt,
            model,
            create: r.create,
            permission_mode: r.permission_mode,
            profile: r.profile,
            claude_token,
            harness: String::new(),
        });
        let result = self.live.command(&r.node_id, &session_id, action).await?;
        let mut response = response(result);
        if response.get_ref().ok {
            self.db.set_session_claude_token(&r.node_id, &session_id, &name).await.map_err(internal)?;
            response.get_mut().session_id = session_id;
        }
        Ok(response)
    }

    async fn fork(&self, request: Request<ForkRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let Some(source) = self.db.session(&r.node_id, &r.session_id).await.map_err(internal)? else {
            return Err(Status::not_found("no such session on this node"));
        };
        let (name, why) = match r.claude_token {
            Some(name) => (name, "picked"),
            None => (source.claude_token.clone(), "the session's last; pick another"),
        };
        // Carrying the session on, as a resume would (reading is not enough: the fork takes
        // its project's memory along), and starting one on the target as a spawn there would.
        self.may_session(&client, "Resume", &r.node_id, &r.session_id, account_context(&name)).await?;
        let claude_token = self.claude_token(&name, why)?;
        let model = self.model(r.model, &name).await?;
        self.authz.check(
            &client,
            "Spawn",
            Res::Node(&r.to_node_id),
            spawn_context(&r.to_node_id, "", &name, &model),
        )?;
        let mut notes = Vec::new();
        if source.status() == SessionStatus::Busy && source.ended_ms.is_none() {
            // Claude itself marks a call without a result as interrupted ([[EXP-20261224-g67txn]]).
            notes.push("the session was working, so the fork ends inside its turn, with any tool call still running marked as interrupted".to_string());
        }
        // The project's memory and the session's last line, from its own node if it is there
        // to ask.
        let asked = self
            .live
            .command(
                &r.node_id,
                &r.session_id,
                command::Action::ReadMemory(ReadMemory {
                    cwd: source.cwd.clone(),
                    harness_session: source.harness_session.clone(),
                }),
            )
            .await;
        let memory = match asked {
            Ok(m) if m.ok => {
                // A turn's end is reported before its last lines arrive (ADR-0096).
                if m.last_line_id.is_empty() {
                    notes.push(
                        "its node did not say which line of the conversation is the last, so the newest may be missing"
                            .into(),
                    );
                } else if !self.holds_line(&r.session_id, &m.last_line_id).await? {
                    notes.push("the newest lines of the conversation had not reached the hub and are missing".into());
                }
                m.memory
            }
            asked => {
                let why = asked.map_or_else(|e| e.message().to_string(), |m| m.error);
                notes.push(format!(
                    "its memory stayed behind, and the newest lines of the conversation may be missing: {why}"
                ));
                Vec::new()
            }
        };
        let session_id = crate::db::new_session_id();
        // A fork carries on the session's work, under its labels; the forker launched it.
        self.db
            .record_launch(&r.to_node_id, &session_id, &format!("client:{client}"), &source.labels)
            .await
            .map_err(internal)?;
        self.live.grant_fork(&r.to_node_id, &r.node_id, &r.session_id, crate::node_service::now_ms());
        let action = command::Action::Fork(node::Fork {
            from_session_id: r.session_id.clone(),
            from_harness_session: source.harness_session.clone(),
            harness: source.harness.clone(),
            from_node_id: r.node_id.clone(),
            from_cwd: source.cwd.clone(),
            from_home: home_of(&source.transcript_path),
            cwd: r.cwd,
            create: r.create,
            prompt: r.prompt,
            model,
            claude_token,
            memory,
            from_project: project_of(&source.transcript_path),
        });
        let result = self.live.command_within(&r.to_node_id, &session_id, action, CARRY_TIMEOUT).await?;
        let mut response = response(result);
        if response.get_ref().ok {
            self.db.set_session_claude_token(&r.to_node_id, &session_id, &name).await.map_err(internal)?;
            let r = response.get_mut();
            r.session_id = session_id;
            notes.insert(0, std::mem::take(&mut r.note));
            r.note = notes.into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join("; ");
        }
        Ok(response)
    }

    async fn set_labels(&self, request: Request<SetLabelsRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        check_labels(&r.set)?;
        self.may_session(&client, "SetLabels", &r.node_id, &r.session_id, json!({})).await?;
        let labels = match self.db.set_labels(&r.node_id, &r.session_id, &r.set, &r.remove).await {
            Ok(Some(labels)) => labels,
            Ok(None) => return Err(Status::not_found("no such session on this node")),
            Err(e) if e.downcast_ref::<crate::labels::TooMany>().is_some() => {
                return Err(Status::invalid_argument(e.to_string()));
            }
            Err(e) => return Err(internal(e)),
        };
        // Everyone watching sees them at once.
        if let Some(mut session) = self.db.session(&r.node_id, &r.session_id).await.map_err(internal)? {
            session.node_id = r.node_id.clone();
            let _ = self.authz.set_session(&r.node_id, &session);
            self.live.publish(Update { body: Some(update::Body::Session(session)) });
        }
        let shown: std::collections::BTreeMap<_, _> = labels.iter().collect();
        let note = shown.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
        Ok(Response::new(CommandResponse { ok: true, note, ..Default::default() }))
    }

    async fn get_draft(&self, request: Request<GetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        draft_ids(&r.node_id, &r.session_id)?;
        if !r.session_id.is_empty() {
            self.may_session(&client, "ViewSession", &r.node_id, &r.session_id, json!({})).await?;
        }
        let key = crate::drafts::key(&r.node_id, &r.session_id, &self.person(&client));
        Ok(Response::new(self.db.draft(&key, &r.node_id, &r.session_id).await.map_err(internal)?))
    }

    async fn set_draft(&self, request: Request<SetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        if r.text.len() > crate::drafts::MAX_BYTES {
            return Err(Status::invalid_argument("a draft holds at most 256 KB"));
        }
        draft_ids(&r.node_id, &r.session_id)?;
        if !r.session_id.is_empty() {
            self.may_session(&client, "Prompt", &r.node_id, &r.session_id, json!({})).await?;
        }
        Ok(Response::new(self.write_draft(&client, &r.node_id, &r.session_id, &r.text).await?))
    }

    async fn list_label_rules(
        &self,
        request: Request<ListLabelRulesRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ViewLabelRules", Res::Hub, json!({}))?;
        let rules = self.db.label_rules().await.map_err(internal)?;
        Ok(Response::new(ListLabelRulesResponse { rules, applied: 0 }))
    }

    async fn set_label_rule(
        &self,
        request: Request<SetLabelRuleRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "ManageLabelRules", Res::Hub, json!({}))?;
        check_labels(&r.labels)?;
        if r.labels.is_empty() || r.id.is_empty() || !r.cwd_prefix.starts_with('/') {
            return Err(Status::invalid_argument("a rule needs an id, an absolute directory and at least one label"));
        }
        let rule = LabelRule {
            id: r.id,
            cwd_prefix: r.cwd_prefix,
            labels: r.labels,
            set_by: client.clone(),
            set_ms: crate::node_service::now_ms(),
        };
        let applied = self.db.set_label_rule(&rule).await.map_err(internal)?;
        let rules = self.db.label_rules().await.map_err(internal)?;
        Ok(Response::new(ListLabelRulesResponse { rules, applied }))
    }

    async fn delete_label_rule(
        &self,
        request: Request<DeleteLabelRuleRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "ManageLabelRules", Res::Hub, json!({}))?;
        if !self.db.delete_label_rule(&r.id).await.map_err(internal)? {
            return Err(Status::not_found(format!("no label rule {}", r.id)));
        }
        let rules = self.db.label_rules().await.map_err(internal)?;
        Ok(Response::new(ListLabelRulesResponse { rules, applied: 0 }))
    }

    async fn stats(&self, request: Request<StatsRequest>) -> Result<Response<StatsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        check_labels(&r.labels)?;
        let Some(by) = crate::stats::GroupBy::parse(&r.group_by) else {
            return Err(Status::invalid_argument("group by label:<key>, node, account, model, directory or launcher"));
        };
        let scope = crate::stats::Scope {
            since_ms: r.since_ms,
            until_ms: if r.until_ms > 0 { r.until_ms } else { i64::MAX },
            node_id: r.node_id,
            labels: r.labels,
            session_id: r.session_id,
        };
        if !scope.session_id.is_empty() && scope.node_id.is_empty() {
            return Err(Status::invalid_argument("a session is named with its node"));
        }
        let mut rows = self.db.stats_rows(&scope).await.map_err(internal)?;
        // Only what the caller may see.
        rows.sessions.retain(|s| self.sees(&client, s));
        Ok(Response::new(crate::stats::compute(&rows, &by)))
    }

    async fn resume(&self, request: Request<ResumeRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        // The node may have restarted since the session ran, so the hub says where it ran.
        let Some(session) = self.db.session(&r.node_id, &r.session_id).await.map_err(internal)? else {
            return Err(Status::not_found("no such session on this node"));
        };
        if session.ended_ms.is_none() {
            return Err(Status::failed_precondition("the session is still running"));
        }
        // A token picked, else the one the session last ran under (ADR-0039).
        let (name, why) = match r.claude_token {
            Some(name) => (name, "picked"),
            None => (session.claude_token, "the session's last; pick another"),
        };
        self.may_session(&client, "Resume", &r.node_id, &r.session_id, account_context(&name)).await?;
        let claude_token = self.claude_token(&name, why)?;
        let model = self.model(r.model, &name).await?;
        // A fork carries on the session's work, under its labels.
        let labels = session.labels;
        let last_line_id = self.db.last_line_id(&r.session_id).await.map_err(internal)?;
        let action = command::Action::Resume(Resume {
            cwd: session.cwd,
            prompt: r.prompt,
            model,
            claude_token,
            profile: session.profile,
            last_line_id,
            harness_session: session.harness_session,
            harness: session.harness,
        });
        let result = self.live.command_within(&r.node_id, &r.session_id, action, CARRY_TIMEOUT).await?;
        let forked = result.session_id.clone();
        // A resume keeps its session's launcher; a fork is a new session, the resumer's.
        if result.ok && !forked.is_empty() {
            self.db.record_launch(&r.node_id, &forked, &format!("client:{client}"), &labels).await.map_err(internal)?;
        }
        if result.ok {
            self.db.set_session_claude_token(&r.node_id, &r.session_id, &name).await.map_err(internal)?;
        }
        let mut response = response(result);
        // A resume that forked (ADR-0066) names the new session.
        response.get_mut().session_id = forked;
        Ok(response)
    }

    async fn search(&self, request: Request<SearchRequest>) -> Result<Response<SearchResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let limit = if r.limit > 0 { r.limit.min(100) } else { 30 } as usize;
        let hits = self
            .db
            .search(&r.query, &r.node_id, limit, crate::node_service::now_ms(), &filter(r.launched_by, r.labels)?)
            .await
            .map_err(internal)?;
        Ok(Response::new(SearchResponse {
            hits: hits
                .into_iter()
                .filter(|h| self.sees(&client, &h.session))
                .map(|h| SearchHit { session: Some(h.session), snippet: h.snippet, seq: h.seq })
                .collect(),
        }))
    }

    async fn history(&self, request: Request<HistoryRequest>) -> Result<Response<HistoryResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let before = if r.before_ms > 0 { r.before_ms } else { i64::MAX };
        let limit = if r.limit > 0 { r.limit.min(200) } else { 50 };
        let db = &self.db;
        let mut sessions = Vec::new();
        let filter = filter(r.launched_by, r.labels)?;
        let found = db.history(&r.node_id, before, limit.into(), &filter).await.map_err(internal)?;
        for (session, first_prompt, usage_json) in found {
            if !self.sees(&client, &session) {
                continue;
            }
            let opening = crate::v1::opening(&session.id, &first_prompt);
            sessions.push(SessionHistory { session: Some(session), opening, usage_json });
        }
        Ok(Response::new(HistoryResponse { sessions }))
    }

    async fn set_keep_awake(&self, request: Request<SetKeepAwakeRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "SetKeepAwake", Res::Node(&r.node_id), json!({}))?;
        let action = command::Action::SetKeepAwake(SetKeepAwake { on: r.on });
        Ok(response(self.live.command(&r.node_id, "", action).await?))
    }

    async fn list_claude_tokens(
        &self,
        request: Request<ListClaudeTokensRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        self.token_list(&client).await
    }

    async fn set_claude_token_expiry(
        &self,
        request: Request<SetClaudeTokenExpiryRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "SetClaudeTokenExpiry", Res::Account(&r.name), json!({}))?;
        if self.claude_tokens.get(&r.name).is_none() {
            return Err(Status::not_found(format!("the hub holds no Claude token named {}", r.name)));
        }
        let expires = (r.expires_ms > 0).then_some(r.expires_ms);
        self.db.set_claude_token_expiry(&r.name, expires).await.map_err(internal)?;
        tracing::info!(%client, token = %r.name, expires_ms = r.expires_ms, "Claude token expiry set");
        self.token_list(&client).await
    }

    async fn set_claude_token_model(
        &self,
        request: Request<SetClaudeTokenModelRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "SetClaudeTokenModel", Res::Account(&r.name), json!({}))?;
        if !valid_model(&r.model) {
            return Err(Status::invalid_argument(format!("not a model Claude Code takes: {:?}", r.model)));
        }
        if self.claude_tokens.get(&r.name).is_none()
            || !self.db.set_claude_token_model(&r.name, &r.model).await.map_err(internal)?
        {
            return Err(Status::not_found(format!("the hub holds no Claude token named {}", r.name)));
        }
        tracing::info!(%client, token = %r.name, model = %r.model, "Claude token default model set");
        self.token_list(&client).await
    }

    async fn list_models(&self, request: Request<ListModelsRequest>) -> Result<Response<ListModelsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let name = if r.claude_token.is_empty() {
            self.claude_tokens
                .names()
                .into_iter()
                .find(|n| self.authz.allows(&client, "ViewAccount", Res::Account(n), json!({})))
                .ok_or_else(|| Status::not_found("the hub holds no Claude token this client may see"))?
        } else {
            self.authz.check(&client, "ViewAccount", Res::Account(&r.claude_token), json!({}))?;
            r.claude_token
        };
        let token = self
            .claude_tokens
            .get(&name)
            .ok_or_else(|| Status::not_found(format!("the hub holds no Claude token named {name}")))?;
        let models = self.claude_api.models(&name, &token).await.map_err(|e| {
            tracing::warn!(token = %name, error = %format!("{e:#}"), "could not list an account's models");
            Status::unavailable(format!("the Models API could not be asked: {e:#}"))
        })?;
        Ok(Response::new(ListModelsResponse { claude_token: name, models }))
    }

    async fn set_default_claude_token(
        &self,
        request: Request<SetDefaultClaudeTokenRequest>,
    ) -> Result<Response<SetDefaultClaudeTokenResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.authz.check(&client, "SetDefaultClaudeToken", Res::Node(&r.node_id), account_context(&r.name))?;
        if !r.name.is_empty() && self.claude_tokens.get(&r.name).is_none() {
            return Err(Status::not_found(format!("the hub holds no Claude token named {}", r.name)));
        }
        if !self.db.set_default_claude_token(&r.node_id, &r.name).await.map_err(internal)? {
            return Err(Status::not_found("no such node"));
        }
        tracing::info!(%client, node = %r.node_id, token = %r.name, "default Claude token set");
        if let Some(row) = self.db.node(&r.node_id).await.map_err(internal)? {
            let node = self.node_view(row).await;
            self.live.publish(Update { body: Some(update::Body::Node(node)) });
        }
        Ok(Response::new(SetDefaultClaudeTokenResponse {}))
    }

    async fn register_push(
        &self,
        request: Request<RegisterPushRequest>,
    ) -> Result<Response<RegisterPushResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "RegisterPush", Res::Hub, json!({}))?;
        let r = request.into_inner();
        let url =
            reqwest::Url::parse(&r.endpoint).map_err(|_| Status::invalid_argument("the endpoint is not a URL"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Status::invalid_argument("the endpoint must be http or https"));
        }
        if r.unregister {
            self.db.remove_push_endpoint(&r.endpoint).await.map_err(internal)?;
        } else {
            self.db.add_push_endpoint(&client, &r.endpoint, crate::node_service::now_ms()).await.map_err(internal)?;
        }
        tracing::info!(%client, unregister = r.unregister, "push endpoint");
        Ok(Response::new(RegisterPushResponse {}))
    }

    type TerminalStream = crate::terminal::ToClientStream;

    async fn terminal(
        &self,
        request: Request<tonic::Streaming<TerminalUp>>,
    ) -> Result<Response<Self::TerminalStream>, Status> {
        let client = self.client(&request)?;
        crate::terminal::open(self, &client, request.into_inner()).await.map(Response::new)
    }

    type ExecStream = crate::exec::ToClientStream;

    async fn exec(&self, request: Request<tonic::Streaming<ExecUp>>) -> Result<Response<Self::ExecStream>, Status> {
        let client = self.client(&request)?;
        crate::exec::open(self, &client, request.into_inner()).await.map(Response::new)
    }

    type ServiceRequestStream = crate::services::ToClientStream;

    async fn service_request(
        &self,
        request: Request<tonic::Streaming<ServiceRequestPart>>,
    ) -> Result<Response<Self::ServiceRequestStream>, Status> {
        let client = self.client(&request)?;
        crate::services::request(self, &client, request.into_inner()).await.map(Response::new)
    }

    async fn list_refusals(
        &self,
        request: Request<ListRefusalsRequest>,
    ) -> Result<Response<ListRefusalsResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ViewAudit", Res::Hub, json!({}))?;
        let r = request.into_inner();
        let limit = match r.limit {
            0 => 100,
            n => n.min(1000),
        };
        let refusals = self.db.refusals(r.before_id, limit.into()).await.map_err(internal)?;
        let refusals = refusals
            .into_iter()
            .map(|(id, r)| Refusal {
                id,
                time_ms: r.time_ms,
                principal: r.principal,
                action: r.action,
                resource: r.resource,
                reason: r.reason,
            })
            .collect();
        Ok(Response::new(ListRefusalsResponse { refusals }))
    }

    async fn enrol_admin(&self, request: Request<EnrolAdminRequest>) -> Result<Response<EnrolAdminResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePeople", Res::Hub, json!({}))?;
        let Some(origin) = &self.admin_origin else {
            return Err(Status::failed_precondition(
                "this hub serves no admin page: start it with --admin-listen and --admin-origin",
            ));
        };
        let person = request.into_inner().person;
        if !self.authz.is_person(&person) {
            return Err(Status::not_found(format!(
                "no person {person:?}: the hub knows only {:?} until people are onboarded",
                crate::authz::OWNER
            )));
        }
        let by = format!("Saarthi::Client::\"{client}\"");
        let (link, expires_ms) = crate::admin::enrol(&self.db, origin, &person, &by).await.map_err(internal)?;
        tracing::info!(%client, %person, "admin enrolment link made");
        Ok(Response::new(EnrolAdminResponse { link, expires_ms }))
    }

    async fn list_policies(
        &self,
        request: Request<ListPoliciesRequest>,
    ) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        self.policy_list().await
    }

    async fn set_policy(&self, request: Request<SetPolicyRequest>) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        let r = request.into_inner();
        self.store_policy(&r.id, &r.text, &client).await?;
        self.policy_list().await
    }

    async fn delete_policy(
        &self,
        request: Request<DeletePolicyRequest>,
    ) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        let r = request.into_inner();
        self.remove_policy(&r.id, &client).await?;
        self.policy_list().await
    }
}

/// A response stream fed by a task, which ends when the client goes away.
/// How often an empty notification goes out on a held stream, so a dead link is noticed
/// and a quiet one stays open through NATs and the phone's radio.
const NOTIFICATION_BEAT: std::time::Duration = std::time::Duration::from_secs(45);

fn async_stream<T, F, Fut>(f: F) -> Stream_<T>
where
    T: Send + 'static,
    F: FnOnce(tokio::sync::mpsc::Sender<Result<T, Status>>) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(f(tx));
    Box::pin(tokio_stream::wrappers::ReceiverStream::new(rx))
}

/// Labels as `SpawnRequest` allows them: at most 16, each key 1 to 64 letters, digits or
/// `_.-/`, each value at most 256 characters and no control characters.
fn check_labels(labels: &std::collections::HashMap<String, String>) -> Result<(), Status> {
    if labels.len() > 16 {
        return Err(Status::invalid_argument("at most 16 labels"));
    }
    for (k, v) in labels {
        let key_ok = (1..=64).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || "_.-/".contains(c));
        if !key_ok {
            return Err(Status::invalid_argument(format!("label key {k:?}: 1 to 64 letters, digits or _.-/")));
        }
        if v.chars().count() > 256 || v.chars().any(char::is_control) {
            return Err(Status::invalid_argument(format!(
                "label {k}: at most 256 characters, none of them control characters"
            )));
        }
    }
    Ok(())
}

/// The sessions a list, history, search or watch keeps, from its request's fields; labels
/// are checked as a spawn's are, since their keys go into a JSON path.
fn filter(launched_by: String, labels: std::collections::HashMap<String, String>) -> Result<crate::db::Filter, Status> {
    check_labels(&labels)?;
    Ok(crate::db::Filter { launched_by, labels })
}
