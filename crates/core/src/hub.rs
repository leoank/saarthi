//! The hub over one connection: every call the clients make.

use std::collections::HashMap;
use std::sync::Arc;

use crate::conversation::Conversation;
use crate::models;
use crate::tailnet::{self, TailnetLogin};
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1 as ev;
use saarthi_proto::event::v1::resolution::Decision;
use tokio::sync::watch;

use super::error::{CoreError, error_chain, outcome};
use super::streams::{
    EventListener, NotificationListener, ServiceResponse, Subscription, TerminalHandle, TerminalListener, WatchListener,
};
use super::types::{
    ClaudeTokenInfo, DraftInfo, HeaderInfo, HealthPoint, HistoryItem, MetricValue, NodeInfo, NotebookInfo, OlderPage,
    PendingInfo, Photo, PromptSent, Resumed, SearchHit, SessionAbout, SessionFilter, SessionInfo, ShellInfo, StatsInfo,
    TaskOutput, change, claude_token, draft, history_item, node, notebooks, pending, session, stats_group,
};

#[derive(uniffi::Object)]
pub struct Hub {
    /// The control service with this client's token on every call (phase item 14).
    client: saarthi_client::Client,
    /// The tailnet the last node list came over, by the hub's name for it.
    tailnet: std::sync::Mutex<String>,
    /// This client as a launcher, from the last node list.
    you: std::sync::Mutex<String>,
}

impl Hub {
    /// A hub over a channel made otherwise, as `saarthi`'s commands reach it through their
    /// agent's tailnet identity (ADR-0085); the token is checked at once, as `connect` does.
    pub async fn over(channel: tonic::transport::Channel, token: String) -> Result<Arc<Self>, CoreError> {
        Self::ready(channel, token).await
    }

    async fn open(
        address: String,
        token: String,
        tailnet: Option<Arc<saarthi_tailnet::Tailnet>>,
    ) -> Result<Arc<Self>, CoreError> {
        // Trim whitespace a paste or an on-screen keyboard may add: a trailing
        // newline or stray space in the token otherwise fails to parse as a
        // header value, and in the address breaks the endpoint URL.
        let address = address.trim().to_string();
        // A phone's link dies silently (sleep, a network change, the tailnet relay
        // moving): the client's endpoint pings it, so the streams end with an error the app
        // reconnects on, and a connect attempt gives up in seconds rather than hanging.
        let endpoint =
            saarthi_client::endpoint(&address).map_err(|e| CoreError::Connection { reason: e.to_string() })?;
        let channel = match tailnet {
            None => endpoint.connect().await,
            Some(t) => tailnet::connect(&endpoint, &t).await,
        }
        .map_err(|e| CoreError::Connection { reason: format!("{address}: {}", error_chain(&e)) })?;
        Self::ready(channel, token).await
    }

