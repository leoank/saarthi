//! A session started, gone on with and steered. Who may is asked here, of the policies; what its machine says of it
//! is the answer.

use std::collections::HashMap;

use saarthi_harness::{Origin, Switch};
use saarthi_proto::control::v1::{self, Draft, ForkRequest, Update, update};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Bounds, Cursor, Extras, Refused, State, Unsupported, WrongState};
use saarthi_proto::event::v1::{Launch, Session, SessionStatus};
use saarthi_proto::failure::{fail, why};
use saarthi_proto::node::v2::{
    self as node, Attachment, CommandResult, Interrupt, Kill, LookAtTasks, Prompt, Resume, SetModel, SetPermissionMode,
    Spawn, StopTask, SwitchAccount, TaskOutput, Unqueue, command::Action,
};
use serde_json::json;
use tonic::Status;

use super::{Attempt, Beside, as_a_start_names, check_labels, goes_on_in, in_its_mode, internal, only_plans, runs_in};
use crate::authz::{Res, account_context, spawn_context};
use crate::db::Held;
use crate::labels::Setter;
use crate::live::{CARRY_TIMEOUT, COMMAND_TIMEOUT, News};
use crate::node_service::{Hub, now_ms, publish_session};
use crate::who::Who;

/// A new session, as somebody asks for it. Of `account`, none is the node's usual one and an empty name the
/// machine's own login.
#[derive(Default)]
pub(crate) struct Begin {
    pub node: String,
    pub cwd: String,
    pub create: bool,
    pub prompt: String,
    pub model: String,
    pub profile: String,
    pub account: Option<String>,
    pub harness: String,
    pub beside: Beside,
    /// What whoever starts it is held to itself, a session: that is not asked for again.
    pub was: Bounds,
}

/// A session that ended, as somebody goes on with it. Of `account`, none is the one it last ran under.
pub(crate) struct Onward {
    pub node: String,
    pub session: String,
    pub prompt: String,
    pub model: String,
    pub account: Option<String>,
    pub extras: Option<Extras>,
}

/// What a start came to.
pub(crate) struct Begun {
    /// The session made; empty for one gone on with under its own id.
    pub id: String,
    /// Of the conversation from before its first turn here.
    pub cursor: Cursor,
    pub result: CommandResult,
}

/// The session that a node had made for the same call already, asked by another than this hub or before its record
/// was lost: that one it is, under the labels and the account it has.
pub(crate) fn made_before(id: &str, result: &CommandResult) -> Option<String> {
    let of = &result.session_id;
    (result.ok && !of.is_empty() && of != id).then(|| of.clone())
}

/// A prompt on its way to a session.
#[derive(Default)]
pub(crate) struct Outgoing {
    pub text: String,
    pub queue: bool,
    pub attachments: Vec<Attachment>,
}

/// What a session is to run under: the account picked, else the one that is usual, and the model picked,
/// else the account's default (ADR-0079), else none, for the harness's own.
pub(crate) struct Under {
    /// Empty for the machine's own login.
    pub name: String,
    pub model: String,
    /// Where the name came from, for when there is no such account.
    why: &'static str,
}

/// What a person types and has not sent is theirs and their clients'.
fn types(client: &Who) -> Result<(), Status> {
    if client.types() { Ok(()) } else { Err(Status::permission_denied("what is typed and not sent is a person's own")) }
}

impl Hub {
    pub(crate) async fn under(
        &self,
        picked: Option<String>,
        usual: String,
        whose: &'static str,
        model: String,
    ) -> Result<Under, Status> {
        let (name, why) = picked.map_or((usual, whose), |name| (name, "picked"));
        let model = match model.is_empty() && !name.is_empty() {
            true => self.db.account_model(&name).await.map_err(internal)?,
            false => model,
        };
        Ok(Under { name, model, why })
    }

    /// Whether `client` may use the account that is usual somewhere, where it picked none: it is told so in words, as it may
    /// not have been told which that is. The policies refuse it in any case.
    pub(crate) fn may_use_usual(&self, client: &Who, under: &Under) -> Result<(), Status> {
        let picked = under.why == "picked" || under.name.is_empty() || matches!(client, Who::Session { .. });
        if picked || !self.has_account(&under.name).is_ok() || self.views_account(client, &under.name) {
            return Ok(());
        }
        let reason = format!("it is {}", under.why);
        let refused = Refused { action: "UseAccount".into(), resource: "Account".into(), reason };
        let what = "the account that this would run under is not one that you may use: name another, or `local` for the machine's own login";
        Err(fail(what, Why::Refused(refused)))
    }

