//! The machine's sessions: as this node knows them, and what is done with them.

use std::time::Duration;

use saarthi_harness::Origin as From;
use saarthi_proto::commands;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v1::{self, BackgroundTask, Launch, SessionStatus};
use saarthi_proto::event::v2::{Caps, Event};
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::{self as node, Command, CommandResult, command::Action};
use tonic::{Request, Response, Status};

use super::{Answer, HOST, LOCAL, Local, Stream_, away, done};

/// How long a call may take that is not said to wait: under the 20 s that a client is promised.
const ANSWERS_IN: Duration = Duration::from_secs(18);

fn unsupported(what: &str, why: &str) -> Status {
    fail(why, Why::Unsupported(Unsupported { what: what.into() }))
}

fn task(t: BackgroundTask) -> Task {
    let state = match t.status.as_str() {
        "running" => TaskState::Running,
        "completed" => TaskState::Completed,
        "failed" => TaskState::Failed,
        "killed" | "stopped" => TaskState::Stopped,
        _ => TaskState::Unspecified,
    };
    Task {
        id: t.id,
        kind: t.kind,
        state: state.into(),
        description: t.description,
        command: t.command,
        started_ms: t.started_ms,
        ended_ms: t.ended_ms,
        exit_code: t.exit_code,
        ..Default::default()
    }
}

/// What may be done with a session from here: its harness can, and it is in a state for it. What needs the hub is not here.
fn can(s: &v1::Session, caps: &Caps, state: State) -> Vec<i32> {
    let lives = state != State::Ended;
    let acts = [
        (Act::Read, true),
        (Act::Send, lives),
        (Act::Interrupt, matches!(state, State::Busy | State::Waiting) && caps.interrupt),
        (Act::Kill, lives),
        (Act::Resume, !lives && caps.resume && s.account.is_empty()),
        (Act::SetModel, lives && caps.models),
        (Act::SetMode, lives && !caps.modes.is_empty()),
        (Act::StopTask, lives && s.background_tasks.iter().any(|t| t.status == "running")),
    ];
    acts.into_iter().filter(|(_, may)| *may).map(|(act, _)| act.into()).collect()
}

impl Local {
    /// The harness's id of a session of this machine's.
    pub(super) fn own(&self, id: &str) -> Result<String, Status> {
        let own = self.parts.sessions.outbox().ids().own(id);
        own.ok_or_else(|| away("this machine has no session of that id, and only the hub knows of others"))
    }

    /// The sessions that this run of the node knows, live and ended, the newest first.
    pub(super) async fn sessions(&self) -> Vec<Session> {
        let held = self.parts.pending.snapshot().await;
        let all = self.parts.sessions.snapshot().await.into_iter();
        let waits = |s: &v1::Session| held.iter().any(|p| p.session_id == s.harness_session);
        let mut all: Vec<Session> = all.map(|s| (waits(&s), s)).map(|(waits, s)| self.told(s, waits)).collect();
        all.sort_by(|a, b| (b.started_ms, &b.id).cmp(&(a.started_ms, &a.id)));
        all
    }

    /// One of them, by the harness's id.
    pub(super) async fn session(&self, own: &str) -> Option<Session> {
        let s = self.parts.sessions.stated_as(own).await?;
        Some(self.told(s, self.parts.pending.holds(own).await))
    }

