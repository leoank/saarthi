//! The hub over one connection: every call the clients make, in `saarthi.control.v2` (ADR-0103).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use saarthi_client::v2::{self, set_node_request, terminal_up};
use saarthi_client::{Calls, Failure, On};
use saarthi_proto::event::v2::Event;
use tokio::sync::watch;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tonic::{Response, Status};

use crate::folders::{FolderInfo, Trusted};
use crate::quotas::{self, QuotaInfo, RefusedTurn};
use crate::sharing::WeekInfo;
use crate::tailnet::{self, TailnetLogin};
use crate::{commands, models};

use super::error::{CoreError, error_chain};
use super::streams::{NotificationListener, ServiceResponse, Subscription, TerminalHandle, TerminalListener};
use super::types::{
    BackgroundTask, ClaudeTokenInfo, DraftInfo, HeaderInfo, HealthPoint, HistoryItem, HistoryPage, LabelValue,
    MetricValue, NodeInfo, NotebookInfo, PendingInfo, Photo, PromptSent, Resumed, SearchHit, SendWhen, SessionAbout,
    SessionCounts, SessionFilter, SessionInfo, ShellInfo, StatsInfo, TaskOutput, account, draft, grouping,
    history_item, named, node, notebooks, pending, session, stats, task,
};
use super::types::{ForkWith, StartWith};

/// How long a hub that was reached may take to say who it is.
const HELLO_IN: Duration = Duration::from_secs(12);

#[derive(uniffi::Object)]
pub struct Hub {
    hub: saarthi_client::Hub,
    /// Who this client is to the hub, as it said when they met.
    you: v2::You,
}

/// A connection to the hub at an address, over this machine's own network, or through an identity on the hub's tailnet.
pub(crate) async fn channel_to(
    address: &str,
    tailnet: Option<TailnetLogin>,
) -> Result<tonic::transport::Channel, CoreError> {
    // Trim whitespace a paste or an on-screen keyboard may add: it breaks the endpoint's URL.
    let address = address.trim().to_string();
    // A phone's link dies silently (sleep, a network change, the tailnet relay
    // moving): the client's endpoint pings it, so the streams end with an error they are opened
    // again after, and a connect attempt gives up in seconds rather than hanging.
    let endpoint = saarthi_client::endpoint(&address).map_err(|e| CoreError::Connection { reason: e.to_string() })?;
    match tailnet {
        None => endpoint.connect().await,
        Some(login) => tailnet::connect(&endpoint, &tailnet::identity(login).await?).await,
    }
    .map_err(|e| CoreError::Connection { reason: format!("{address}: {}", error_chain(&e)) })
}

impl Hub {
    /// A hub over a channel made otherwise, as `saarthi`'s commands reach it through their
    /// agent's tailnet identity (ADR-0085); the token is checked at once, as `connect` does.
    pub async fn over(
        channel: tonic::transport::Channel,
        token: impl Into<saarthi_client::Token>,
    ) -> Result<Arc<Self>, CoreError> {
        let hub = saarthi_client::Hub::over(channel, token);
        // Fail now on a wrong token, or a hub that is too old, rather than at the first screen.
        let hello = hub.clone().patience(HELLO_IN).hello().await.map_err(CoreError::at_first)?;
        Ok(Arc::new(Self { hub, you: hello.you.unwrap_or_default() }))
    }

    async fn open(address: String, token: String, tailnet: Option<TailnetLogin>) -> Result<Arc<Self>, CoreError> {
        let channel = channel_to(&address, tailnet).await?;
        Self::over(channel, token).await
    }

    /// What a client has beside these calls.
    pub fn client(&self) -> &saarthi_client::Hub {
        &self.hub
    }

    /// A call that may be made twice.
    async fn ask<R: Clone, T, F>(&self, request: R, call: impl Fn(Calls, R) -> F) -> Result<T, CoreError>
    where
        F: Future<Output = Result<Response<T>, Status>>,
    {
        Ok(self.hub.ask(request, call).await?)
    }