    /// The hub over `channel`, its token checked.
    async fn ready(channel: tonic::transport::Channel, token: String) -> Result<Arc<Self>, CoreError> {
        let client = saarthi_client::Client::with_channel(channel, &token)
            .map_err(|e| CoreError::Hub { reason: e.to_string() })?;
        let hub =
            Self { client, tailnet: std::sync::Mutex::new(String::new()), you: std::sync::Mutex::new(String::new()) };
        // Fail now on a wrong token rather than at the first screen.
        hub.nodes().await?;
        Ok(Arc::new(hub))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hub {
    /// Connects to the hub's control service, `http://host:port`, with a client token,
    /// over the phone's own network.
    #[uniffi::constructor]
    pub async fn connect(address: String, token: String) -> Result<Arc<Self>, CoreError> {
        Self::open(address, token, None).await
    }

    /// Connects as [`Hub::connect`] does, through the app's own identity on the hub's
    /// tailnet (ADR-0016), started on the first call and kept for the life of the process.
    #[uniffi::constructor]
    pub async fn connect_via_tailnet(
        address: String,
        token: String,
        tailnet: TailnetLogin,
    ) -> Result<Arc<Self>, CoreError> {
        let tailnet = tailnet::identity(tailnet).await?;
        Self::open(address, token, Some(tailnet)).await
    }

    pub async fn nodes(&self) -> Result<Vec<NodeInfo>, CoreError> {
        let r = self.client.clone().list_nodes(ListNodesRequest {}).await?.into_inner();
        *self.tailnet.lock().unwrap() = r.tailnet;
        *self.you.lock().unwrap() = r.you;
        Ok(r.nodes.into_iter().map(node).collect())
    }

    /// This client as a launcher, `client:<name>` as a session's `launched_by` names it, as
    /// of the last node list; empty from a hub older than 0.24.
    pub fn you(&self) -> String {
        self.you.lock().unwrap().clone()
    }

    /// The tailnet this connection reaches the hub over, by the hub's name for it, as of
    /// the last node list; empty for plain TCP or a hub older than 0.22.
    pub fn tailnet(&self) -> String {
        self.tailnet.lock().unwrap().clone()
    }

    /// Live sessions, or every session with `include_ended`.
    pub async fn sessions(&self, include_ended: bool) -> Result<Vec<SessionInfo>, CoreError> {
        let req = ListSessionsRequest {
            node_id: String::new(),
            include_ended,
            labels: Default::default(),
            launched_by: String::new(),
        };
        let r = self.client.clone().list_sessions(req).await?;
        Ok(r.into_inner().sessions.into_iter().map(session).collect())
    }

    pub async fn pending(&self) -> Result<Vec<PendingInfo>, CoreError> {
        let r = self.client.clone().list_pending(ListPendingRequest {}).await?;
        Ok(r.into_inner().pending.into_iter().filter_map(|p| Some(pending(p.node_id, p.request?))).collect())
    }

    /// Health samples of a node since a time.
    pub async fn health(&self, node_id: String, since_ms: i64) -> Result<Vec<HealthPoint>, CoreError> {
        let req = GetHealthRequest { node_id, since_ms };
        let r = self.client.clone().get_health(req).await?;
        Ok(r.into_inner()
            .samples
            .into_iter()
            .map(|s| HealthPoint {
                time_ms: s.time_ms,
                metrics: s.metrics.into_iter().map(|m| MetricValue { name: m.name, value: m.value }).collect(),
            })
            .collect())
    }

    /// Allows a held permission request. Returns the node's note, if any.
    pub async fn allow(&self, node_id: String, pending_id: String) -> Result<String, CoreError> {
        self.resolve(node_id, pending_id, Decision::Allow(ev::Allow {})).await
    }

    /// Denies a held permission request; Claude sees the message.
    pub async fn deny(&self, node_id: String, pending_id: String, message: String) -> Result<String, CoreError> {
        self.resolve(node_id, pending_id, Decision::Deny(ev::Deny { message })).await
    }

    /// Answers a held question: for each question text, the chosen labels or one free-text
    /// answer.
    /// Answers a session's open question, whether the node still holds it or not (phase
    /// PHS-20261214-rk9bm8 item 27): through the hold, else by typing into Claude Code's dialog
    /// for a session under `saarthi run`; refused for another.
    pub async fn answer_question(
        &self,
        node_id: String,
        session_id: String,
        answers: HashMap<String, Vec<String>>,
    ) -> Result<String, CoreError> {
        let answers =
            ev::Answers { answers: answers.into_iter().map(|(q, values)| (q, ev::AnswerValue { values })).collect() };
        let req = AnswerQuestionRequest { node_id, session_id, answers: Some(answers) };
        outcome(self.client.clone().answer_question(req).await?.into_inner())
    }

    pub async fn answer(
        &self,
        node_id: String,
        pending_id: String,
        answers: HashMap<String, Vec<String>>,
    ) -> Result<String, CoreError> {
        let answers =
            ev::Answers { answers: answers.into_iter().map(|(q, values)| (q, ev::AnswerValue { values })).collect() };
        self.resolve(node_id, pending_id, Decision::Answers(answers)).await
    }

    /// Sends a prompt; with `queue`, the node holds it while the session works and it shows
    /// in the session's queue instead (`on_queue`). `photos` are saved on the node and their
    /// paths added to the text (ADR-0071).
    pub async fn prompt(
        &self,
        node_id: String,
        session_id: String,
        text: String,
        queue: bool,
        photos: Vec<Photo>,
    ) -> Result<PromptSent, CoreError> {
        let req = PromptRequest {
            node_id,
            session_id,
            text,
            queue,
            attachments: photos
                .into_iter()
                .map(|p| saarthi_proto::node::v2::Attachment { name: p.name, data: p.data })
                .collect(),
        };
        let r = self.client.clone().prompt(req).await?.into_inner();
        let queued = r.queued;
        Ok(PromptSent { note: outcome(r)?, queued })
    }

    /// What the hub holds of a session (phase PHS-20261117-f22kxe item 19).
    pub async fn session_about(&self, node_id: String, session_id: String) -> Result<SessionAbout, CoreError> {
        let req = SessionAboutRequest { node_id, session_id };
        let r = self.client.clone().session_about(req).await?.into_inner();
        Ok(SessionAbout {
            events: r.events,
            bytes: r.bytes,
            transcript_lines: r.transcript_lines,
            first_ms: r.first_ms,
            last_ms: r.last_ms,
        })
    }

    /// What a background shell of a session has written: its end (phase PHS-20261209-gmam6v
    /// item 17).
    pub async fn task_output(
        &self,
        node_id: String,
        session_id: String,
        task_id: String,
    ) -> Result<TaskOutput, CoreError> {
        let req = TaskOutputRequest { node_id, session_id, task_id };
        let r = self.client.clone().task_output(req).await?.into_inner();
        Ok(TaskOutput { output: r.output, truncated: r.truncated })
    }

    /// Stops a background shell of a session: a spawned session's at once, another's by asking
    /// Claude to in a prompt.
    pub async fn stop_task(&self, node_id: String, session_id: String, task_id: String) -> Result<String, CoreError> {
        let req = StopTaskRequest { node_id, session_id, task_id };
        outcome(self.client.clone().stop_task(req).await?.into_inner())
    }

    /// Switches a session's permission mode (phase PHS-20261209-gmam6v item 18): a spawned
    /// session at once, one under `saarthi run` by Shift+Tab at its terminal (the next prompt
    /// confirms it), refused for others; bypass only for a session started in it.
    pub async fn set_permission_mode(
        &self,
        node_id: String,
        session_id: String,
        mode: String,
    ) -> Result<String, CoreError> {
        let req = SetPermissionModeRequest { node_id, session_id, mode };
        outcome(self.client.clone().set_permission_mode(req).await?.into_inner())
    }

    /// Moves a session to another of the hub's Claude tokens (ADR-0086): a running one from its
    /// next API request, with no restart; an ended one from its next resume. The note says
    /// which.
    pub async fn switch_account(
        &self,
        node_id: String,
        session_id: String,
        claude_token: String,
    ) -> Result<String, CoreError> {
        let req = SwitchAccountRequest { node_id, session_id, claude_token };
        outcome(self.client.clone().switch_account(req).await?.into_inner())
    }

    /// Switches a session's model and effort (phase PHS-20261117-f22kxe item 18); empty
    /// leaves one as it is.
    pub async fn set_model(
        &self,
        node_id: String,
        session_id: String,
        model: String,
        effort: String,
    ) -> Result<String, CoreError> {
        let req = SetModelRequest { node_id, session_id, model, effort };
        outcome(self.client.clone().set_model(req).await?.into_inner())
    }

    /// A session's draft prompt as the hub keeps it; empty ids for the new-session form
    /// (item 7).
    pub async fn get_draft(&self, node_id: String, session_id: String) -> Result<DraftInfo, CoreError> {
        Ok(draft(self.client.clone().get_draft(GetDraftRequest { node_id, session_id }).await?.into_inner()))
    }

    /// Keeps what is typed in a session's box on the hub, for every client; empty forgets it.
    pub async fn set_draft(&self, node_id: String, session_id: String, text: String) -> Result<DraftInfo, CoreError> {
        Ok(draft(self.client.clone().set_draft(SetDraftRequest { node_id, session_id, text }).await?.into_inner()))
    }

    /// Sets and removes labels on a session, any session (ADR-0088); its labels after, as
    /// `key=value` words.
    pub async fn set_labels(
        &self,
        node_id: String,
        session_id: String,
        set: HashMap<String, String>,
        remove: Vec<String>,
    ) -> Result<String, CoreError> {
        let req = SetLabelsRequest { node_id, session_id, set, remove };
        outcome(self.client.clone().set_labels(req).await?.into_inner())
    }

    /// Usage and time since `since_ms` (0: all), grouped by `group_by` (`label:project`,
    /// `node`, `account`, `model`, `directory`, `launcher`), of the sessions with every one of
    /// `labels` (ADR-0088).
    pub async fn stats(
        &self,
        since_ms: i64,
        group_by: String,
        labels: HashMap<String, String>,
    ) -> Result<StatsInfo, CoreError> {
        let req =
            StatsRequest { since_ms, until_ms: 0, group_by, labels, node_id: String::new(), session_id: String::new() };
        let r = self.client.clone().stats(req).await?.into_inner();
        Ok(StatsInfo {
            groups: r.groups.into_iter().map(stats_group).collect(),
            total: stats_group(r.total.unwrap_or_default()),
            group_by: r.group_by,
        })
    }

    /// One session's usage over its whole life, a group per account that served it (phase
    /// PHS-20261214-rk9bm8 item 21): a switch midway shows as two.
    pub async fn session_usage(&self, node_id: String, session_id: String) -> Result<StatsInfo, CoreError> {
        let req = StatsRequest {
            since_ms: 0,
            until_ms: 0,
            group_by: "account".into(),
            labels: HashMap::new(),
            node_id,
            session_id,
        };
        let r = self.client.clone().stats(req).await?.into_inner();
        // A hub from before the session filter answers for every session of the node.
        if r.total.as_ref().is_some_and(|t| t.sessions > 1) {
            return Err(CoreError::Hub { reason: "the hub is too old to count one session".into() });
        }
        Ok(StatsInfo {
            groups: r.groups.into_iter().map(stats_group).collect(),
            total: stats_group(r.total.unwrap_or_default()),
            group_by: r.group_by,
        })
    }

    /// Deletes an ended session from the hub, for good (ADR-0065).
    pub async fn delete_session(&self, node_id: String, session_id: String) -> Result<String, CoreError> {
        let req = DeleteSessionRequest { node_id, session_id };
        outcome(self.client.clone().delete_session(req).await?.into_inner())
    }

    /// Takes a queued prompt off a session's queue: delivered now when `send`, else dropped.
    pub async fn unqueue(
        &self,
        node_id: String,
        session_id: String,
        queued_id: String,
        send: bool,
    ) -> Result<String, CoreError> {
        let req = UnqueueRequest { node_id, session_id, queued_id, send };
        outcome(self.client.clone().unqueue(req).await?.into_inner())
    }

    pub async fn interrupt(
        &self,
        node_id: String,
        session_id: String,
        then_prompt: Option<String>,
    ) -> Result<String, CoreError> {
        let req = InterruptRequest { node_id, session_id, then_prompt };
        outcome(self.client.clone().interrupt(req).await?.into_inner())
    }

    pub async fn kill(&self, node_id: String, session_id: String) -> Result<String, CoreError> {
        let req = KillRequest { node_id, session_id };
        outcome(self.client.clone().kill(req).await?.into_inner())
    }

    /// Starts a headless session on a node and returns its id (ADR-0034). An empty prompt
    /// starts it idle; an empty model is claude's default; `create` makes a missing
    /// directory under the node's spawn root; an empty `permission_mode` is the user's
    /// default, `bypassPermissions` runs every tool without asking; an empty `profile` runs
    /// it as the node's user, otherwise under that launch profile of the node (ADR-0038).
    /// `claude_token` names the Claude token to run under: None for the node's default,
    /// empty for the node's own login (ADR-0039).
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn(
        &self,
        node_id: String,
        cwd: String,
        prompt: String,
        model: String,
        create: bool,
        permission_mode: String,
        profile: String,
        claude_token: Option<String>,
    ) -> Result<String, CoreError> {
        let req = SpawnRequest {
            node_id,
            cwd,
            prompt,
            model,
            create,
            permission_mode,
            profile,
            claude_token,
            labels: Default::default(),
        };
        let r = self.client.clone().spawn(req).await?.into_inner();
        let id = r.session_id.clone();
        outcome(r).map(|_| id)
    }

    /// Continues a finished session headless, in place (ADR-0036); an empty prompt resumes
    /// it idle. `claude_token` as for `spawn`, except that None is the token the session
    /// last ran under.
    pub async fn resume(
        &self,
        node_id: String,
        session_id: String,
        prompt: String,
        model: String,
        claude_token: Option<String>,
    ) -> Result<Resumed, CoreError> {
        let req = ResumeRequest { node_id, session_id, prompt, model, claude_token };
        let r = self.client.clone().resume(req).await?.into_inner();
        let forked = r.session_id.clone();
        Ok(Resumed { note: outcome(r)?, session_id: forked })
    }

    /// Forks a session onto `to_node_id`, the same node or another, in `cwd` there (ADR-0087):
    /// a new session from the hub's copy of its conversation, with its paths moved and its
    /// project memory carried, starting with `prompt` (empty: idle). `claude_token` as for
    /// `resume`. The new session's id, and the note of what was carried.
    #[allow(clippy::too_many_arguments)]
    pub async fn fork(
        &self,
        node_id: String,
        session_id: String,
        to_node_id: String,
        cwd: String,
        create: bool,
        prompt: String,
        model: String,
        claude_token: Option<String>,
    ) -> Result<Resumed, CoreError> {
        let to = ForkRequest { to_node_id, cwd, create, prompt, model, claude_token, ..Default::default() };
        let req = ForkRequest { node_id, session_id, ..to };
        let r = self.client.clone().fork(req).await?.into_inner();
        let id = r.session_id.clone();
        Ok(Resumed { note: outcome(r)?, session_id: id })
    }

    /// Sessions newest first, live and ended, started before `before_ms` (0 for now), at
    /// most `limit`, that `filter` keeps; `node_id` empty for every node.
    pub async fn history(
        &self,
        node_id: String,
        before_ms: i64,
        limit: u32,
        filter: SessionFilter,
    ) -> Result<Vec<HistoryItem>, CoreError> {
        let req = HistoryRequest { node_id, before_ms, limit, launched_by: filter.launched_by, labels: filter.labels };
        let r = self.client.clone().history(req).await?.into_inner();
        Ok(r.sessions.into_iter().map(history_item).collect())
    }

    /// Sessions whose transcript or title match `query`, best first, on one node or (empty)
    /// every node (ADR-0063), that `filter` keeps.
    pub async fn search(
        &self,
        query: String,
        node_id: String,
        filter: SessionFilter,
    ) -> Result<Vec<SearchHit>, CoreError> {
        let req = SearchRequest { query, node_id, limit: 0, launched_by: filter.launched_by, labels: filter.labels };
        let r = self.client.clone().search(req).await?.into_inner();
        Ok(r.hits
            .into_iter()
            .map(|h| SearchHit { session: session(h.session.unwrap_or_default()), snippet: h.snippet, seq: h.seq })
            .collect())
    }

    /// Switches a node's keep-awake hold on or off (ADR-0031).
    pub async fn set_keep_awake(&self, node_id: String, on: bool) -> Result<String, CoreError> {
        let req = SetKeepAwakeRequest { node_id, on };
        outcome(self.client.clone().set_keep_awake(req).await?.into_inner())
    }

    /// The named Claude tokens the hub holds, with their dates and latest usage.
    pub async fn claude_tokens(&self) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let r = self.client.clone().list_claude_tokens(ListClaudeTokensRequest {}).await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// Sets a token's expiry by hand, or with 0 goes back to a year after first seen;
    /// returns the tokens as they are now.
    pub async fn set_claude_token_expiry(
        &self,
        name: String,
        expires_ms: i64,
    ) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let req = SetClaudeTokenExpiryRequest { name, expires_ms };
        let r = self.client.clone().set_claude_token_expiry(req).await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// Sets a token's default model (ADR-0079), empty to clear; returns the tokens as they
    /// are now.
    pub async fn set_claude_token_model(&self, name: String, model: String) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let req = SetClaudeTokenModelRequest { name, model };
        let r = self.client.clone().set_claude_token_model(req).await?;
        Ok(r.into_inner().tokens.into_iter().map(claude_token).collect())
    }

    /// The models a Claude token's account can use (ADR-0093), newest first; an empty name
    /// for the first account this client may see. Build a picker with [`models::model_choices`].
    pub async fn list_models(&self, claude_token: String) -> Result<Vec<models::ModelInfo>, CoreError> {
        let r = self.client.clone().list_models(ListModelsRequest { claude_token }).await?;
        Ok(r.into_inner().models.into_iter().map(Into::into).collect())
    }

    /// Sets the token a node's spawned sessions run under when none is picked; empty for
    /// the node's own login.
    pub async fn set_default_claude_token(&self, node_id: String, name: String) -> Result<(), CoreError> {
        let req = SetDefaultClaudeTokenRequest { node_id, name };
        self.client.clone().set_default_claude_token(req).await?;
        Ok(())
    }

    /// Has the hub post notifications to a UnifiedPush endpoint (ADR-0026).
    pub async fn register_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = RegisterPushRequest { endpoint, unregister: false };
        self.client.clone().register_push(req).await?;
        Ok(())
    }