    /// A session as this node knows it. Its labels, who launched it and which it was forked from are the hub's to say, and
    /// are left out.
    fn told(&self, s: v1::Session, waits: bool) -> Session {
        let outbox = self.parts.sessions.outbox();
        let (own, shown) = (&s.harness_session, outbox.heard().shown(&s.harness_session));
        let state = match s.status() {
            _ if s.ended_ms.is_some() => State::Ended,
            _ if waits || s.at_dialog => State::Waiting,
            SessionStatus::Busy => State::Busy,
            SessionStatus::Idle => State::Idle,
            SessionStatus::Unspecified => State::Unspecified,
        };
        let caps = s.caps.clone().unwrap_or_default();
        let spawned = s.launch() == Launch::Spawned;
        let how = self.parts.sessions.begun().get(own).map(|k| k.how).unwrap_or_default();
        Session {
            id: outbox.ids().id(own),
            node: self.hub.node(),
            state: state.into(),
            can: can(&s, &caps, state),
            caps: Some(caps),
            origin: match s.launch() {
                Launch::Bare => Origin::Bare,
                Launch::Wrapper => Origin::Wrapped,
                Launch::Spawned => Origin::Spawned,
                Launch::Unspecified => Origin::Unspecified,
            }
            .into(),
            harness: s.harness,
            harness_session: s.harness_session,
            cwd: s.cwd,
            branch: shown.branch,
            remote: shown.remote,
            started_ms: s.started_ms,
            ended_ms: s.ended_ms.unwrap_or_default(),
            title: shown.title,
            first_prompt: shown.first_prompt,
            last_reply: shown.last_reply,
            last_turn: shown.last_turn,
            account: if s.account.is_empty() { LOCAL.into() } else { s.account },
            model: shown.model,
            effort: shown.effort,
            mode: s.permission_mode,
            profile: if s.profile.is_empty() { HOST.into() } else { s.profile },
            bounds: how.bounds.filter(|b| *b != Bounds::default()),
            tasks: s.background_tasks.into_iter().map(task).collect(),
            suggestion: s.prompt_suggestion,
            agents: s.agents,
            // Gone on with at a terminal, its person was asked there.
            unfollowed: Some(shown.unfollowed).filter(|u| spawned && !u.folder.is_empty()),
            unanswered: shown.unanswered.filter(|_| state == State::Busy),
            ..Default::default()
        }
    }

    /// Refuses a filter by what this node does not know, which would else keep too much or too little.
    pub(super) fn can_judge(&self, f: &Filter) -> Result<(), Status> {
        for (what, asked) in [
            ("words", !f.text.is_empty()),
            ("who launched a session", !f.launched_by.is_empty()),
            ("labels", !f.labels.is_empty() || !f.without.is_empty()),
            ("the repository", !f.remote.is_empty()),
            ("whose they are", !["", "me"].contains(&&*f.person) && f.person != self.hub.person()),
        ] {
            if asked {
                return Err(away(format!("only it can tell sessions by {what}")));
            }
        }
        if f.node.is_empty() { Ok(()) } else { self.here(&f.node) }
    }

    pub(super) fn keeps(&self, f: &Filter, s: &Session) -> bool {
        let under = |dir: &str| s.cwd == dir || s.cwd.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'));
        let ended = s.state() == State::Ended;
        let life = match f.life() {
            Life::Live => !ended,
            Life::Ended => ended,
            Life::Both | Life::Unspecified => true,
        };
        life && (f.session.is_empty() || f.session == s.id) && (f.cwd.is_empty() || under(f.cwd.trim_end_matches('/')))
    }

    /// One that has not ended, by the harness's id.
    async fn living(&self, id: &str) -> Result<v1::Session, Status> {
        let s = self.known(id).await?;
        match s.ended_ms {
            None => Ok(s),
            Some(_) => {
                let ended = Why::State(WrongState { is: State::Ended.into() });
                Err(fail("the session has ended: resume it", ended))
            }
        }
    }

    async fn known(&self, id: &str) -> Result<v1::Session, Status> {
        let own = self.own(id)?;
        let s = self.parts.sessions.stated_as(&own).await;
        s.ok_or_else(|| {
            away("the session ended before this machine's node began, so what there is of it is at the hub")
        })
    }

    /// The id of what a client asked for by one of its own, the same as the hub makes for it, by which it is done once
    /// whoever of the two is asked first.
    fn command_id(&self, call: &str, request: &str) -> String {
        match request {
            "" => uuid::Uuid::new_v4().simple().to_string(),
            request => saarthi_proto::asked::command_id(&self.launcher(), call, request),
        }
    }

    /// Has a session started or gone on with, and says what came of it, or that it is under way.
    async fn starts(&self, cmd: Command, labels: std::collections::HashMap<String, String>) -> Answer<Started> {
        let (id, session, commands) = (cmd.id.clone(), cmd.session_id.clone(), self.commands.clone());
        // It goes on though whoever asked hangs up.
        let asked = tokio::spawn(async move { commands.ask(cmd, labels).await });
        let result = match tokio::time::timeout(ANSWERS_IN, asked).await {
            Ok(result) => done(result.map_err(|e| Status::internal(e.to_string()))?)?,
            Err(_) => {
                let session = self.commands.asked().session(&id).unwrap_or(session);
                return Ok(Response::new(Started { session, starting: true, ..Default::default() }));
            }
        };
        let CommandResult { session_id, note, memory_added, memory_kept, .. } = result;
        let session = if session_id.is_empty() { session } else { session_id };
        let cursor = Some(self.commands.asked().place(&id).unwrap_or_default());
        Ok(Response::new(Started { session, starting: false, note, memory_added, memory_kept, cursor }))
    }