    /// The quotas, and of the accounts that have any whose their week was.
    pub(crate) async fn quotas_and_weeks(&self) -> Result<(Vec<QuotaInfo>, Vec<WeekInfo>), CoreError> {
        match self.hub.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await {
            Ok(got) => {
                let of_the_week = |w: &v2::UsedBy| w.period() == v2::quota::Period::SevenDays;
                let weeks = got.windows.into_iter().filter(of_the_week).map(Into::into).collect();
                Ok((got.quotas.into_iter().map(|q| quotas::info(q, &self.you.person)).collect(), weeks))
            }
            Err(Failure::Outdated { .. }) => Ok(Default::default()),
            Err(e) => Err(e.into()),
        }
    }

    async fn list(&self, filter: v2::Filter, page: String, limit: u32) -> Result<v2::ListResponse, CoreError> {
        let req = v2::ListRequest { filter: Some(filter), page, limit };
        self.ask(req, |c, r| async move { c.sessions().list(r).await }).await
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
        Self::open(address, token, Some(tailnet)).await
    }

    /// This client as a launcher, `client:<name>` as a session's `launched_by` names it.
    pub fn you(&self) -> String {
        self.you.launcher.clone()
    }

    /// The person whose client this is; empty at a hub that does not say.
    pub fn person(&self) -> String {
        self.you.person.clone()
    }

    /// The tailnet this connection reaches the hub over, by the hub's name for it; empty for plain TCP.
    pub fn tailnet(&self) -> String {
        self.you.tailnet.clone()
    }

    pub async fn nodes(&self) -> Result<Vec<NodeInfo>, CoreError> {
        Ok(self.hub.nodes().await?.into_iter().map(node).collect())
    }

    /// The sessions that run.
    pub async fn sessions(&self) -> Result<Vec<SessionInfo>, CoreError> {
        let live = v2::Filter { life: v2::Life::Live.into(), ..Default::default() };
        Ok(self.hub.sessions(live).await?.into_iter().map(session).collect())
    }

    /// What waits for a person on `sessions`.
    pub async fn pending(&self, sessions: &[SessionInfo]) -> Result<Vec<PendingInfo>, CoreError> {
        let of = |id: &str| sessions.iter().find(|s| s.id == id).map(|s| s.node_id.clone()).unwrap_or_default();
        let all = self.hub.requests(Default::default()).await?;
        Ok(all.into_iter().map(|r| pending(of(&r.session), r)).collect())
    }

    /// Health samples of a node since a time.
    pub async fn health(&self, node_id: String, since_ms: i64) -> Result<Vec<HealthPoint>, CoreError> {
        let req = v2::HealthRequest { node: node_id, since_ms };
        let got = self.ask(req, |c, r| async move { c.nodes().health(r).await }).await?;
        let point = |s: v2::Sample| HealthPoint {
            time_ms: s.time_ms,
            metrics: s.metrics.into_iter().map(|(name, value)| MetricValue { name, value }).collect(),
        };
        Ok(got.samples.into_iter().map(point).collect())
    }

    /// Allows a held permission request.
    pub async fn allow(&self, pending_id: String) -> Result<(), CoreError> {
        Ok(self.hub.allow(&pending_id).await?)
    }

    /// Denies a held permission request; Claude sees the message.
    pub async fn deny(&self, pending_id: String, message: String) -> Result<(), CoreError> {
        Ok(self.hub.deny(&pending_id, &message).await?)
    }

    /// Answers a held question: for each question text, the chosen labels or one free-text answer.
    pub async fn answer(&self, pending_id: String, answers: HashMap<String, Vec<String>>) -> Result<(), CoreError> {
        Ok(self.hub.answer(&pending_id, answers).await?)
    }

    /// Answers a session's open question, whether the node still holds it or not (phase
    /// PHS-20261214-rk9bm8 item 27): through the hold, else by typing into Claude Code's dialog
    /// for a session under `saarthi run`; refused for another.
    pub async fn answer_question(
        &self,
        session_id: String,
        answers: HashMap<String, Vec<String>>,
    ) -> Result<(), CoreError> {
        Ok(self.hub.session(session_id).answer_at_terminal(answers).await?)
    }

