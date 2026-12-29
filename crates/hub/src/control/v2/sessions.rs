use std::collections::HashMap;
use std::time::Duration;

use saarthi_harness::{named, wire};
use saarthi_proto::commands;
use saarthi_proto::control::v1::{self, ForkRequest};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v1::{BackgroundTask, Launch, SessionStatus};
use saarthi_proto::event::v2::{Caps, Ended, Event, Reason, Turn, fact::Body};
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::{CommandResult, ListCommands, command::Action};
use saarthi_proto::prost::Message;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio_stream::StreamExt;
use tonic::{Code, Request, Response, Status};

use super::watch::again;
use super::{called, done, internal, unsupported};
use crate::authz::{Res, account_context};
use crate::control::events::{After, Span, Waited};
use crate::control::requests::by_launcher;
use crate::control::{Asked, Attempt, Begin, Begun, Beside, Came, Hash, Onward, Outgoing, Stream_, leaves, runs_in};
use crate::db::{Asker, Filter as Kept, Known};
use crate::labels::{Layers, Setter as SetBy};
use crate::line::as_bound;
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// How long a call may take that is not said to wait: under the 20 s that a client is promised.
const ANSWERS_IN: Duration = Duration::from_secs(18);

/// How long the turn of a prompt that was just taken may be on its way.
const TURN_COMES: Duration = Duration::from_millis(1500);

/// How long a call waits that says so.
fn waits(timeout_s: Option<u32>) -> Duration {
    Duration::from_secs(timeout_s.unwrap_or(300).min(3600).into())
}

fn cursor((seq, reading): (u64, u32)) -> Option<Cursor> {
    Some(Cursor { seq, reading, ..Default::default() })
}

fn state(k: &Known, asked: Option<Asker>) -> State {
    state_of(&k.session, asked)
}