    /// Refuses to run under anything but the machine's own login, which is named or was the session's.
    fn runs_here(&self, account: &str) -> Result<(), Status> {
        match account {
            LOCAL => Ok(()),
            "" => Err(away(
                "it knows which account is usual here. To run on this machine's own login name the account `local` (--own-login)",
            )),
            name => Err(away(format!(
                "the account {name} is there. This machine's own login is the account `local` (--own-login)"
            ))),
        }
    }
}

#[tonic::async_trait]
impl sessions_server::Sessions for Local {
    async fn start(&self, r: Request<StartRequest>) -> Answer<Started> {
        let r = r.into_inner();
        let id = self.command_id("Start", &r.request_id);
        let session_id = format!("s_{}", &uuid::Uuid::new_v4().simple().to_string()[..24]);
        // What was asked of the hub before it went is told of, whatever it was to run under.
        if !self.commands.asked().knows(&id) {
            self.here(&r.node)?;
            if r.from.is_some() {
                return Err(away("a fork goes on with what the hub has of a session"));
            }
            self.runs_here(&r.account)?;
        }
        let spawn = node::Spawn {
            cwd: r.cwd,
            prompt: r.prompt,
            model: r.model,
            create: r.create,
            permission_mode: r.mode,
            profile: if r.profile == HOST { String::new() } else { r.profile },
            account: None,
            harness: r.harness,
            bounds: r.bounds,
            extras: r.extras,
        };
        let cmd = Command { id, session_id, action: Some(Action::Spawn(spawn)), ..Default::default() };
        self.starts(cmd, r.labels).await
    }

    async fn resume(&self, r: Request<ResumeRequest>) -> Answer<Started> {
        let r = r.into_inner();
        let id = self.command_id("Resume", &r.request_id);
        let s = self.known(&r.session).await?;
        let kept = self.parts.sessions.begun().get(&s.harness_session);
        let mut without = Vec::new();
        if !self.commands.asked().knows(&id) {
            self.runs_here(match r.account.as_str() {
                "" if s.account.is_empty() => LOCAL,
                "" => &s.account,
                named => named,
            })?;
            // Held to less than it was, it would do what somebody forbade it.
            if kept.is_none() && !matches!(s.launch(), Launch::Bare | Launch::Wrapper) {
                return Err(away("only it knows what the session is held to"));
            }
            let lent = r.extras.as_ref().map(crate::begun::names).unwrap_or_default();
            without.extend(kept.iter().flat_map(|k| &k.how.lent).filter(|n| !lent.contains(n)).cloned());
        }
        let resume = node::Resume {
            cwd: s.cwd,
            prompt: r.prompt,
            model: r.model,
            account: None,
            profile: s.profile,
            last_line_id: String::new(),
            harness_session: s.harness_session,
            permission_mode: self.goes_on_in(&s.harness, &s.permission_mode),
            harness: s.harness,
            bounds: Some(kept.and_then(|k| k.how.bounds).unwrap_or_default()),
            extras: r.extras,
        };
        let cmd = Command { id, session_id: r.session, action: Some(Action::Resume(resume)), ..Default::default() };
        let mut started = self.starts(cmd, Default::default()).await?;
        if !without.is_empty() {
            let without = format!("it goes on without {}, which it had been lent and are not kept", without.join(", "));
            let note = &mut started.get_mut().note;
            *note =
                [std::mem::take(note), without].into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>().join("; ");
        }
        Ok(started)
    }

    async fn send(&self, r: Request<SendRequest>) -> Answer<SendResponse> {
        let r = r.into_inner();
        if r.when() == When::Interrupt && !r.attachments.is_empty() {
            return Err(unsupported("attachments", "a prompt after an interrupt goes without attachments"));
        }
        let id = self.command_id("Send", &r.request_id);
        if !self.commands.asked().knows(&id) {
            self.living(&r.session).await?;
        }
        let queue = r.when() == When::Queued;
        let attachment = |a: Attachment| node::Attachment { name: a.name, data: a.data };
        let action = match r.when() {
            When::Interrupt => Action::Interrupt(node::Interrupt { then_prompt: Some(r.text) }),
            _ => {
                let attachments = r.attachments.into_iter().map(attachment).collect();
                Action::Prompt(node::Prompt { text: r.text, queue, attachments })
            }
        };
        let (this, asked) = (self.clone(), id.clone());
        let done = tokio::spawn(async move { this.act(asked, &r.session, action).await });
        let result = done.await.map_err(|e| Status::internal(e.to_string()))??;
        let cursor = Some(self.commands.asked().place(&id).unwrap_or_default());
        Ok(Response::new(SendResponse { queued: result.queued, note: result.note, cursor }))
    }