    /// Sends a prompt; one that is queued the node holds while the session works, and it shows
    /// in the session's queue instead (`on_queue`). `photos` are saved on the node and their
    /// paths added to the text (ADR-0071). Sent again by the same `request_id` it goes out once,
    /// whatever became of the first answer; an empty one is random.
    pub async fn prompt(
        &self,
        session_id: String,
        text: String,
        when: SendWhen,
        photos: Vec<Photo>,
        request_id: String,
    ) -> Result<PromptSent, CoreError> {
        let mut session = self.hub.session(session_id);
        let mut prompt = session.send(text);
        prompt = match when {
            SendWhen::Now => prompt,
            SendWhen::Queued => prompt.queued(),
            SendWhen::AfterInterrupt => prompt.after_interrupt(),
        };
        if !request_id.is_empty() {
            prompt = prompt.request_id(request_id);
        }
        for p in photos {
            prompt = prompt.attach(p.name, p.data);
        }
        let sent = prompt.await?;
        Ok(PromptSent { queued: sent.queued.is_some(), note: sent.note })
    }

    /// What the hub holds of a session (phase PHS-20261117-f22kxe item 19).
    pub async fn session_about(&self, session_id: String) -> Result<SessionAbout, CoreError> {
        let req = v2::GetRequest { session: session_id };
        let got = self.ask(req, |c, r| async move { c.sessions().get(r).await }).await?;
        let held = got.held.unwrap_or_default();
        Ok(SessionAbout {
            events: held.events,
            bytes: held.bytes,
            transcript_lines: held.lines,
            first_ms: held.first_ms,
            last_ms: held.last_ms,
        })
    }

    /// What a background shell of a session has written: its end (phase PHS-20261209-gmam6v
    /// item 17).
    pub async fn task_output(&self, session_id: String, task_id: String) -> Result<TaskOutput, CoreError> {
        self.task_output_since(session_id, task_id, String::new()).await
    }

    /// What came into it since a place, [`TaskOutput::next`] of the last; with none its end. [`written::Written`] reads it.
    pub async fn task_output_since(
        &self,
        session_id: String,
        task_id: String,
        from: String,
    ) -> Result<TaskOutput, CoreError> {
        let req = v2::TaskOutputRequest { session: session_id, task: task_id, from };
        let got = self.ask(req, |c, r| async move { c.sessions().task_output(r).await }).await?;
        Ok(TaskOutput { output: got.output, truncated: got.truncated, next: got.next, anew: got.anew })
    }

    /// The background shells of a session, each with how it goes on now. Asked as their list is looked at; a hub or a
    /// machine before 0.32 has them without that.
    pub async fn tasks(&self, session_id: String) -> Result<Vec<BackgroundTask>, CoreError> {
        Ok(self.hub.session(session_id).tasks().await?.into_iter().map(task).collect())
    }

    /// Which commands a session takes, for the menu at a `/` in its box ([`crate::commands`]). Asked each time that the menu
    /// opens, as they change while it runs.
    pub async fn commands_of(&self, session_id: String) -> Result<commands::CommandList, CoreError> {
        Ok(self.hub.session(session_id).commands().await?.into())
    }

    /// Stops a background shell of a session: a spawned session's at once, another's by asking
    /// Claude to in a prompt.
    pub async fn stop_task(&self, session_id: String, task_id: String) -> Result<String, CoreError> {
        let req = v2::StopTaskRequest { session: session_id, task: task_id };
        Ok(self.hub.act(req, |c, r| async move { c.sessions().stop_task(r).await }).await?.note)
    }

    /// Switches a session's permission mode (phase PHS-20261209-gmam6v item 18): a spawned
    /// session at once, one under `saarthi run` by Shift+Tab at its terminal (the next prompt
    /// confirms it), refused for others; bypass only for a session started in it.
    pub async fn set_permission_mode(&self, session_id: String, mode: String) -> Result<String, CoreError> {
        let req = v2::SetModeRequest { session: session_id, mode };
        Ok(self.ask(req, |c, r| async move { c.sessions().set_mode(r).await }).await?.note)
    }

    /// Moves a session to another of the hub's Claude tokens (ADR-0086): a running one from its
    /// next API request, with no restart; an ended one from its next resume. Says which.
    pub async fn switch_account(&self, session_id: String, claude_token: String) -> Result<String, CoreError> {
        let req = v2::SetAccountRequest { session: session_id, account: named(claude_token) };
        let got = self.ask(req, |c, r| async move { c.sessions().set_account(r).await }).await?;
        Ok(if got.at_resume { "from its next resume".into() } else { String::new() })
    }