    /// The account as a node is told of it, by name alone (ADR-0051); none for the machine's own login.
    pub(crate) fn account(&self, under: &Under) -> Result<Option<node::Account>, Status> {
        if under.name.is_empty() {
            return Ok(None);
        }
        self.has_account(&under.name).map_err(|_| {
            Status::failed_precondition(format!("the hub has no account named {} ({})", under.name, under.why))
        })?;
        let server = self.server_of(&under.name);
        Ok(Some(node::Account {
            name: under.name.clone(),
            provider: server.map(|s| s.name.clone()).unwrap_or_default(),
            models: server.map(|s| s.told()).unwrap_or_default(),
        }))
    }

    /// Starts a session under an id given here, so that a client can open it as soon as this returns.
    pub(crate) async fn begin(&self, client: &Who, by: &Attempt, b: Begin) -> Result<Begun, Status> {
        check_labels(&b.beside.labels)?;
        let harness = match b.harness.is_empty() {
            true => self.live.unnamed(&b.node).await,
            false => b.harness.clone(),
        };
        switches_nothing(&harness, &b.prompt)?;
        let usual = self.db.default_account(&b.node, &harness).await.map_err(internal)?;
        let under = self.under(b.account, usual, "the node's default; pick another or change it", b.model).await?;
        self.may_use_usual(client, &under)?;
        let account = self.account(&under)?;
        let context = spawn_context(&b.node, &b.profile, &under.name, &under.model, &b.beside.mode);
        let _place = self.may_start(client, by, &b.node, context).await?;
        self.goes_with(&b.node, &harness, &under.name, &under.model).await?;
        let (held, _) = b.beside.held(&Default::default());
        self.may_hold(client, &b.node, &held.bounds, &b.was, &b.beside.extras)?;
        // Asked again, it may have been made.
        if !by.again {
            self.has_room(&under.name, &self.spender(client, &b.node, &b.beside.labels, &b.cwd).await?).await?;
        }
        let (id, launcher) = (by.session.clone(), client.launcher());
        let begun = Session {
            harness: b.harness.clone(),
            cwd: b.cwd.clone(),
            profile: b.profile.clone(),
            account: under.name.clone(),
            permission_mode: b.beside.mode.clone(),
            ..Default::default()
        };
        // Who set them first: a label alone would count as set by whoever decides.
        let (setter, decides) = (Setter::launcher(&launcher), self.db.decides(client.person()));
        self.db.note_setter(&id, &b.beside.labels, &setter, decides).await.map_err(internal)?;
        self.db.record_launch(&b.node, &id, &launcher, &b.beside.labels, &held, &begun).await.map_err(internal)?;
        let action = Action::Spawn(Spawn {
            cwd: b.cwd,
            prompt: b.prompt,
            model: under.model,
            create: b.create,
            permission_mode: b.beside.mode,
            profile: b.profile,
            account,
            harness: b.harness,
            bounds: Some(held.bounds),
            extras: b.beside.extras,
        });
        let result = self.ask_by(client, by, &b.node, &id, action, COMMAND_TIMEOUT).await?;
        if let Some(id) = made_before(&id, &result) {
            self.db.forget_launch(&b.node, &by.session).await.map_err(internal)?;
            self.lost(&b.node, &id, begun).await?;
            return Ok(Begun { id, cursor: Cursor::default(), result });
        }
        if result.ok {
            self.lost(&b.node, &id, begun).await?;
            self.runs_under(&b.node, &id, &under.name).await?;
        }
        Ok(Begun { id, cursor: Cursor::default(), result })
    }