    async fn unqueue(&self, r: Request<UnqueueRequest>) -> Answer<UnqueueResponse> {
        let r = r.into_inner();
        self.living(&r.session).await?;
        let unqueue = Action::Unqueue(node::Unqueue { queued_id: r.queued, send: r.send });
        let result = self.do_once(&r.session, unqueue).await?;
        Ok(Response::new(UnqueueResponse { was_gone: result.gone }))
    }

    async fn interrupt(&self, r: Request<InterruptRequest>) -> Answer<InterruptResponse> {
        let id = r.into_inner().session;
        self.living(&id).await?;
        self.do_once(&id, Action::Interrupt(node::Interrupt { then_prompt: None })).await?;
        Ok(Response::new(InterruptResponse {}))
    }

    async fn kill(&self, r: Request<KillRequest>) -> Answer<KillResponse> {
        let id = r.into_inner().session;
        if self.known(&id).await?.ended_ms.is_some() {
            return Ok(Response::new(KillResponse { was_over: true }));
        }
        let result = self.do_once(&id, Action::Kill(node::Kill {})).await?;
        Ok(Response::new(KillResponse { was_over: result.gone }))
    }

    async fn set_model(&self, r: Request<SetModelRequest>) -> Answer<SetModelResponse> {
        let r = r.into_inner();
        self.living(&r.session).await?;
        let set = Action::SetModel(node::SetModel { model: r.model, effort: r.effort });
        let result = self.do_once(&r.session, set).await?;
        Ok(Response::new(SetModelResponse { note: result.note }))
    }

    async fn set_mode(&self, r: Request<SetModeRequest>) -> Answer<SetModeResponse> {
        let r = r.into_inner();
        let s = self.living(&r.session).await?;
        // As much as allowing it tools, which policies decide.
        let kept = self.kept_mode(&s.harness, &s.permission_mode);
        if !kept.is_empty() && kept != r.mode {
            return Err(away(format!("whether a session may leave the mode {kept} is its to decide")));
        }
        let result =
            self.do_once(&r.session, Action::SetPermissionMode(node::SetPermissionMode { mode: r.mode })).await?;
        Ok(Response::new(SetModeResponse { note: result.note }))
    }

    async fn set_account(&self, r: Request<SetAccountRequest>) -> Answer<SetAccountResponse> {
        let r = r.into_inner();
        let s = self.known(&r.session).await?;
        self.runs_here(&r.account)?;
        if s.ended_ms.is_none() && !s.account.is_empty() {
            let why = "a session that runs cannot be moved to its machine's own login: end it and resume it so";
            return Err(unsupported("account", why));
        }
        if s.ended_ms.is_some() {
            return Err(away("name the account as you resume the session"));
        }
        Ok(Response::new(SetAccountResponse { at_resume: false }))
    }

    async fn task_output(&self, r: Request<TaskOutputRequest>) -> Answer<TaskOutputResponse> {
        let r = r.into_inner();
        self.known(&r.session).await?;
        let read = Action::TaskOutput(node::TaskOutput { task_id: r.task, from: r.from });
        let CommandResult { output, truncated, next, anew, .. } = self.do_once(&r.session, read).await?;
        Ok(Response::new(TaskOutputResponse { output, truncated, next, anew }))
    }

    async fn tasks(&self, r: Request<TasksRequest>) -> Answer<TasksResponse> {
        let s = self.known(&r.into_inner().session).await?;
        let looked = self.parts.sessions.look_at_tasks(&s.harness_session).await;
        let with = |t: Task| match looked.iter().find(|l| l.id == t.id) {
            Some(l) => {
                let (last_line, first_error) = (l.last_line.clone(), l.first_error.clone());
                Task { exit_code: t.exit_code.or(l.exit_code), wrote_ms: l.wrote_ms, last_line, first_error, ..t }
            }
            None => t,
        };
        Ok(Response::new(TasksResponse { tasks: s.background_tasks.into_iter().map(|t| with(task(t))).collect() }))
    }