    /// Switches a session's model and effort (phase PHS-20261117-f22kxe item 18); empty
    /// leaves one as it is.
    pub async fn set_model(&self, session_id: String, model: String, effort: String) -> Result<String, CoreError> {
        let req = v2::SetModelRequest { session: session_id, model, effort };
        Ok(self.ask(req, |c, r| async move { c.sessions().set_model(r).await }).await?.note)
    }

    /// A session's draft prompt as the hub keeps it; an empty id for the new-session form (item 7).
    pub async fn get_draft(&self, session_id: String) -> Result<DraftInfo, CoreError> {
        let req = v2::GetDraftRequest { session: session_id };
        let got = self.ask(req, |c, r| async move { c.sessions().get_draft(r).await }).await?;
        Ok(draft(String::new(), got))
    }

    /// Keeps what is typed in a session's box on the hub, for every client; empty forgets it.
    pub async fn set_draft(&self, session_id: String, text: String) -> Result<DraftInfo, CoreError> {
        let req = v2::SetDraftRequest { session: session_id, text };
        // Not again by itself: what was typed since goes in its place.
        let got = self.hub.act(req, |c, r| async move { c.sessions().set_draft(r).await }).await?;
        Ok(draft(String::new(), got))
    }

    /// Sets and removes labels on sessions, live or ended (ADR-0088): on all of them, or, when one of them cannot be
    /// labelled, on none.
    pub async fn set_labels(
        &self,
        sessions: Vec<String>,
        set: HashMap<String, String>,
        remove: Vec<String>,
    ) -> Result<(), CoreError> {
        let req = v2::SetLabelsRequest { sessions, set, remove };
        self.ask(req, |c, r| async move { c.sessions().set_labels(r).await }).await.map(|_| ())
    }

    /// What a label is set to, the latest used first: of `project`, every project there is.
    pub async fn label_values(&self, label: String) -> Result<Vec<LabelValue>, CoreError> {
        let got = self.ask(v2::ValuesRequest { label }, |c, r| async move { c.labels().values(r).await }).await?;
        Ok(got.values.into_iter().map(|v| LabelValue { value: v.value, sessions: v.sessions }).collect())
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
        let (by, label) = grouping(&group_by);
        let filter = Some(v2::Filter { labels, ..Default::default() });
        let req = v2::StatsRequest { filter, since_ms, until_ms: 0, group_by: by.into(), label };
        let got = self.ask(req, |c, r| async move { c.stats().query(r).await }).await?;
        Ok(stats(got, group_by))
    }

    /// One session's usage over its whole life, a group per account that served it (phase
    /// PHS-20261214-rk9bm8 item 21): a switch midway shows as two.
    pub async fn session_usage(&self, session_id: String) -> Result<StatsInfo, CoreError> {
        let filter = Some(v2::Filter { session: session_id, ..Default::default() });
        let req = v2::StatsRequest { filter, group_by: v2::GroupBy::Account.into(), ..Default::default() };
        let got = self.ask(req, |c, r| async move { c.stats().query(r).await }).await?;
        Ok(stats(got, "account".into()))
    }

    /// Deletes an ended session from the hub, for good (ADR-0065).
    pub async fn delete_session(&self, session_id: String) -> Result<(), CoreError> {
        let req = v2::DeleteRequest { session: session_id };
        self.hub.act(req, |c, r| async move { c.sessions().delete(r).await }).await?;
        Ok(())
    }

    /// Takes a queued prompt off a session's queue: delivered now when `send`, else dropped. False when it was no
    /// longer there.
    pub async fn unqueue(&self, session_id: String, queued_id: String, send: bool) -> Result<bool, CoreError> {
        let req = v2::UnqueueRequest { session: session_id, queued: queued_id, send };
        Ok(!self.hub.act(req, |c, r| async move { c.sessions().unqueue(r).await }).await?.was_gone)
    }

    pub async fn interrupt(&self, session_id: String) -> Result<(), CoreError> {
        Ok(self.hub.session(session_id).interrupt().await?)
    }

    pub async fn kill(&self, session_id: String) -> Result<(), CoreError> {
        Ok(self.hub.session(session_id).kill().await?)
    }