    /// One that its node made and lost again before the hub heard of it, as when both were killed: it is over, and is
    /// written down as that. Else whoever started it finds nothing by the id that it has. Its records at the node, if
    /// there are any, say the rest.
    pub(crate) async fn lost(&self, node: &str, id: &str, begun: Session) -> Result<(), Status> {
        if !self.db.sessions_of(&[id.to_string()]).await.map_err(internal)?.is_empty() {
            return Ok(());
        }
        let usual = self.live.unnamed(node).await;
        let over = Session {
            id: id.into(),
            harness: if begun.harness.is_empty() { usual } else { begun.harness },
            launch: Launch::Spawned.into(),
            status: SessionStatus::Idle.into(),
            started_ms: now_ms(),
            ended_ms: Some(now_ms()),
            ..begun
        };
        self.db.store_session(node, &over).await.map_err(internal)?;
        publish_session(self, node, id).await.map_err(internal)
    }

    /// Goes on with a session that ended: under its own id, or as a fork, whose id comes back.
    pub(crate) async fn resume_session(&self, client: &Who, by: &Attempt, on: Onward) -> Result<Begun, Status> {
        let Onward { node, session: id, prompt, model, account, extras } = on;
        let (node, id) = (node.as_str(), id.as_str());
        // The node may have restarted since the session ran, so the hub says where it ran.
        let Some(session) = self.db.session(node, id).await.map_err(internal)? else {
            return Err(Status::not_found("no such session on this node"));
        };
        if session.harness_session.is_empty() {
            let resume = Why::Unsupported(Unsupported { what: "resume".into() });
            return Err(fail(
                "the hub does not know what its harness calls the session: there is nothing to go on with",
                resume,
            ));
        }
        // Asked again, it may run by now for having been asked.
        if session.ended_ms.is_none() && !by.again {
            let is = if session.status() == SessionStatus::Busy { State::Busy } else { State::Idle };
            return Err(fail("the session is still running", Why::State(WrongState { is: is.into() })));
        }
        let whose = "the session's last; pick another";
        let under = self.under(account.clone(), session.account.clone(), whose, model.clone()).await?;
        self.may_use_usual(client, &under)?;
        let _place = self.may_go_on(client, node, id, account_context(&under.name)).await?;
        if !prompt.is_empty() {
            self.may_prompt(client, node, id, &prompt, true).await?;
        }
        self.goes_with(node, &session.harness, &under.name, &under.model).await?;
        let account_ = self.account(&under)?;
        if !by.again {
            let whose = self.spends(&session).await?;
            self.has_room(&under.name, &whose).await?;
        }
        let was = self.held(id).await?;
        // A session goes on with one as that was last, and with nobody's own mode.
        let mode = match client {
            Who::Session { .. } => runs_in(&session).to_string(),
            _ => goes_on_in(&session.harness, &session.permission_mode),
        };
        // It may have come to that one when more was allowed: to go on in it is what a start in it would be. One that only
        // plans does less than any other.
        let named = as_a_start_names(&session.harness, &mode);
        if !named.is_empty() && !only_plans(&session) {
            let start = spawn_context(node, &session.profile, &under.name, &under.model, &named);
            let may = self.authz.check(client, "Spawn", Res::Node(node), start);
            may.map_err(|e| in_its_mode(e, client, &named))?;
        }
        let own = if matches!(client, Who::Session { .. }) { mode.clone() } else { String::new() };
        let beside = Beside { extras, mode: own, ..Default::default() };
        let (held, without) = beside.held(&was);
        self.may_hold(client, node, &held.bounds, &was.bounds, &beside.extras)?;
        let cursor = self.place(by, self.db.cursor(id, false).await.map_err(internal)?).await?;
        // The last of its own thread, which is what its transcript has.
        let end = match saarthi_harness::named(&session.harness) {
            Some(harness) => self.db.fork_point(harness, id, None, false).await.map_err(internal)?.ok(),
            None => None,
        };
        let action = Action::Resume(Resume {
            cwd: session.cwd,
            prompt: prompt.clone(),
            model: under.model,
            account: account_,
            profile: session.profile,
            last_line_id: end.map(|p| p.line).unwrap_or_default(),
            harness_session: session.harness_session,
            permission_mode: mode,
            harness: session.harness,
            bounds: Some(held.bounds),
            extras: beside.extras.clone(),
        });
        let mut result = self.ask_by(client, by, node, id, action, CARRY_TIMEOUT).await?;
        // The node cannot go on from the copy it has, so what the hub has goes on beside it (ADR-0099).
        if !result.fork_in.is_empty() {
            let fork = ForkRequest {
                to_node_id: node.into(),
                node_id: node.into(),
                session_id: id.into(),
                cwd: result.fork_in,
                prompt,
                model,
                claude_token: account,
                ..Default::default()
            };
            // Another command, and the same each time that this one is asked again.
            let by = by.forked();
            return self.fork_session(client, &by, fork, beside, Some(&result.error)).await;
        }
        if result.ok {
            self.runs_under(node, id, &under.name).await?;
            self.db.set_lent(id, &held.lent).await.map_err(internal)?;
            result.note = [result.note, without.unwrap_or_default()]
                .into_iter()
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
        }
        Ok(Begun { id: String::new(), cursor, result })
    }