    pub async fn unregister_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = RegisterPushRequest { endpoint, unregister: true };
        self.client.clone().register_push(req).await?;
        Ok(())
    }

    /// Sends an HTTP request to one of a node's local services through the hub (ADR-0052)
    /// and returns the answer once its head arrives; its body follows through
    /// [`ServiceResponse::read`]. `path` starts with `/` and carries the query. The hub
    /// drops `Host` and the hop-by-hop headers.
    pub async fn service_request(
        &self,
        node_id: String,
        service: String,
        method: String,
        path: String,
        headers: Vec<HeaderInfo>,
        body: Option<Vec<u8>>,
    ) -> Result<Arc<ServiceResponse>, CoreError> {
        let head = saarthi_proto::node::v2::ServiceRequestHead {
            service,
            method,
            path,
            headers: headers
                .into_iter()
                .map(|h| saarthi_proto::node::v2::HttpHeader { name: h.name, value: h.value.into_bytes() })
                .collect(),
            has_body: body.is_some(),
        };
        let mut parts = vec![ServiceRequestPart { node_id, head: Some(head), body: Vec::new() }];
        for piece in body.unwrap_or_default().chunks(SERVICE_PIECE) {
            parts.push(ServiceRequestPart { body: piece.to_vec(), ..Default::default() });
        }
        let mut stream = self.client.clone().service_request(tokio_stream::iter(parts)).await?.into_inner();
        let head = stream
            .message()
            .await?
            .and_then(|m| m.head)
            .ok_or_else(|| CoreError::Hub { reason: "the service's answer came without its head".into() })?;
        let (stop, _) = watch::channel(false);
        Ok(Arc::new(ServiceResponse {
            status: head.status,
            headers: head
                .headers
                .into_iter()
                .map(|h| HeaderInfo { name: h.name, value: String::from_utf8_lossy(&h.value).into_owned() })
                .collect(),
            body: tokio::sync::Mutex::new(Some(stream)),
            stop,
        }))
    }

    /// A shell on a node (ADR-0054), `cols` by `rows`: a new one, or with `shell_id` one its
    /// holder keeps (ADR-0078). Its output goes to the listener until it ends or the stream
    /// drops; the handle takes what is typed.
    #[allow(clippy::too_many_arguments)]
    pub async fn terminal(
        &self,
        node_id: String,
        shell_id: String,
        cols: u32,
        rows: u32,
        width_px: u32,
        height_px: u32,
        listener: Arc<dyn TerminalListener>,
    ) -> Result<Arc<TerminalHandle>, CoreError> {
        let (up, up_rx) = tokio::sync::mpsc::unbounded_channel();
        let size = saarthi_proto::node::v2::TerminalIn { cols, rows, ..Default::default() };
        let _ = up.send(TerminalUp { node_id, r#in: Some(size), shell_id });
        // The hub opens the shell at the first message's cells; the pixels follow as a
        // resize, which the hub passes on as it is.
        if width_px > 0 && height_px > 0 {
            let px = saarthi_proto::node::v2::TerminalIn { cols, rows, width_px, height_px, ..Default::default() };
            let _ = up.send(TerminalUp { node_id: String::new(), r#in: Some(px), shell_id: String::new() });
        }
        let mut stream = self
            .client
            .clone()
            .terminal(tokio_stream::wrappers::UnboundedReceiverStream::new(up_rx))
            .await?
            .into_inner();
        tokio::spawn(async move {
            loop {
                match stream.message().await {
                    Ok(Some(m)) => {
                        if !m.shell_id.is_empty() {
                            listener.on_attached(m.shell_id);
                        }
                        if !m.output.is_empty() {
                            listener.on_output(m.output);
                        }
                        if !m.ended.is_empty() {
                            return listener.on_ended(m.ended);
                        }
                    }
                    Ok(None) => return listener.on_dropped("the terminal's stream closed".into()),
                    Err(s) => return listener.on_dropped(s.message().to_string()),
                }
            }
        });
        Ok(Arc::new(TerminalHandle { up: std::sync::Mutex::new(Some(up)) }))
    }

    /// The shells a node's holder keeps (ADR-0078), oldest first.
    pub async fn shells(&self, node_id: String) -> Result<Vec<ShellInfo>, CoreError> {
        let r = self.client.clone().list_shells(ListShellsRequest { node_id }).await?.into_inner();
        Ok(r.shells
            .into_iter()
            .map(|s| ShellInfo {
                id: s.id,
                started_ms: s.started_ms,
                clients: s.clients,
                cols: s.cols,
                rows: s.rows,
                title: s.title,
            })
            .collect())
    }

    /// Ends a shell a node's holder keeps; every client attached is told.
    pub async fn kill_shell(&self, node_id: String, shell_id: String) -> Result<String, CoreError> {
        let r = self.client.clone().kill_shell(KillShellRequest { node_id, shell_id }).await?.into_inner();
        if !r.ok {
            return Err(CoreError::Refused { reason: r.error });
        }
        Ok(r.note)
    }

    /// The notebooks a node's `yajna` service answers for, from yajna's
    /// `/api/notebooks`; the node starts the service if it is not running.
    pub async fn notebooks(&self, node_id: String) -> Result<Vec<NotebookInfo>, CoreError> {
        let r = self
            .service_request(node_id.clone(), "yajna".into(), "GET".into(), "/api/notebooks".into(), Vec::new(), None)
            .await?;
        let mut body = Vec::new();
        while let Some(piece) = r.read().await? {
            body.extend(piece);
        }
        if r.status != 200 {
            return Err(CoreError::Refused {
                reason: format!("yajna answered {}: {}", r.status, String::from_utf8_lossy(&body).trim()),
            });
        }
        notebooks(&node_id, &body)
    }

    /// Calls the listener with every change to nodes, sessions and pending requests until
    /// the subscription is cancelled. List first, then watch.
    pub async fn watch(&self, listener: Arc<dyn WatchListener>) -> Result<Arc<Subscription>, CoreError> {
        let mut stream = self.client.clone().watch(WatchRequest::default()).await?.into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(u)) => {
                            if let Some(c) = u.body.and_then(change) {
                                listener.on_change(c);
                            }
                        }
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }

    /// Holds the hub's notifications stream (ADR-0075): while held, the hub sends this
    /// client's notifications here instead of to its UnifiedPush endpoints.
    pub async fn notifications(&self, listener: Arc<dyn NotificationListener>) -> Result<Arc<Subscription>, CoreError> {
        let mut stream = self.client.clone().notifications(NotificationsRequest {}).await?.into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(n)) if n.push_json.is_empty() => listener.on_beat(),
                        Ok(Some(n)) => listener.on_notification(n.push_json),
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }
}

impl Hub {
    /// The page of a session's conversation before `before_seq`: the last `lines` lines of its harness's
    /// before it. With an `agent`, of that one's.
    pub async fn older(
        &self,
        node: &str,
        session: &str,
        agent: &str,
        before_seq: u64,
        lines: u32,
    ) -> Result<OlderPage, CoreError> {
        let req = StreamSessionRequest {
            node_id: node.into(),
            session_id: session.into(),
            agent: agent.into(),
            tail: lines,
            before_seq,
            ..Default::default()
        };
        let mut stream = self.client.clone().stream_session(req).await?.into_inner();
        let mut conversation = Conversation::of_agent(agent);
        let (mut items, mut after) = (Vec::new(), None);
        while let Some(e) = stream.message().await? {
            after.get_or_insert(e.seq);
            items.extend(conversation.push(&e).items);
        }
        Ok(OlderPage { items, after: after.unwrap_or(0) })
    }

    /// Calls the listener with a session's events after `after_seq`: what is stored, then what happens,
    /// until the subscription is cancelled. With `after_seq` 0, or when the hub has read the session's
    /// records again since `reading`, they begin with its last `tail` lines (0 for all); [`Hub::older`]
    /// pages in what came before. With an `agent` they are of that one's conversation.
    #[allow(clippy::too_many_arguments)]
    pub async fn stream_session(
        &self,
        node: &str,
        session: &str,
        agent: &str,
        after_seq: u64,
        tail: u32,
        reading: Option<u32>,
        listener: Arc<dyn EventListener>,
    ) -> Result<Arc<Subscription>, CoreError> {
        let (node_id, session_id, agent) = (node.into(), session.into(), agent.into());
        let req = StreamSessionRequest { node_id, session_id, agent, after_seq, tail, before_seq: 0, reading };
        let mut stream = self.client.clone().stream_session(req).await?.into_inner();
        let (stop, mut stopped) = watch::channel(false);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = stopped.changed() => return,
                    msg = stream.message() => match msg {
                        Ok(Some(e)) => listener.on_event(e),
                        Ok(None) => return listener.on_error("the hub closed the stream".into()),
                        Err(s) => return listener.on_error(s.message().to_string()),
                    },
                }
            }
        });
        Ok(Arc::new(Subscription { stop }))
    }

    async fn resolve(&self, node_id: String, pending_id: String, decision: Decision) -> Result<String, CoreError> {
        let req = ResolveRequest { node_id, resolution: Some(ev::Resolution { pending_id, decision: Some(decision) }) };
        outcome(self.client.clone().resolve(req).await?.into_inner())
    }
}

/// The size of the pieces a request body is sent in.
const SERVICE_PIECE: usize = 1 << 20;