    /// Starts a headless session on a node and returns its id (ADR-0034). An empty prompt
    /// starts it idle; an empty model is claude's default; `create` makes a missing
    /// directory under the node's spawn root; an empty `permission_mode` is the user's
    /// default, `bypassPermissions` runs every tool without asking; an empty `profile` runs
    /// it as the node's user, otherwise under that launch profile of the node (ADR-0038).
    /// `claude_token` names the Claude token to run under: None for the node's default,
    /// empty for the node's own login (ADR-0039). `harness` names the agent, empty for the node's first. `request_id` as for
    /// [`Hub::prompt`].
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn(&self, with: StartWith) -> Result<String, CoreError> {
        let StartWith { node_id, cwd, prompt, model, create, .. } = with;
        let StartWith { permission_mode, profile, claude_token, labels, harness, request_id, .. } = with;
        let mut start = self.hub.start(On::node(node_id).dir(cwd)).prompt(prompt).model(model);
        start = start.mode(permission_mode).profile(profile).labels(labels).harness(harness);
        start = start.account(claude_token.map(named).unwrap_or_default());
        if create {
            start = start.create();
        }
        if !request_id.is_empty() {
            start = start.request_id(request_id);
        }
        Ok(start.await?.id().to_string())
    }

    /// Continues a finished session headless, in place (ADR-0036); an empty prompt resumes
    /// it idle. `claude_token` as for `spawn`, except that None is the token the session
    /// last ran under. `request_id` as for [`Hub::prompt`].
    pub async fn resume(
        &self,
        session_id: String,
        prompt: String,
        model: String,
        claude_token: Option<String>,
        request_id: String,
    ) -> Result<Resumed, CoreError> {
        let mut session = self.hub.session(&session_id);
        let mut resume = session.resume().prompt(prompt).model(model);
        resume = resume.account(claude_token.map(named).unwrap_or_default());
        if !request_id.is_empty() {
            resume = resume.request_id(request_id);
        }
        resume.await?;
        let forked = if session.id() == session_id { String::new() } else { session.id().to_string() };
        Ok(Resumed { note: session.note().to_string(), session_id: forked })
    }

    /// Forks a session onto `to_node_id`, the same node or another, in `cwd` there (ADR-0087):
    /// a new session from the hub's copy of its conversation, with its paths moved and its
    /// project memory carried, starting with `prompt` (empty: idle). `claude_token` as for
    /// `resume`; `labels` beside its parent's. The new session's id, and the note of what was carried.
    #[allow(clippy::too_many_arguments)]
    pub async fn fork(&self, with: ForkWith) -> Result<Resumed, CoreError> {
        let ForkWith { session_id, to_node_id, cwd, create, prompt, model, claude_token, labels } = with;
        let mut fork = self.hub.session(session_id).fork().on(On::node(to_node_id).dir(cwd));
        fork = fork.prompt(prompt).model(model).account(claude_token.map(named).unwrap_or_default()).labels(labels);
        if create {
            fork = fork.create();
        }
        let made = fork.await?;
        Ok(Resumed { note: made.note().to_string(), session_id: made.id().to_string() })
    }

    /// Sessions newest first, live and ended, at most `limit`, that `filter` keeps; `page` is empty for the first, and
    /// then what the last one has as `next`. `node_id` empty for every node.
    pub async fn history(
        &self,
        node_id: String,
        page: String,
        limit: u32,
        filter: SessionFilter,
    ) -> Result<HistoryPage, CoreError> {
        let got = self.list(filter.on(node_id), page, limit).await?;
        let items: Vec<HistoryItem> = got.found.into_iter().map(history_item).collect();
        Ok(HistoryPage { items, next: got.next })
    }

    /// Sessions whose transcript or title match `query`, best first, on one node or (empty)
    /// every node (ADR-0063), that `filter` keeps.
    pub async fn search(
        &self,
        query: String,
        node_id: String,
        filter: SessionFilter,
    ) -> Result<Vec<SearchHit>, CoreError> {
        let got = self.list(v2::Filter { text: query, ..filter.on(node_id) }, String::new(), 30).await?;
        let hit = |f: v2::Found| SearchHit {
            session: session(f.session.unwrap_or_default()),
            snippet: f.snippet,
            seq: f.at.unwrap_or_default().seq,
        };
        Ok(got.found.into_iter().map(hit).collect())
    }