    /// What a session was started with beside its person's settings.
    pub(crate) async fn held(&self, id: &str) -> Result<Held, Status> {
        let known = self.db.sessions_of(&[id.to_string()]).await.map_err(internal)?.pop();
        Ok(known.map(|k| k.held).unwrap_or_default())
    }

    /// Whether a client may send this to a session. A command of the harness's own may do what only another right
    /// allows to. One that goes on with it has it `headless`, however it came to be.
    async fn may_prompt(&self, client: &Who, node: &str, id: &str, text: &str, headless: bool) -> Result<(), Status> {
        self.may_session(client, "Prompt", node, id, json!({})).await?;
        let Some(session) = self.db.session(node, id).await.map_err(internal)? else { return Ok(()) };
        let origin = if headless { Origin::Spawned } else { came_to_be(&session) };
        let switches = saarthi_harness::named(&session.harness).map(|h| h.switches(text, origin));
        for switch in switches.unwrap_or_default() {
            match switch {
                Switch::Model => self.may_session(client, "SetModel", node, id, json!({})).await?,
                Switch::Mode(mode) => self.may_set_mode(client, node, id, &mode).await?,
                Switch::Person(does) => {
                    let may = self.may_session(client, "ActAsPerson", node, id, json!({})).await;
                    let whose = || self.authz.person_for(id, &session.launched_by);
                    may.map_err(|e| match why(&e) {
                        Some(why @ Why::Refused(_)) => fail(
                            format!(
                                "{does}: only {} may send it, whose session this is, and at a device of theirs",
                                whose()
                            ),
                            why,
                        ),
                        _ => e,
                    })?
                }
            }
        }
        Ok(())
    }

    /// A prompt as it goes to a session: to one at a terminal as text that has no keys in it, or why it cannot. Its node
    /// looks as well, but one of before 0.33 does not.
    async fn as_text(&self, node: &str, id: &str, text: String) -> Result<String, Status> {
        let Some(session) = self.db.session(node, id).await.map_err(internal)? else { return Ok(text) };
        let terminal = saarthi_harness::named(&session.harness).and_then(|h| h.terminal());
        match terminal.filter(|_| came_to_be(&session) == Origin::Wrapped) {
            Some(terminal) => terminal.typed(&text).map_err(Status::invalid_argument),
            None => Ok(text),
        }
    }

    pub(crate) async fn send_prompt(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        by: &Attempt,
        mut out: Outgoing,
    ) -> Result<CommandResult, Status> {
        self.may_prompt(client, node, id, &out.text, false).await?;
        out.text = self.as_text(node, id, out.text).await?;
        let note = self.sending(node, id, &out.text, !out.attachments.is_empty()).await?;
        let action = Action::Prompt(Prompt { text: out.text, queue: out.queue, attachments: out.attachments });
        let result = self.ask_by(client, by, node, id, action, COMMAND_TIMEOUT).await;
        if let Some(note) = note.filter(|_| !result.as_ref().is_ok_and(|r| r.ok)) {
            self.db.forget_sent(note).await.map_err(internal)?;
        }
        let result = result?;
        // Sent: the box is empty everywhere (item 7). What a person types in it meanwhile is no program's to empty.
        if result.ok && client.types() {
            self.write_draft(client, node, id, "").await?;
        }
        Ok(result)
    }