    async fn commands(&self, r: Request<CommandsRequest>) -> Answer<CommandsResponse> {
        let session = r.into_inner().session;
        self.known(&session).await?;
        let said = self.do_once(&session, Action::ListCommands(node::ListCommands {})).await;
        Ok(Response::new(commands::told(said.map(|r| r.commands))?))
    }

    async fn stop_task(&self, r: Request<StopTaskRequest>) -> Answer<StopTaskResponse> {
        let r = r.into_inner();
        self.living(&r.session).await?;
        let result = self.do_once(&r.session, Action::StopTask(node::StopTask { task_id: r.task })).await?;
        Ok(Response::new(StopTaskResponse { note: result.note }))
    }

    async fn get(&self, r: Request<GetRequest>) -> Answer<GetResponse> {
        let id = r.into_inner().session;
        let s = self.known(&id).await?;
        let waits = self.parts.pending.holds(&s.harness_session).await;
        let (pid, transcript) = (s.pid, s.transcript_path.clone());
        let session = Some(self.told(s, waits));
        Ok(Response::new(GetResponse { session, pid, transcript, held: None, lineage: None }))
    }

    async fn list(&self, r: Request<ListRequest>) -> Answer<ListResponse> {
        let r = r.into_inner();
        let filter = r.filter.unwrap_or_default();
        self.can_judge(&filter)?;
        let limit = if r.limit > 0 { r.limit.min(200) } else { 50 } as usize;
        let mut all: Vec<Session> = self.sessions().await;
        all.retain(|s| self.keeps(&filter, s));
        // As the hub's own pages go, so that one of its is a place here too.
        if !r.page.is_empty() {
            let bad = || Status::invalid_argument("not a page of this list");
            let (started_ms, id) = r.page.split_once('.').ok_or_else(bad)?;
            let from = (started_ms.parse::<i64>().map_err(|_| bad())?, id);
            all.retain(|s| (s.started_ms, s.id.as_str()) < from);
        }
        let more = all.len() > limit;
        all.truncate(limit);
        let next = all.last().filter(|_| more).map(|s| format!("{}.{}", s.started_ms, s.id)).unwrap_or_default();
        let found = |session| Found { session: Some(session), ..Default::default() };
        Ok(Response::new(ListResponse { found: all.into_iter().map(found).collect(), next }))
    }

    type EventsStream = Stream_<Event>;
    async fn events(&self, r: Request<EventsRequest>) -> Answer<Self::EventsStream> {
        self.stream(r.into_inner()).await
    }

    async fn wait(&self, r: Request<WaitRequest>) -> Answer<WaitResponse> {
        self.first_end(r.into_inner()).await
    }

    async fn set_labels(&self, _: Request<SetLabelsRequest>) -> Answer<SetLabelsResponse> {
        Err(away("labels are its own"))
    }

    async fn count(&self, _: Request<CountRequest>) -> Answer<CountResponse> {
        Err(away("it counts them"))
    }

    async fn delete(&self, _: Request<DeleteRequest>) -> Answer<DeleteResponse> {
        Err(away("a session is deleted from its record"))
    }

    async fn get_draft(&self, _: Request<GetDraftRequest>) -> Answer<Draft> {
        Err(away("drafts are its own"))
    }

    async fn set_draft(&self, _: Request<SetDraftRequest>) -> Answer<Draft> {
        Err(away("drafts are its own"))
    }

    async fn ask(&self, _: Request<AskRequest>) -> Answer<AskResponse> {
        Err(away("an app's question is put to people through it"))
    }
}

impl Local {
    /// The mode that a session is gone on with in, as the hub has it (`goes_on_in` there).
    fn goes_on_in(&self, harness: &str, mode: &str) -> String {
        match self.parts.sessions.harness_known(harness) {
            Some(h) if !h.usual_mode().is_empty() => {
                h.start_of(if mode.is_empty() { h.usual_mode() } else { mode }).to_string()
            }
            _ => self.kept_mode(harness, mode),
        }
    }

    /// The mode that a session is kept in, as the hub has it (`kept_mode` there): one it was started in that nothing
    /// switches to.
    fn kept_mode(&self, harness: &str, mode: &str) -> String {
        let Some(harness) = self.parts.sessions.harness_known(harness) else { return String::new() };
        let switched_to = harness.caps(From::Spawned).modes;
        let kept = harness.starts_in().contains(&mode) && !switched_to.iter().any(|m| m == mode);
        if kept { mode.into() } else { String::new() }
    }
}