    /// How many sessions the history or, with a `query`, a search has for these, and how many with another choice; by
    /// the keys of `labels` too (by none: `project`). `live`: those that run alone, or those that ended. None at a hub
    /// before 0.32, which does not count: say no number then.
    pub async fn count_sessions(
        &self,
        node_id: String,
        query: String,
        live: Option<bool>,
        filter: SessionFilter,
        labels: Vec<String>,
    ) -> Result<Option<SessionCounts>, CoreError> {
        let filter = SessionFilter { live: live.or(filter.live), ..filter };
        let filter = v2::Filter { text: query, ..filter.on(node_id) };
        let keys: Vec<&str> = labels.iter().map(String::as_str).collect();
        Ok(self.hub.count(filter, &keys).await?.map(Into::into))
    }

    /// Switches a node's keep-awake hold on or off (ADR-0031).
    pub async fn set_keep_awake(&self, node_id: String, on: bool) -> Result<String, CoreError> {
        let req = v2::SetNodeRequest {
            node: node_id,
            change: Some(set_node_request::Change::KeepAwake(on)),
            ..Default::default()
        };
        Ok(self.ask(req, |c, r| async move { c.nodes().set(r).await }).await?.note)
    }

    /// The named Claude tokens the hub holds, with their dates and latest usage.
    pub async fn claude_tokens(&self) -> Result<Vec<ClaudeTokenInfo>, CoreError> {
        let got = self.ask(v2::ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await?;
        Ok(got.accounts.into_iter().map(|a| account(a, &self.you.person)).collect())
    }

    /// The quotas on the accounts that this client may see, and how they stand (ADR-0111); none from a hub that knows no
    /// quotas.
    pub async fn quotas(&self) -> Result<Vec<QuotaInfo>, CoreError> {
        Ok(self.quotas_and_weeks().await?.0)
    }

    /// Raises a quota to `most`, as it is by now: one that is gone, or has more already, stays as it is.
    pub async fn raise_quota(&self, quota: String, most: f64) -> Result<(), CoreError> {
        let all = self.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await?;
        let Some(is) = all.quotas.into_iter().find(|q| q.id == quota && q.most < most) else { return Ok(()) };
        let req = v2::SetQuotaRequest { quota: Some(v2::Quota { most, ..is }) };
        self.ask(req, |c, r| async move { c.quotas().set(r).await }).await?;
        Ok(())
    }

    /// Sends the prompt of a refused turn again: under the account that is named, else once the quota is raised to
    /// `most`, else as things are. Nothing is sent unless that was done before. However often this client asks for it, the
    /// hub takes the prompt of that turn once.
    pub async fn send_again(
        &self,
        session_id: String,
        refused: RefusedTurn,
        text: String,
        most: Option<f64>,
        claude_token: Option<String>,
    ) -> Result<PromptSent, CoreError> {
        if let Some(claude_token) = claude_token {
            self.switch_account(session_id.clone(), claude_token).await?;
        } else if let Some(most) = most {
            self.raise_quota(refused.quota.clone(), most).await?;
        }
        let id = refused.request_id(&session_id);
        self.prompt(session_id, text, SendWhen::Now, Vec::new(), id).await
    }

    /// Sets a token's expiry by hand, or with 0 goes back to a year after first seen;
    /// returns the token as it is now.
    pub async fn set_claude_token_expiry(&self, name: String, expires_ms: i64) -> Result<ClaudeTokenInfo, CoreError> {
        let req = v2::SetAccountDefaultsRequest { name, expires_ms: Some(expires_ms), default_model: None };
        let now = self.ask(req, |c, r| async move { c.accounts().set(r).await }).await?;
        Ok(account(now, &self.you.person))
    }

    /// Sets a token's default model (ADR-0079), empty to clear; returns the token as it is now.
    pub async fn set_claude_token_model(&self, name: String, model: String) -> Result<ClaudeTokenInfo, CoreError> {
        let req = v2::SetAccountDefaultsRequest { name, expires_ms: None, default_model: Some(model) };
        let now = self.ask(req, |c, r| async move { c.accounts().set(r).await }).await?;
        Ok(account(now, &self.you.person))
    }

    /// The models a Claude token's account can use (ADR-0093), newest first; an empty name
    /// for the first account this client may see. Build a picker with [`models::model_choices`].
    pub async fn list_models(&self, claude_token: String) -> Result<Vec<models::ModelInfo>, CoreError> {
        let req = v2::ModelsRequest { account: claude_token, ..Default::default() };
        let got = self.ask(req, |c, r| async move { c.accounts().models(r).await }).await?;
        Ok(got.models.into_iter().map(Into::into).collect())
    }

    /// The models that a session of `harness` can be started on at a node: under an account, `None` for what is usual there
    /// and empty for the machine's own login. Asked as a list is opened; the machine may ask its agent for it.
    pub async fn models_for_start(
        &self,
        node_id: String,
        harness: String,
        account: Option<String>,
    ) -> Result<models::ModelList, CoreError> {
        let account = account.map(named).unwrap_or_default();
        let ask = v2::ModelsRequest { account, node: node_id, harness: harness.clone(), ..Default::default() };
        Ok(models::list(&harness, self.hub.models(ask).await?))
    }

    /// Those that a session can be switched to.
    pub async fn models_of_session(&self, session_id: String, harness: String) -> Result<models::ModelList, CoreError> {
        let ask = v2::ModelsRequest { session: session_id, ..Default::default() };
        Ok(models::list(&harness, self.hub.models(ask).await?))
    }

    /// Sets the account that an agent's sessions run under on a node when none is picked, of `claude-code` when it is not
    /// said; an empty name for the node's own login.
    #[uniffi::method(default(harness = ""))]
    pub async fn set_default_claude_token(
        &self,
        node_id: String,
        name: String,
        harness: String,
    ) -> Result<(), CoreError> {
        let change = Some(set_node_request::Change::Account(named(name)));
        let req = v2::SetNodeRequest { node: node_id, change, harness };
        self.ask(req, |c, r| async move { c.nodes().set(r).await }).await.map(|_| ())
    }

    /// What a directory's settings would have a session run there, and whether they are trusted (ADR-0114).
    pub async fn look_at_folder(&self, node: String, cwd: String, harness: String) -> Result<FolderInfo, CoreError> {
        let req = v2::LookAtFolderRequest { node, cwd, harness };
        match self.hub.ask(req, |c, r| async move { c.nodes().look_at_folder(r).await }).await {
            Ok(f) => Ok(f.into()),
            // Whom it is not for, which the hub's words do not say.
            Err(Failure::Refused { .. }) => Err(CoreError::Hub { reason: crate::folders::MAY_NOT_TRUST.into() }),
            Err(e) => Err(e.into()),
        }
    }

    /// Trusts it as it was `seen` ([`FolderInfo::seen`]); with nothing seen, no more.
    pub async fn trust_folder(
        &self,
        node: String,
        cwd: String,
        harness: String,
        seen: String,
    ) -> Result<Trusted, CoreError> {
        let req = v2::TrustFolderRequest {
            node: node.clone(),
            cwd: cwd.clone(),
            harness: harness.clone(),
            seen: seen.clone(),
        };
        match self.hub.ask(req, |c, r| async move { c.nodes().trust_folder(r).await }).await {
            Ok(folder) => Ok(Trusted { folder: folder.into(), moved: false }),
            Err(e) => {
                // Refused as it is another by now, or for a reason of its own.
                let now = self.look_at_folder(node, cwd, harness).await.ok().filter(|now| now.seen != seen);
                now.map(|folder| Trusted { folder, moved: true }).ok_or(e.into())
            }
        }
    }

    /// Has the hub post notifications to a UnifiedPush endpoint (ADR-0026).
    pub async fn register_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = v2::RegisterPushRequest { endpoint, unregister: false };
        self.ask(req, |c, r| async move { c.notifications().register_push(r).await }).await.map(|_| ())
    }