    /// Notes a prompt about to be sent to a session started by hand, which takes it as another session's
    /// message (ADR-0014): when it comes back in its lines it is what the person asked.
    async fn sending(&self, node: &str, id: &str, text: &str, photos: bool) -> Result<Option<i64>, Status> {
        match self.db.session(node, id).await.map_err(internal)? {
            Some(s) if s.launch() == Launch::Bare && !text.trim().is_empty() => {
                self.db.note_sent(id, text, photos, now_ms()).await.map(Some).map_err(internal)
            }
            _ => Ok(None),
        }
    }

    pub(crate) async fn interrupt_session(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        by: &Attempt,
        mut then_prompt: Option<String>,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "Interrupt", node, id, json!({})).await?;
        if let Some(text) = then_prompt.take() {
            self.may_prompt(client, node, id, &text, false).await?;
            then_prompt = Some(self.as_text(node, id, text).await?);
        }
        self.ask_by(client, by, node, id, Action::Interrupt(Interrupt { then_prompt }), COMMAND_TIMEOUT).await
    }

    pub(crate) async fn unqueue_prompt(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        queued_id: String,
        send: bool,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "Unqueue", node, id, json!({})).await?;
        if send {
            self.may_session(client, "Prompt", node, id, json!({})).await?;
        }
        self.ask(node, id, Action::Unqueue(Unqueue { queued_id, send })).await
    }

    pub(crate) async fn kill_session(&self, client: &Who, node: &str, id: &str) -> Result<CommandResult, Status> {
        self.may_session(client, "Kill", node, id, json!({})).await?;
        let result = self.ask(node, id, Action::Kill(Kill {})).await?;
        // The node has nothing of it running: it ends here, so it can be resumed.
        if result.gone
            && let Some(mut session) = self.db.session(node, id).await.map_err(internal)?
            && session.ended_ms.is_none()
        {
            session.ended_ms = Some(now_ms());
            self.db.store_session(node, &session).await.map_err(internal)?;
            for s in self.db.end_turns(node, id, now_ms()).await.map_err(internal)? {
                self.live.publish_event(std::sync::Arc::new(s));
            }
            self.show(node, session);
        }
        Ok(result)
    }

    /// Writes down whose account a session runs under, and tells of it when its node had not said so: that may say
    /// nothing more of the session.
    pub(crate) async fn runs_under(&self, node: &str, id: &str, account: &str) -> Result<(), Status> {
        let before = self.db.session(node, id).await.map_err(internal)?;
        self.db.set_session_account(node, id, account).await.map_err(internal)?;
        if before.is_some_and(|s| s.account != account)
            && let Some(now) = self.db.session(node, id).await.map_err(internal)?
        {
            self.show(node, now);
        }
        Ok(())
    }

    /// Tells everyone watching how a session is now.
    fn show(&self, node: &str, session: Session) {
        let session = Session { node_id: node.into(), ..session };
        self.live.publish(Update { body: Some(update::Body::Session(session)) });
    }

    pub(crate) async fn set_session_model(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        model: String,
        effort: String,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "SetModel", node, id, json!({})).await?;
        self.ask(node, id, Action::SetModel(SetModel { model, effort })).await
    }

    async fn may_set_mode(&self, client: &Who, node: &str, id: &str, mode: &str) -> Result<(), Status> {
        self.may_session(client, "SetPermissionMode", node, id, json!({})).await?;
        match self.db.session(node, id).await.map_err(internal)? {
            Some(session) => self.may_change_mode(client, node, &session, mode),
            None => Ok(()),
        }
    }

    pub(crate) async fn set_session_mode(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        mode: String,
    ) -> Result<CommandResult, Status> {
        self.may_set_mode(client, node, id, &mode).await?;
        tracing::info!(%client, %node, session = %id, %mode, "a session's mode is switched");
        self.ask(node, id, Action::SetPermissionMode(SetPermissionMode { mode })).await
    }

    /// Moves a session to another account (ADR-0086), an empty name for the machine's own login: one that runs from
    /// its next API request, one that ended from its next resume.
    pub(crate) async fn move_session(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        account: &str,
    ) -> Result<CommandResult, Status> {
        let Some(session) = self.db.session(node, id).await.map_err(internal)? else {
            return Err(Status::not_found("no such session on this node"));
        };
        self.may_session(client, "SwitchAccount", node, id, account_context(account)).await?;
        self.account(&Under { name: account.into(), model: String::new(), why: "picked" })?;
        self.goes_with(node, &session.harness, account, "").await?;
        let done = |note| Ok(CommandResult { ok: true, note, ..Default::default() });
        if session.account == account {
            return done(format!("already under {account}"));
        }
        let whose = self.spends(&session).await?;
        self.has_room(account, &whose).await?;
        if session.ended_ms.is_some() {
            self.db.set_session_account(node, id, account).await.map_err(internal)?;
            self.show(node, Session { account: account.into(), ..session });
            return done(format!("it resumes under {account}"));
        }
        if account.is_empty() {
            let why = Why::Unsupported(Unsupported { what: "account".into() });
            return Err(fail(
                "a session that runs cannot be moved to its machine's own login: end it and resume it so",
                why,
            ));
        }
        if self.accounts.provider(&session.account) != self.accounts.provider(account) && !session.account.is_empty() {
            let why = Why::Unsupported(Unsupported { what: "account".into() });
            return Err(fail(
                format!(
                    "{account} is another provider's, with other models: end the session and resume it under {account}"
                ),
                why,
            ));
        }
        // The node refuses one under the machine's own login ([[EXP-20261214-rkr4j5]]).
        let action = Action::SwitchAccount(SwitchAccount { account: account.into() });
        let result = self.ask(node, id, action).await?;
        if result.ok {
            self.runs_under(node, id, account).await?;
        }
        Ok(result)
    }

    /// The end of what a background shell wrote.
    pub(crate) async fn read_task(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        task_id: String,
        from: String,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "TaskOutput", node, id, json!({})).await?;
        self.ask(node, id, Action::TaskOutput(TaskOutput { task_id, from })).await
    }

    /// How a session's background shells go on, by what they wrote; none from a machine that cannot say.
    pub(crate) async fn look_at_tasks(&self, client: &Who, node: &str, id: &str) -> Result<CommandResult, Status> {
        self.may_session(client, "TaskOutput", node, id, json!({})).await?;
        let row = self.db.node(node).await.map_err(internal)?;
        if row.is_none_or(|n| !super::accounts::knows_servers(&n.version)) {
            return Ok(CommandResult { ok: true, ..Default::default() });
        }
        self.ask(node, id, Action::LookAtTasks(LookAtTasks {})).await
    }

    pub(crate) async fn end_task(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        task_id: String,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "StopTask", node, id, json!({})).await?;
        self.ask(node, id, Action::StopTask(StopTask { task_id })).await
    }

    /// Deletes one that has ended from the record, for good (ADR-0065).
    pub(crate) async fn delete(&self, client: &Who, node: &str, id: &str) -> Result<CommandResult, Status> {
        self.may_session(client, "DeleteSession", node, id, json!({})).await?;
        let refused = |error: &str| CommandResult { error: error.into(), ..Default::default() };
        Ok(match self.db.delete_session(node, id, now_ms()).await.map_err(internal)? {
            crate::keep::Deleted::Done => {
                tracing::info!(%node, session = %id, "session deleted");
                self.live.tell(News::Gone(id.into()));
                CommandResult { ok: true, ..Default::default() }
            }
            crate::keep::Deleted::Live => refused("the session is still running: end it first"),
            crate::keep::Deleted::Missing => refused("the hub has no such session"),
        })
    }

    /// What the hub holds of a session, and what it was forked from.
    pub(crate) async fn about(&self, client: &Who, node: &str, id: &str) -> Result<v1::SessionAboutResponse, Status> {
        self.may_session(client, "SessionAbout", node, id, json!({})).await?;
        let (events, bytes, transcript_lines, first_ms, last_ms) = self.db.session_about(id).await.map_err(internal)?;
        let lineage = self.db.lineage(id).await.map_err(internal)?;
        Ok(v1::SessionAboutResponse { events, bytes, transcript_lines, first_ms, last_ms, lineage })
    }

    /// Sets and removes labels on sessions, each of a node, on all of them or on none: all that each has after.
    /// Everyone watching sees them at once.
    pub(crate) async fn label_sessions(
        &self,
        client: &Who,
        sessions: &[(String, String)],
        set: &HashMap<String, String>,
        remove: &[String],
    ) -> Result<Vec<HashMap<String, String>>, Status> {
        check_labels(set)?;
        for (node, id) in sessions {
            self.may_session(client, "SetLabels", node, id, json!({})).await?;
            let has = self.db.session(node, id).await.map_err(internal)?.unwrap_or_default().labels;
            for (key, value) in set {
                self.may_label(client, key, has.get(key), Some(value))?;
            }
            for key in remove {
                self.may_label(client, key, has.get(key), None)?;
            }
        }
        let ids: Vec<&str> = sessions.iter().map(|(_, id)| id.as_str()).collect();
        let (by, decides) = (Setter::launcher(&client.launcher()), self.db.decides(client.person()));
        let labels = match self.db.set_labels(&ids, set, remove, &by, decides).await {
            Ok(Some(labels)) => labels,
            Ok(None) => return Err(Status::not_found("no such session")),
            Err(e) if e.downcast_ref::<crate::labels::TooMany>().is_some() => {
                return Err(Status::invalid_argument(e.to_string()));
            }
            Err(e) => return Err(internal(e)),
        };
        for (node, id) in sessions {
            if let Some(session) = self.db.session(node, id).await.map_err(internal)? {
                let session = Session { node_id: node.clone(), ..session };
                let _ = self.authz.set_session(node, &session);
                self.show(node, session);
            }
        }
        Ok(labels)
    }

    /// The prompt typed and not sent; of the caller's person's new-session form without a session.
    pub(crate) async fn draft(&self, client: &Who, node: &str, id: &str) -> Result<Draft, Status> {
        types(client)?;
        if !id.is_empty() {
            self.may_session(client, "ViewSession", node, id, json!({})).await?;
        }
        let key = crate::drafts::key(node, id, client.person());
        self.db.draft(&key, node, id).await.map_err(internal)
    }

    pub(crate) async fn type_draft(&self, client: &Who, node: &str, id: &str, text: &str) -> Result<Draft, Status> {
        types(client)?;
        if text.len() > crate::drafts::MAX_BYTES {
            return Err(Status::invalid_argument("a draft holds at most 256 KB"));
        }
        if !id.is_empty() {
            self.may_session(client, "Prompt", node, id, json!({})).await?;
        }
        self.write_draft(client, node, id, text).await
    }

    /// Keeps a draft and tells every watcher (item 7).
    async fn write_draft(&self, client: &Who, node: &str, id: &str, text: &str) -> Result<Draft, Status> {
        let key = crate::drafts::key(node, id, client.person());
        let now = now_ms();
        self.db.set_draft(&key, text, &client.to_string(), now).await.map_err(internal)?;
        let draft = Draft {
            node_id: node.into(),
            session_id: id.into(),
            text: text.into(),
            updated_ms: now,
            by: client.to_string(),
        };
        self.live.publish(Update { body: Some(update::Body::Draft(draft.clone())) });
        Ok(draft)
    }
}

/// How a session came to be. One that does not say is taken for the one where more is a command.
fn came_to_be(session: &Session) -> Origin {
    match session.launch() {
        Launch::Unspecified => Origin::Wrapped,
        launch => saarthi_harness::wire::origin(launch),
    }
}

/// A start names its model and its mode itself, by which it is allowed or not: no first prompt switches them, and none
/// acts as the person whom the session is not yet of (ADR-0120).
pub(crate) fn switches_nothing(harness: &str, prompt: &str) -> Result<(), Status> {
    let switches = saarthi_harness::named(harness).map(|h| h.switches(prompt, Origin::Spawned)).unwrap_or_default();
    let Some(first) = switches.into_iter().max_by_key(|s| matches!(s, Switch::Person(_))) else { return Ok(()) };
    let name = prompt.split_whitespace().next().unwrap_or_default();
    Err(Status::invalid_argument(match first {
        Switch::Model => format!("no session begins with `{name}`: name its model and effort in the start"),
        Switch::Mode(_) => format!("no session begins with `{name}`: name its mode in the start"),
        Switch::Person(does) => format!("{does}, so no session begins with it: send it once the session is there"),
    }))
}