pub(crate) fn state_of(s: &saarthi_proto::event::v1::Session, asked: Option<Asker>) -> State {
    match s.status() {
        _ if s.ended_ms.is_some() => State::Ended,
        _ if asked.is_some() || s.at_dialog => State::Waiting,
        SessionStatus::Busy => State::Busy,
        SessionStatus::Idle => State::Idle,
        SessionStatus::Unspecified => State::Unspecified,
    }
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

/// A task with what its machine saw of it in its file.
fn with(t: Task, looked: &[Task]) -> Task {
    let Some(l) = looked.iter().find(|l| l.id == t.id) else { return t };
    let line = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect();
    let (last_line, first_error) = (line(&l.last_line), line(&l.first_error));
    Task { exit_code: t.exit_code.or(l.exit_code), wrote_ms: l.wrote_ms, last_line, first_error, ..t }
}

impl Hub {
    fn labels_for(&self, client: &Who, all: &Layers) -> HashMap<String, Label> {
        let label = |(key, value, set): (&str, &str, &SetBy)| {
            let (kind, by) = self.set_by(client, set);
            (key.to_string(), Label { value: value.into(), set: kind.into(), by })
        };
        all.told().map(label).collect()
    }

    /// What `client` would not be refused now of a session: the policies allow it, its harness can, and it is in a
    /// state for it.
    fn can(&self, client: &Who, k: &Known, caps: &Caps, state: State, asked: Option<Asker>) -> Vec<i32> {
        let s = &k.session;
        let lives = state != State::Ended;
        let allows =
            |action, context| self.authz.allows(client, action, Res::Session { node: &s.node_id, id: &s.id }, context);
        let yes = |action| allows(action, json!({}));
        // One with nothing but an app's question open does nothing.
        let works = lives && (s.status() == SessionStatus::Busy || s.at_dialog || asked == Some(Asker::Agent));
        // What the machine's own login runs, or a session begun by hand, holds its account for as long as it lives.
        let moves = !lives || (s.launch() != Launch::Bare && !s.account.is_empty());
        // One that was lost before the hub heard of it has nothing to go on with (`Hub::lost`).
        let held = !s.harness_session.is_empty();
        let frees = || !leaves(s, "") || self.authz.allows(client, "AllowTools", Res::Node(&s.node_id), json!({}));
        let acts = [
            (Act::Read, yes("StreamSession")),
            (Act::Send, lives && yes("Prompt")),
            (Act::Interrupt, works && caps.interrupt && yes("Interrupt")),
            (Act::Kill, lives && yes("Kill")),
            (Act::Resume, !lives && held && caps.resume && allows("Resume", account_context(&s.account))),
            (Act::Fork, held && caps.fork && allows("Resume", account_context(&s.account))),
            (Act::SetModel, lives && caps.models && yes("SetModel")),
            (Act::SetMode, lives && !caps.modes.is_empty() && yes("SetPermissionMode") && frees()),
            (Act::SetAccount, moves && allows("SwitchAccount", account_context(&s.account))),
            (Act::StopTask, lives && s.background_tasks.iter().any(|t| t.status == "running") && yes("StopTask")),
            (Act::SetLabels, yes("SetLabels")),
            (Act::Delete, !lives && yes("DeleteSession")),
            (Act::Ask, lives && self.asks_on(client, s) && yes("Ask")),
        ];
        acts.into_iter().filter(|(_, may)| *may).map(|(act, _)| act.into()).collect()
    }

    /// A session as `client` is told of it; `asked` by whom, when a request of its is open.
    pub(super) fn session_for(&self, client: &Who, k: Known, asked: Option<Asker>) -> Session {
        let state = state(&k, asked);
        let origin = wire::origin(k.session.launch());
        let caps = k.session.caps.clone().or_else(|| Some(wire::caps(&named(&k.session.harness)?.caps(origin))));
        let can = self.can(client, &k, &caps.clone().unwrap_or_default(), state, asked);
        let person = self.authz.whose(&k.session);
        // What stands above a session is not its own to know.
        let first = match client {
            Who::Session { .. } => k.session.launched_by.clone(),
            _ => self.authz.first_of(&k.session),
        };
        let starter = k.starter.filter(|s| self.sees(client, s)).map(|s| match s.title.is_empty() {
            true => s.cwd.rsplit('/').next().unwrap_or_default().to_string(),
            false => s.title,
        });
        let labels = self.labels_for(client, &k.sources);
        let s = k.session;
        let usual_mode = named(&s.harness).map_or("", |h| h.usual_mode());
        let waits = self.quotas.waits(&s.id);
        // A request that the hub itself holds is not the model's to answer yet.
        let unanswered = k.unanswered.filter(|_| state == State::Busy && waits.is_none());
        Session {
            waits: waits.map(|w| session::Turns { quota: w.quota, account: w.account, since_ms: w.since_ms }),
            state: state.into(),
            can,
            caps,
            origin: match s.launch() {
                Launch::Bare => Origin::Bare,
                Launch::Wrapper => Origin::Wrapped,
                Launch::Spawned => Origin::Spawned,
                Launch::Unspecified => Origin::Unspecified,
            }
            .into(),
            id: s.id,
            node: s.node_id,
            harness: s.harness,
            harness_session: s.harness_session,
            cwd: s.cwd,
            branch: s.git_branch,
            remote: k.remote,
            started_ms: s.started_ms,
            ended_ms: s.ended_ms.unwrap_or_default(),
            title: s.title,
            first_prompt: k.first_prompt,
            last_reply: s.last_reply,
            last_turn: k.last_turn,
            account: called(s.account),
            model: k.model,
            effort: k.effort,
            // Of one that was begun before 0.32 nobody said that it is in the usual one.
            mode: match s.permission_mode {
                none if none.is_empty() => usual_mode.into(),
                mode => mode,
            },
            profile: if s.profile.is_empty() { HOST.into() } else { s.profile },
            bounds: Some(k.held.bounds).filter(|b| *b != Bounds::default()),
            launched_by: s.launched_by,
            launcher_title: starter.unwrap_or_default(),
            launched_first: first,
            person,
            parent: s.parent_id,
            labels,
            tasks: s.background_tasks.into_iter().map(task).collect(),
            suggestion: s.prompt_suggestion,
            agents: s.agents,
            // Gone on with at a terminal, its person was asked there.
            unanswered,
            unfollowed: k.unfollowed.filter(|u| origin == saarthi_harness::Origin::Spawned && !u.folder.is_empty()),
        }
    }

    /// The sessions with a request open.
    pub(super) async fn asking(&self) -> Result<HashMap<String, Asker>, Status> {
        self.db.asking().await.map_err(internal)
    }

    /// A session by its id alone, if `client` may see it: of another it is not told that it is there.
    pub(crate) async fn found(&self, client: &Who, id: &str) -> Result<Known, Status> {
        let found = self.db.sessions_of(&[id.to_string()]).await.map_err(internal)?.pop();
        let found = found.filter(|k| self.sees(client, &k.session));
        found.ok_or_else(|| Status::not_found("no such session"))
    }

    /// One that has not ended.
    async fn living(&self, client: &Who, id: &str) -> Result<Known, Status> {
        let found = self.found(client, id).await?;
        match found.session.ended_ms {
            None => Ok(found),
            Some(_) => {
                let ended = Why::State(WrongState { is: State::Ended.into() });
                Err(fail("the session has ended: resume it", ended))
            }
        }
    }

    /// Where a session stands before it is prompted: after the turn that is over, or that `breaks` ends, whether that
    /// has been said yet or not; or before the one at work, which takes the prompt.
    async fn before_a_prompt(&self, k: &Known, breaks: bool) -> Result<Cursor, Status> {
        let (id, works) = (&k.session.id, k.session.status() == SessionStatus::Busy);
        // Prompted a moment ago, its turn may not be known yet. One that works with no turn at all is waited for no
        // longer: its agents do.
        let until = tokio::time::Instant::now() + TURN_COMES;
        while works
            && breaks
            && !self.db.in_a_turn(id, 0).await.map_err(internal)?
            && tokio::time::Instant::now() < until
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.db.cursor(id, works && !breaks).await.map_err(internal)
    }

    /// The place after the turn that ran, or was just to begin, when a prompt came that had to wait for it. `over` is where
    /// the session stood before: what runs is the first turn since. A command has none until it is over.
    async fn after_what_runs(&self, id: &str, over: Cursor) -> Result<Cursor, Status> {
        let until = tokio::time::Instant::now() + TURN_COMES;
        loop {
            match self.db.turn_after(id, &over.turn).await.map_err(internal)? {
                Some(turn) => return Ok(Cursor { turn, ..over }),
                None if tokio::time::Instant::now() >= until => return Ok(over),
                None => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }

    /// From where a wait with this cursor goes.
    async fn after(&self, id: &str, c: &Cursor) -> Result<After, Status> {
        let none = || Status::not_found("no such place");
        if !c.turn.is_empty() {
            let known = self.db.has_turn(id, &c.turn).await.map_err(internal)?;
            return if known { Ok(After { seq: c.seq, turn: c.turn.clone() }) } else { Err(none()) };
        }
        Ok(After { seq: self.seq_of(id, c).await?.ok_or_else(none)?, ..Default::default() })
    }

    /// Where a cursor is among the hub's events; none for one of a node's that the hub does not have.
    async fn seq_of(&self, id: &str, c: &Cursor) -> Result<Option<u64>, Status> {
        if c.seq > 0 || c.record.is_empty() {
            return Ok(Some(c.seq));
        }
        self.db.seq_of_record(id, &c.record).await.map_err(internal)
    }

    /// Lets whoever watches hear that a session was prompted before its prompt is answered for.
    async fn told(&self, prompted: bool) {
        if prompted {
            self.live.heard().await;
        }
    }

    /// A start as a session may make it: as it is itself where nothing else is said, and its own bounds in any case. What is
    /// said otherwise is for the policies to refuse. Its account is known to it by name alone.
    async fn like_itself(&self, client: &Who, r: &mut StartRequest) -> Result<Option<Own>, Status> {
        let Who::Session { id, .. } = client else { return Ok(None) };
        let k = self.found(client, id).await?;
        let (own, bounds) = (k.session, k.held.bounds);
        // It is in the quotas that this one is in, by the labels that they go by. A fork has those of what it is made from.
        let from = match &r.from {
            Some(from) => self.found(client, &from.session).await?.session.labels,
            None => own.labels.clone(),
        };
        for key in self.quotas.labels() {
            match (r.labels.get(&key), from.get(&key)) {
                (None, Some(its)) => drop(r.labels.insert(key, its.clone())),
                (None, None) => {}
                (said, its) => self.may_label(client, &key, its, said)?,
            }
        }
        let harness = if r.harness.is_empty() { &own.harness } else { &r.harness };
        if *harness != own.harness {
            return Err(Status::permission_denied("a session starts another in the harness that it runs in itself"));
        }
        r.harness = own.harness.clone();
        own_account(client, &own.account, &mut r.account);
        if r.mode.is_empty() {
            r.mode = runs_in(&own).to_string();
        }
        if r.profile.is_empty() {
            r.profile = if own.profile.is_empty() { HOST.into() } else { own.profile };
        }
        Ok(Some(Own { account: own.account, bounds }))
    }

    async fn start_new(&self, client: &Who, by: &Attempt, mut r: StartRequest) -> Result<Begun, Status> {
        let own = self.like_itself(client, &mut r).await?;
        let account = self.account_picked(client, r.account)?;
        let (account, was) = match own {
            Some(own) => (account.or(Some(own.account)), own.bounds),
            None => (account, Bounds::default()),
        };
        if let Who::Session { .. } = client {
            r.bounds = Some(as_bound(&was, r.bounds));
        }
        let begin = Begin {
            node: self.node_called(client, &r.node).await?,
            cwd: r.cwd,
            create: r.create,
            prompt: r.prompt,
            model: r.model,
            profile: if r.profile == HOST { String::new() } else { r.profile },
            account,
            harness: r.harness,
            was,
            beside: Beside { labels: r.labels, mode: r.mode, bounds: r.bounds, extras: r.extras },
        };
        let unpicked = begin.account.is_none().then(|| begin.node.clone());
        let mut begun = self.begin(client, by, begin).await?;
        if let (Some(node), Who::Client { .. }) = (unpicked, client)
            && begun.result.ok
            && begun.result.note.is_empty()
        {
            begun.result.note = self.shared_and_not_used(client, &node).await?;
        }
        Ok(begun)
    }

    /// What somebody hears whose session began on the machine's own login, as nothing else is usual there, while all the
    /// accounts that they have here are shared with them: whoever shared one may think that it is used.
    async fn shared_and_not_used(&self, client: &Who, node: &str) -> Result<String, Status> {
        let node = self.db.node(node).await.map_err(internal)?.filter(|n| n.default_account.is_empty());
        let (Some(node), person) = (node, client.person()) else { return Ok(String::new()) };
        let all = self.db.accounts(&self.accounts.names()).await.map_err(internal)?;
        let shared: Vec<_> = all.iter().filter(|a| a.shared_with.iter().any(|p| p == person)).collect();
        if all.iter().any(|a| a.person == person) || shared.is_empty() {
            return Ok(String::new());
        }
        let names = shared.iter().map(|a| format!("{}'s {}", a.person, a.name)).collect::<Vec<_>>().join(", ");
        Ok(format!(
            "this runs on {}'s own login. Shared with you: {names}. Pick it, or make it the machine's usual one",
            node.name
        ))
    }

    async fn start_from(&self, client: &Who, by: &Attempt, from: From, mut r: StartRequest) -> Result<Begun, Status> {
        let own = self.like_itself(client, &mut r).await?;
        let Known { session: parent, held, .. } = self.found(client, &from.session).await?;
        let mut account = self.account_picked(client, r.account)?;
        if let Some(own) = own {
            account = account.or(Some(own.account));
            r.bounds = Some(as_bound(&held.bounds, r.bounds));
        }
        if !r.harness.is_empty() && r.harness != parent.harness {
            return Err(unsupported("harness", "a fork goes on in the harness of the session it is made from"));
        }
        let fork = ForkRequest {
            to_node_id: if r.node.is_empty() {
                parent.node_id.clone()
            } else {
                self.node_called(client, &r.node).await?
            },
            node_id: parent.node_id,
            session_id: from.session,
            cwd: if r.cwd.is_empty() { parent.cwd } else { r.cwd },
            create: r.create,
            prompt: r.prompt,
            model: r.model,
            claude_token: account,
            profile: match r.profile.as_str() {
                "" => None,
                HOST => Some(String::new()),
                _ => Some(r.profile),
            },
            at: Some(from.at).filter(|at| !at.is_empty()),
            skip_memory: from.skip_memory,
        };
        let beside = Beside { labels: r.labels, mode: r.mode, bounds: r.bounds, extras: r.extras };
        self.fork_session(client, by, fork, beside, None).await
    }
}

/// What a session has itself and gives the ones that it starts.
struct Own {
    account: String,
    bounds: Bounds,
}

/// Takes out of what a session asks for the account that this one has already. Any other is not there for it.
fn own_account(client: &Who, own: &str, asked: &mut String) {
    if matches!(client, Who::Session { .. }) && *asked == called(own.into()) {
        asked.clear();
    }
}

/// What is asked for, to tell another thing under the same id. `rest` is what of it lies in maps, whose order on the wire is
/// another each time.
fn hash(ask: &impl Message, rest: serde_json::Value) -> Hash {
    let ask = ask.encode_to_vec();
    Sha256::new()
        .chain_update(ask.len().to_be_bytes())
        .chain_update(ask)
        .chain_update(rest.to_string())
        .finalize()
        .into()
}

/// What a session is lent, by its names alone: a script that is begun again may have a new token to lend, and nothing is
/// kept by which one that is short could be guessed.
fn lent(extras: &Option<Extras>) -> serde_json::Value {
    fn names<T>(of: Option<&HashMap<String, T>>) -> Vec<&String> {
        let mut all: Vec<_> = of.into_iter().flat_map(HashMap::keys).collect();
        all.sort();
        all
    }
    json!([names(extras.as_ref().map(|e| &e.env)), names(extras.as_ref().map(|e| &e.mcp_servers))])
}

/// The machine itself, as a profile.
const HOST: &str = "host";

/// The answer to a start of the session called so.
fn started(session: &str, b: Begun) -> Result<Started, Status> {
    let result = done(Ok(b.result))?;
    Ok(Started {
        session: if b.id.is_empty() { session.into() } else { b.id },
        starting: false,
        note: result.note,
        memory_added: result.memory_added,
        memory_kept: result.memory_kept,
        cursor: Some(b.cursor),
    })
}

fn or_starting(came: Came<Started>, session: Option<String>) -> Response<Started> {
    Response::new(match came {
        Came::To(started) => started,
        Came::Not(new) => Started { session: session.unwrap_or(new), starting: true, ..Default::default() },
    })
}

#[tonic::async_trait]
impl sessions_server::Sessions for Hub {
    async fn start(&self, request: Request<StartRequest>) -> Result<Response<Started>, Status> {
        let client = self.client(&request)?;
        let mut r = request.into_inner();
        let (hub, who) = (self.clone(), client.clone());
        let id = std::mem::take(&mut r.request_id);
        let mut labels: Vec<_> = r.labels.iter().collect();
        labels.sort();
        let same = StartRequest { labels: Default::default(), extras: None, ..r.clone() };
        let what = hash(&same, json!([labels, lent(&r.extras)]));
        let act = |by: Attempt| async move {
            let prompted = !r.prompt.is_empty();
            let begun = match r.from.clone() {
                None => hub.start_new(&who, &by, r).await,
                Some(from) => hub.start_from(&who, &by, from, r).await,
            };
            let begun = begun.and_then(|begun| started("", begun));
            match begun {
                Ok(_) => hub.told(prompted).await,
                Err(_) => hub.never_was(&by).await,
            }
            begun
        };
        Ok(or_starting(self.once(&client, "Start", &id, what, ANSWERS_IN, act).await?, None))
    }

    async fn resume(&self, request: Request<ResumeRequest>) -> Result<Response<Started>, Status> {
        let client = self.client(&request)?;
        let mut r = request.into_inner();
        let (hub, who, session) = (self.clone(), client.clone(), r.session.clone());
        let id = std::mem::take(&mut r.request_id);
        let what = hash(&ResumeRequest { extras: None, ..r.clone() }, lent(&r.extras));
        let act = |by: Attempt| async move {
            let it = hub.found(&who, &r.session).await?.session;
            let prompted = !r.prompt.is_empty();
            own_account(&who, &it.account, &mut r.account);
            let on = Onward {
                node: it.node_id,
                session: r.session.clone(),
                prompt: r.prompt,
                model: r.model,
                account: hub.account_picked(&who, r.account)?,
                extras: r.extras,
            };
            let begun = hub.resume_session(&who, &by, on).await.and_then(|begun| started(&r.session, begun));
            match begun {
                Ok(_) => hub.told(prompted).await,
                Err(_) => hub.never_was(&by).await,
            }
            begun
        };
        Ok(or_starting(self.once(&client, "Resume", &id, what, ANSWERS_IN, act).await?, Some(session)))
    }

    async fn send(&self, request: Request<SendRequest>) -> Result<Response<SendResponse>, Status> {
        let client = self.client(&request)?;
        let mut r = request.into_inner();
        if r.when() == When::Interrupt && !r.attachments.is_empty() {
            return Err(unsupported("attachments", "a prompt after an interrupt goes without attachments"));
        }
        let (hub, who) = (self.clone(), client.clone());
        let id = std::mem::take(&mut r.request_id);
        let what = hash(&r, json!(null));
        let act = |by: Attempt| async move {
            let k = hub.living(&who, &r.session).await?;
            let cursor = hub.place(&by, hub.before_a_prompt(&k, r.when() == When::Interrupt).await?).await?;
            let over = hub.db.cursor(&r.session, true).await.map_err(internal)?;
            let (node, id, asks) = (&k.session.node_id, &r.session, r.when() == When::Queued);
            let result = if r.when() == When::Interrupt {
                hub.interrupt_session(&who, node, id, &by, Some(r.text)).await
            } else {
                let attachment = |a: Attachment| saarthi_proto::node::v2::Attachment { name: a.name, data: a.data };
                let attachments = r.attachments.into_iter().map(attachment).collect();
                hub.send_prompt(&who, node, id, &by, Outgoing { text: r.text, queue: asks, attachments }).await
            };
            let result = done(result)?;
            // It waits for the end of what runs, though nobody asked for that: a wait for it is for what comes after.
            let later = !asks && !result.queued.is_empty() && !by.again;
            let cursor = match later {
                true => hub.place(&by, hub.after_what_runs(&r.session, over).await?).await?,
                false => cursor,
            };
            hub.told(result.queued.is_empty()).await;
            Ok(SendResponse { queued: result.queued, note: result.note, cursor: Some(cursor) })
        };
        match self.once(&client, "Send", &id, what, ANSWERS_IN, act).await? {
            Came::To(sent) => Ok(Response::new(sent)),
            Came::Not(_) => Err(fail("the machine did not answer in time", Why::Unsure(Unsure {}))),
        }
    }

    async fn unqueue(&self, request: Request<UnqueueRequest>) -> Result<Response<UnqueueResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.living(&client, &r.session).await?.session.node_id;
        let result = done(self.unqueue_prompt(&client, &node, &r.session, r.queued, r.send).await)?;
        Ok(Response::new(UnqueueResponse { was_gone: result.gone }))
    }

    async fn interrupt(&self, request: Request<InterruptRequest>) -> Result<Response<InterruptResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let node = self.living(&client, &id).await?.session.node_id;
        done(self.interrupt_session(&client, &node, &id, &Attempt::new(), None).await)?;
        Ok(Response::new(InterruptResponse {}))
    }

    async fn kill(&self, request: Request<KillRequest>) -> Result<Response<KillResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let session = self.found(&client, &id).await?.session;
        if session.ended_ms.is_some() {
            self.may_session(&client, "Kill", &session.node_id, &id, json!({})).await?;
            return Ok(Response::new(KillResponse { was_over: true }));
        }
        let result = done(self.kill_session(&client, &session.node_id, &id).await)?;
        Ok(Response::new(KillResponse { was_over: result.gone }))
    }

    async fn set_model(&self, request: Request<SetModelRequest>) -> Result<Response<SetModelResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.living(&client, &r.session).await?.session.node_id;
        let result = done(self.set_session_model(&client, &node, &r.session, r.model, r.effort).await)?;
        Ok(Response::new(SetModelResponse { note: result.note }))
    }

    async fn set_mode(&self, request: Request<SetModeRequest>) -> Result<Response<SetModeResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.living(&client, &r.session).await?.session.node_id;
        let result = done(self.set_session_mode(&client, &node, &r.session, r.mode).await)?;
        Ok(Response::new(SetModeResponse { note: result.note }))
    }

    async fn set_account(&self, request: Request<SetAccountRequest>) -> Result<Response<SetAccountResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let session = self.found(&client, &r.session).await?.session;
        let account = self
            .account_picked(&client, r.account)?
            .ok_or_else(|| Status::invalid_argument("name an account, or `local`"))?;
        done(self.move_session(&client, &session.node_id, &r.session, &account).await)?;
        Ok(Response::new(SetAccountResponse { at_resume: session.ended_ms.is_some() }))
    }

    async fn task_output(&self, request: Request<TaskOutputRequest>) -> Result<Response<TaskOutputResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.found(&client, &r.session).await?.session.node_id;
        let read = done(self.read_task(&client, &node, &r.session, r.task, r.from).await)?;
        let CommandResult { output, truncated, next, anew, .. } = read;
        Ok(Response::new(TaskOutputResponse { output, truncated, next, anew }))
    }

    async fn tasks(&self, request: Request<TasksRequest>) -> Result<Response<TasksResponse>, Status> {
        let client = self.client(&request)?;
        let s = self.found(&client, &request.into_inner().session).await?.session;
        let looked = done(self.look_at_tasks(&client, &s.node_id, &s.id).await)?.tasks;
        Ok(Response::new(TasksResponse {
            tasks: s.background_tasks.into_iter().map(|t| with(task(t), &looked)).collect(),
        }))
    }

    async fn commands(&self, request: Request<CommandsRequest>) -> Result<Response<CommandsResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let s = self.found(&client, &id).await?.session;
        self.may_session(&client, "ViewSession", &s.node_id, &id, json!({})).await?;
        if s.ended_ms.is_some() {
            return Ok(Response::new(commands::unlisted("the session has ended: resume it")));
        }
        let said = done(self.ask(&s.node_id, &id, Action::ListCommands(ListCommands {})).await);
        Ok(Response::new(commands::told(said.map(|r| r.commands))?))
    }

    async fn stop_task(&self, request: Request<StopTaskRequest>) -> Result<Response<StopTaskResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.living(&client, &r.session).await?.session.node_id;
        let result = done(self.end_task(&client, &node, &r.session, r.task).await)?;
        Ok(Response::new(StopTaskResponse { note: result.note }))
    }

    async fn get(&self, request: Request<GetRequest>) -> Result<Response<GetResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let k = self.found(&client, &id).await?;
        self.may_session(&client, "ViewSession", &k.session.node_id, &id, json!({})).await?;
        let about: v1::SessionAboutResponse = self.about(&client, &k.session.node_id, &id).await?;
        let (pid, transcript) = (k.session.pid, k.session.transcript_path.clone());
        let lineage = match about.lineage {
            Some(l) => {
                let reading = self.db.reading(&l.parent_id).await.map_err(internal)?;
                Some(Lineage { parent: l.parent_id, node: l.node_id, at: cursor((l.seq, reading)) })
            }
            None => None,
        };
        let asked = self.asking().await?.get(&id).copied();
        Ok(Response::new(GetResponse {
            session: Some(self.session_for(&client, k, asked)),
            pid,
            transcript,
            held: Some(Held {
                events: about.events,
                bytes: about.bytes,
                lines: about.transcript_lines,
                first_ms: about.first_ms,
                last_ms: about.last_ms,
            }),
            lineage,
        }))
    }

    async fn list(&self, request: Request<ListRequest>) -> Result<Response<ListResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let limit = if r.limit > 0 { r.limit.min(200) } else { 50 };
        let (filter, text): (Kept, String) = self.listed_by(&client, r.filter).await?;
        let bad = || Status::invalid_argument("not a page of this list");
        let asking = self.asking().await?;
        // One more than the page has, which says whether there are more. What the caller may not see is as if it were
        // not there: counted, it would tell of itself.
        let most = limit as usize + 1;
        let mut found = Vec::new();
        let mut next = None;
        if text.trim().is_empty() {
            let mut after = match r.page.split_once('.') {
                None if r.page.is_empty() => None,
                None => return Err(bad()),
                Some((started_ms, id)) => Some((started_ms.parse().map_err(|_| bad())?, id.to_string())),
            };
            let of = |k: &Known| (k.session.started_ms, k.session.id.clone());
            while found.len() < most {
                let at_once = most.max(50) as u32;
                let after_ = after.as_ref().map(|(ms, id)| (*ms, id.as_str()));
                let page = self.db.page(&filter, after_, at_once).await.map_err(internal)?;
                let over = page.len() < at_once as usize;
                after = page.last().map(of);
                let seen = page.into_iter().filter(|k| self.wants(&client, &filter, &k.session));
                found.extend(seen.map(|k| (k, String::new(), 0)));
                if over {
                    break;
                }
            }
            if found.len() >= most {
                found.truncate(limit as usize);
                next = found.last().map(|(k, ..)| of(k)).map(|(ms, id)| format!("{ms}.{id}"));
            }
        } else {
            // The best of all are found anew for each page, so a page may shift with what is said meanwhile.
            let from: usize = if r.page.is_empty() { 0 } else { r.page.parse().map_err(|_| bad())? };
            let there = match filter.remote.is_empty() {
                true => None,
                false => Some(self.db.sessions_in(&filter.remote).await.map_err(internal)?),
            };
            let keeps = |s: &saarthi_proto::event::v1::Session| {
                filter.matches(s)
                    && there.as_ref().is_none_or(|ids| ids.contains(&s.id))
                    && self.wants(&client, &filter, s)
            };
            let hits = self.db.search(&text, from.saturating_add(most), now_ms(), keeps).await.map_err(internal)?;
            let mut hits = hits.into_iter().skip(from).collect::<Vec<_>>();
            if hits.len() == most {
                hits.pop();
                next = Some((from + limit as usize).to_string());
            }
            let ids: Vec<String> = hits.iter().map(|h| h.session.id.clone()).collect();
            let known = self.db.sessions_of(&ids).await.map_err(internal)?;
            let mut known: HashMap<String, Known> = known.into_iter().map(|k| (k.session.id.clone(), k)).collect();
            found.extend(hits.into_iter().filter_map(|h| Some((known.remove(&h.session.id)?, h.snippet, h.seq))));
        }
        let mut all = Vec::with_capacity(found.len());
        for (mut k, snippet, seq) in found {
            let at = match seq {
                0 => None,
                seq => cursor((seq, self.db.reading(&k.session.id).await.map_err(internal)?)),
            };
            let (spent, asked) = (std::mem::take(&mut k.spent), asking.get(&k.session.id).copied());
            all.push(Found { session: Some(self.session_for(&client, k, asked)), spent, snippet, at });
        }
        Ok(Response::new(ListResponse { found: all, next: next.unwrap_or_default() }))
    }

    async fn count(&self, request: Request<CountRequest>) -> Result<Response<CountResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.counted(&client, r).await.map(Response::new)
    }

    type EventsStream = Stream_<Event>;

    async fn events(&self, request: Request<EventsRequest>) -> Result<Response<Self::EventsStream>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.found(&client, &r.session).await?.session.node_id;
        let after = r.after.unwrap_or_default();
        let from = Span {
            after: self.seq_of(&r.session, &after).await?.unwrap_or_default(),
            // One that a node gave says of no reading.
            reading: (after.seq > 0).then_some(after.reading),
            before: match &r.before {
                Some(c) => self.seq_of(&r.session, c).await?.ok_or_else(|| Status::not_found("no such place"))?,
                None => 0,
            },
            tail: r.tail,
            agent: r.agent,
            ends: !r.follow,
        };
        let by_record = Some(after.record).filter(|record| after.seq == 0 && !record.is_empty());
        let went_on = from.after;
        let events = Hub::events(self, &client, &node, &r.session, from).await?;
        let mut first = true;
        let named = |mut e: Event| {
            for f in &mut e.facts {
                if let Some(Body::Closed(c)) = &mut f.body {
                    *c = by_launcher(std::mem::take(c));
                }
            }
            e
        };
        Ok(Response::new(Box::pin(events.map(move |e| match e.map(named) {
            // The first is the hub's own, and says to a client that came from a node by what it went on.
            Ok(mut e) if std::mem::take(&mut first) => {
                if e.seq == went_on && went_on > 0 {
                    e.from_record = by_record.clone().unwrap_or_default();
                }
                Ok(e)
            }
            Err(e) if e.code() == Code::DataLoss => Err(again("it fell behind: go on from the last event")),
            e => e,
        }))))
    }

    async fn wait(&self, request: Request<WaitRequest>) -> Result<Response<WaitResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let session = self.found(&client, &r.session).await?.session;
        let timeout = waits(r.timeout_s);
        let after = match &r.after {
            Some(c) => Some(self.after(&r.session, c).await?),
            None => None,
        };
        let waited = self.await_end(&client, &session.node_id, &r.session, after, r.or_request, timeout);
        let (after, waited) = waited.await?;
        let reading = self.db.reading(&r.session).await.map_err(internal)?;
        let (seq, before) = (after.seq, after.turn);
        let still = Some(Cursor { seq, reading, turn: before.clone(), ..Default::default() });
        Ok(Response::new(match waited {
            Waited::For(t) => {
                let over = || Ended { reason: Reason::Ended.into(), ..Default::default() };
                let last = if t.turn.is_empty() { before } else { t.turn.clone() };
                let turn = Turn { id: t.turn, ended: Some(t.end.unwrap_or_else(over)) };
                WaitResponse {
                    what: Some(wait_response::What::Turn(turn)),
                    cursor: Some(Cursor { seq: t.seq, reading, turn: last, ..Default::default() }),
                    time_ms: t.time_ms,
                    agents: t.agents,
                }
            }
            Waited::Asked(p) => WaitResponse {
                time_ms: p.created_ms,
                what: Some(wait_response::What::Request(self.request_for(
                    &client,
                    &session.node_id,
                    &session.harness,
                    self.authz.whose(&session),
                    p.clone(),
                    self.db.askers().await.map_err(internal)?.remove(&p.id),
                ))),
                cursor: still,
                ..Default::default()
            },
            Waited::Not => WaitResponse { cursor: still, ..Default::default() },
        }))
    }

    async fn ask(&self, request: Request<AskRequest>) -> Result<Response<AskResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let k = self.found(&client, &r.session).await?;
        self.may_ask(&client, &k)?;
        let question = |q: saarthi_proto::event::v2::Question| saarthi_harness::Question {
            text: q.text,
            header: q.header,
            multi: q.multi,
            options: q.options.into_iter().map(|o| (o.label, o.description)).collect(),
        };
        let questions: Vec<_> = r.questions.into_iter().map(question).collect();
        let within = waits(r.timeout_s);
        let open = (r.open_s > 0).then(|| Duration::from_secs(r.open_s.into()));
        let (request, asked) = self.put(&client, &k, &r.request_id, &questions, within, open).await?;
        let answers = match asked {
            Asked::Answered(a) => {
                let picks = |(q, a): (String, saarthi_proto::event::v1::AnswerValue)| (q, Picks { values: a.values });
                Some(Answers { answers: a.answers.into_iter().map(picks).collect() })
            }
            Asked::Open => None,
        };
        Ok(Response::new(AskResponse { request, answers }))
    }

    async fn set_labels(&self, request: Request<SetLabelsRequest>) -> Result<Response<SetLabelsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let mut of = Vec::new();
        for id in &r.sessions {
            of.push((self.found(&client, id).await?.session.node_id, id.clone()));
        }
        let all = self.label_sessions(&client, &of, &r.set, &r.remove).await?;
        let now: Vec<_> = r.sessions.iter().map(String::as_str).zip(&all).collect();
        let mut sources = self.db.layers_of(&now).await.map_err(internal)?;
        let labelled = |session: String| {
            let labels = self.labels_for(&client, &sources.remove(&session).unwrap_or_default());
            set_labels_response::Labelled { session, labels }
        };
        Ok(Response::new(SetLabelsResponse { sessions: r.sessions.into_iter().map(labelled).collect() }))
    }

    async fn delete(&self, request: Request<DeleteRequest>) -> Result<Response<DeleteResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let k = self.found(&client, &id).await?;
        self.may_session(&client, "DeleteSession", &k.session.node_id, &id, json!({})).await?;
        if k.session.ended_ms.is_none() {
            let is = state(&k, self.asking().await?.get(&id).copied()).into();
            return Err(fail("the session is still running: end it first", Why::State(WrongState { is })));
        }
        done(Hub::delete(self, &client, &k.session.node_id, &id).await)?;
        Ok(Response::new(DeleteResponse {}))
    }

    async fn get_draft(&self, request: Request<GetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().session;
        let node = if id.is_empty() { String::new() } else { self.found(&client, &id).await?.session.node_id };
        self.draft(&client, &node, &id).await.map(|d| Response::new(draft(d)))
    }

    async fn set_draft(&self, request: Request<SetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node =
            if r.session.is_empty() { String::new() } else { self.found(&client, &r.session).await?.session.node_id };
        self.type_draft(&client, &node, &r.session, &r.text).await.map(|d| Response::new(draft(d)))
    }
}

/// A draft as v2 has it, whose writer is named as a launcher is.
pub(super) fn draft(d: v1::Draft) -> Draft {
    Draft { session: d.session_id, text: d.text, updated_ms: d.updated_ms, by: crate::who::as_launcher(d.by) }
}