    pub async fn unregister_push(&self, endpoint: String) -> Result<(), CoreError> {
        let req = v2::RegisterPushRequest { endpoint, unregister: true };
        self.ask(req, |c, r| async move { c.notifications().register_push(r).await }).await.map(|_| ())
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
        use v2::{service_down, service_up::Body};
        let header = |h: HeaderInfo| v2::HttpHeader { name: h.name, value: h.value.into_bytes() };
        let headers = headers.into_iter().map(header).collect();
        let has_body = body.is_some();
        let open = v2::service_up::Open { node: node_id, service, method, path, headers, has_body };
        let mut parts = vec![v2::ServiceUp { body: Some(Body::Open(open)) }];
        for piece in body.unwrap_or_default().chunks(SERVICE_PIECE) {
            parts.push(v2::ServiceUp { body: Some(Body::BodyPiece(piece.to_vec())) });
        }
        let mut nodes = self.hub.calls()?.nodes();
        let mut stream = nodes.service(tokio_stream::iter(parts)).await?.into_inner();
        let Some(service_down::Body::Head(head)) = stream.message().await?.and_then(|m| m.body) else {
            return Err(CoreError::Hub { reason: "the service's answer came without its head".into() });
        };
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
        use v2::terminal_down::Body;
        let (up, up_rx) = tokio::sync::mpsc::unbounded_channel();
        let size = v2::Size { cols, rows, width_px, height_px };
        let open = terminal_up::Open { node: node_id, shell: shell_id, size: Some(size) };
        let _ = up.send(v2::TerminalUp { body: Some(terminal_up::Body::Open(open)) });
        let mut stream = self.hub.calls()?.nodes().terminal(UnboundedReceiverStream::new(up_rx)).await?.into_inner();
        tokio::spawn(async move {
            loop {
                match stream.message().await {
                    Ok(Some(m)) => match m.body {
                        Some(Body::Attached(shell)) => listener.on_attached(shell),
                        Some(Body::Output(bytes)) => listener.on_output(bytes),
                        Some(Body::Ended(why)) => return listener.on_ended(why),
                        None => {}
                    },
                    Ok(None) => return listener.on_dropped("the terminal's stream closed".into()),
                    Err(s) => {
                        use saarthi_client::Failure::*;
                        let failure = saarthi_client::Failure::from(s);
                        let why = failure.to_string();
                        return match failure {
                            // The way there went, and the shell may well go on.
                            Unreached { .. } | Unsure { .. } | Again { .. } | Away { .. } => listener.on_dropped(why),
                            _ => listener.on_ended(why),
                        };
                    }
                }
            }
        });
        Ok(Arc::new(TerminalHandle { up: std::sync::Mutex::new(Some(up)) }))
    }

    /// The shells a node's holder keeps (ADR-0078), oldest first.
    pub async fn shells(&self, node_id: String) -> Result<Vec<ShellInfo>, CoreError> {
        let got =
            self.ask(v2::ShellsRequest { node: node_id }, |c, r| async move { c.nodes().shells(r).await }).await?;
        let shell = |s: v2::Shell| {
            let size = s.size.unwrap_or_default();
            let (id, title) = (s.id, s.title);
            ShellInfo { id, started_ms: s.started_ms, clients: s.clients, cols: size.cols, rows: size.rows, title }
        };
        Ok(got.shells.into_iter().map(shell).collect())
    }

    /// Ends a shell a node's holder keeps; every client attached is told.
    pub async fn kill_shell(&self, node_id: String, shell_id: String) -> Result<(), CoreError> {
        let req = v2::KillShellRequest { node: node_id, shell: shell_id };
        self.hub.act(req, |c, r| async move { c.nodes().kill_shell(r).await }).await?;
        Ok(())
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
            return Err(CoreError::Hub {
                reason: format!("yajna answered {}: {}", r.status, String::from_utf8_lossy(&body).trim()),
            });
        }
        notebooks(&node_id, &body)
    }

    /// Holds the hub's notifications stream (ADR-0075): while held, the hub sends this
    /// client's notifications here instead of to its UnifiedPush endpoints.
    pub async fn notifications(&self, listener: Arc<dyn NotificationListener>) -> Result<Arc<Subscription>, CoreError> {
        let mut stream = self.hub.calls()?.notifications().subscribe(v2::SubscribeRequest {}).await?.into_inner();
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
    /// The events of a session's before `at`: of the last `lines` lines of its harness's before it, after the one
    /// that says where they begin. With an `agent`, of that one's.
    pub(crate) async fn older(
        &self,
        session: &str,
        agent: &str,
        at: v2::Cursor,
        lines: u32,
    ) -> Result<Vec<Event>, CoreError> {
        Ok(self.hub.session(session).events().agent(agent).last(lines).before(at).all().await?)
    }
}

/// The size of the pieces a request body is sent in.
const SERVICE_PIECE: usize = 1 << 20;
