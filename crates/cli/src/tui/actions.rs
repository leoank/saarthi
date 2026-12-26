//! What a key asked for, carried out: at the hub, in the open session, or on this machine.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use saarthi_core::opened::{OpenedSession, SentPrompt};
use saarthi_core::projects::PROJECT;
use saarthi_core::rows::RowKind;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{AnswerValue, Answers, Deny, Resolution, resolution};
use tokio::sync::mpsc;

use super::CALL;
use super::loads::{Loaded, in_time};
use super::state::{Action, DraftKey, State};
use super::watch::{FromSession, Listen, Open, cache_dir, cost, end_preview};
use crate::ctl::Client;

/// The actions on the history, which go through the core.
pub(super) fn hub_action(a: &Action) -> bool {
    matches!(
        a,
        Action::HistoryLoad { .. }
            | Action::StatsLoad
            | Action::Search { .. }
            | Action::DeleteSession { .. }
            | Action::Health { .. }
            | Action::SetKeepAwake { .. }
            | Action::SetDefaultAccount { .. }
            | Action::SetExpiry { .. }
            | Action::SetAccountModel { .. }
    )
}

/// The core's client, made on first need.
async fn core_hub(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    state: &mut State,
) -> Option<Arc<saarthi_core::Hub>> {
    if open.hub.is_none() {
        match tokio::time::timeout(CALL, address.core_hub(token)).await {
            Ok(Ok(h)) => open.hub = Some(h),
            Ok(Err(e)) => state.say(format!("the hub: {e:#}"), true),
            Err(_) => state.say("the hub did not answer", true),
        }
    }
    open.hub.clone()
}

/// Loads, searches or deletes (phase item 9).
/// Loads and searches run in the background and come back as [`Loaded`].
pub(super) async fn act_with_hub(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    state: &mut State,
    action: Action,
    loaded: &mpsc::UnboundedSender<Loaded>,
) {
    let Some(hub) = core_hub(address, token, open, state).await else { return };
    let hf = &state.history.filter;
    let filter = saarthi_core::SessionFilter {
        launched_by: saarthi_core::lists::filter_launcher(hf, state.you.clone()),
        labels: hf.labels.clone(),
    };
    let node = hf.node_id.clone();
    match action {
        Action::HistoryLoad { more } => {
            state.history.loading = true;
            state.history.asked_gen += 1;
            let asked_gen = state.history.asked_gen;
            let before = saarthi_core::lists::history_before(&state.history.items, more);
            let tx = loaded.clone();
            tokio::spawn(async move {
                let page = in_time(
                    tokio::time::timeout(CALL, hub.history(node, before, saarthi_core::lists::HISTORY_PAGE, filter))
                        .await,
                );
                let _ = tx.send(Loaded::History { asked_gen, more, page });
            });
        }
        Action::StatsLoad => {
            let st = &mut state.stats;
            st.loading = true;
            st.asked_gen += 1;
            let asked_gen = st.asked_gen;
            let (by, (_, days)) = (super::state::STATS_BY[st.by], super::state::STATS_RANGE[st.range]);
            let since = if days == 0 { 0 } else { saarthi_node::outbox::now_ms() - days * 86_400_000 };
            let tx = loaded.clone();
            tokio::spawn(async move {
                let data =
                    in_time(tokio::time::timeout(CALL, hub.stats(since, by.to_string(), Default::default())).await)
                        .map(Box::new);
                let _ = tx.send(Loaded::Stats { asked_gen, data });
            });
        }
        Action::Search { query } => {
            state.history.query = query.clone();
            state.history.row = 0;
            state.history.hits.clear();
            state.history.asked_gen += 1;
            if query.is_empty() {
                state.history.loading = false;
                return;
            }
            state.history.loading = true;
            let asked_gen = state.history.asked_gen;
            let tx = loaded.clone();
            tokio::spawn(async move {
                let hits = in_time(tokio::time::timeout(CALL, hub.search(query, node, filter)).await);
                let _ = tx.send(Loaded::Search { asked_gen, hits });
            });
        }
        Action::Health { node } => {
            let since = saarthi_node::outbox::now_ms() - 3_600_000;
            match tokio::time::timeout(CALL, hub.health(node.clone(), since)).await {
                Ok(Ok(points)) => {
                    state.health.insert(node, points);
                }
                Ok(Err(e)) => state.say(e.to_string(), true),
                Err(_) => state.say("the hub did not answer in time", true),
            }
        }
        Action::SetKeepAwake { node, on } => {
            let r = tokio::time::timeout(CALL, hub.set_keep_awake(node.clone(), on)).await;
            report_core(state, r, if on { "keep awake on" } else { "keep awake off" });
            // the node reports the switch in its next sample
            state.health.remove(&node);
        }
        Action::SetDefaultAccount { node, name } => {
            let r = tokio::time::timeout(CALL, hub.set_default_claude_token(node, name.clone()))
                .await
                .map(|r| r.map(|()| String::new()));
            report_core(
                state,
                r,
                &if name.is_empty() { "now on its own login".to_string() } else { format!("now under {name}") },
            );
        }
        Action::SetExpiry { name, expires_ms } => {
            let r = tokio::time::timeout(CALL, hub.set_claude_token_expiry(name, expires_ms))
                .await
                .map(|r| r.map(|_| String::new()));
            report_core(state, r, if expires_ms == 0 { "expiry estimated again" } else { "expiry set" });
        }
        Action::SetAccountModel { name, model } => {
            let r = tokio::time::timeout(CALL, hub.set_claude_token_model(name, model.clone()))
                .await
                .map(|r| r.map(|_| String::new()));
            report_core(
                state,
                r,
                &if model.is_empty() { "Claude Code's own default".to_string() } else { format!("starts on {model}") },
            );
        }
        Action::DeleteSession { node, session } => {
            match tokio::time::timeout(CALL, hub.delete_session(node.clone(), session.clone())).await {
                Ok(Ok(_)) => {
                    state.history.items.retain(|h| !(h.session.node_id == node && h.session.id == session));
                    state.history.hits.retain(|h| !(h.session.node_id == node && h.session.id == session));
                    state.say("deleted", false);
                }
                Ok(Err(e)) => state.say(e.to_string(), true),
                Err(_) => state.say("the hub did not answer in time", true),
            }
        }
        _ => {}
    }
}

/// Tells the person how a core call went: `done`, with the node's note if any.
fn report_core(
    state: &mut State,
    r: Result<Result<String, saarthi_core::CoreError>, tokio::time::error::Elapsed>,
    done: &str,
) {
    match r {
        Ok(Ok(note)) if note.is_empty() => state.say(done, false),
        Ok(Ok(note)) => state.say(format!("{done}: {note}"), false),
        Ok(Err(e)) => state.say(e.to_string(), true),
        Err(_) => state.say("the hub did not answer in time", true),
    }
}

pub(super) fn session_action(a: &Action) -> bool {
    matches!(
        a,
        Action::Open { .. }
            | Action::OpenAgent { .. }
            | Action::Close
            | Action::Activate { .. }
            | Action::Older
            | Action::JumpPrompt { .. }
    )
}

/// Follows a conversation from what it holds on.
pub(super) async fn follow(
    o: &Arc<OpenedSession>,
    hub: Arc<saarthi_core::Hub>,
    state: &mut State,
    tx: &mpsc::UnboundedSender<FromSession>,
) {
    match tokio::time::timeout(CALL, o.start(hub, Arc::new(Listen(tx.clone())))).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => state.say(format!("the session: {e}"), true),
        Err(_) => state.say("the hub did not answer", true),
    }
}

/// The actions on the session open full screen, which go through the core.
pub(super) async fn act_in_session(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    state: &mut State,
    action: Action,
    tx: &mpsc::UnboundedSender<FromSession>,
) {
    match action {
        Action::Open { node, session } => {
            // The preview's cache first, so the open starts from what it already holds.
            let same = open.preview.as_ref().is_some_and(|(k, _)| k == &(node.clone(), session.clone()));
            end_preview(open, same);
            let Some(hub) = core_hub(address, token, open, state).await else { return };
            for o in [open.session.take(), open.under.take()].into_iter().flatten() {
                o.stop();
                let _ = o.save();
            }
            state.under = None;
            let cache = cache_dir().map(|d| d.join(format!("{node}_{session}.json")).to_string_lossy().into_owned());
            let o = OpenedSession::new(node.clone(), session.clone(), false, cache);
            state.open(&node, &session, o.view().len() as usize);
            if let Some(sc) = &mut state.screen {
                sc.cost = cost(&o.usage());
                sc.open_question = super::session::open_question(&o);
            }
            follow(&o, hub, state, tx).await;
            open.session = Some(o);
        }
        Action::OpenAgent { id } => {
            let Some(hub) = core_hub(address, token, open, state).await else { return };
            let Some(sc) = &state.screen else { return };
            let o = OpenedSession::of_agent(sc.node.clone(), sc.session.clone(), id.clone(), false);
            // The session waits as it is, and goes on from there.
            if let Some(was) = open.session.replace(o.clone()) {
                was.stop();
                if sc.agent.is_none() {
                    open.under = Some(was);
                }
            }
            state.open_agent(&id);
            follow(&o, hub, state, tx).await;
        }
        Action::Close if open.under.is_some() => {
            if let Some(o) = open.session.take() {
                o.stop();
            }
            state.close_agent();
            open.session = open.under.take();
            if let (Some(o), Some(hub)) = (open.session.clone(), open.hub.clone()) {
                follow(&o, hub, state, tx).await;
            }
        }
        Action::Close => {
            if let Some(o) = open.session.take() {
                o.stop();
                let _ = o.save();
            }
            state.screen = None;
        }
        Action::Activate { row } => {
            let (Some(o), Some(sc)) = (&open.session, state.screen.as_mut()) else { return };
            let Some(r) = o.view().rows(row as u32, 1).pop() else { return };
            if r.kind == RowKind::Header {
                let rows = o.view().set_open(r.turn_start, !r.open) as usize;
                sc.rows = rows;
                sc.cursor = row.min(rows.saturating_sub(1));
            } else if let Some(a) = sc.agents.iter().find(|a| sc.agent.is_none() && a.call == r.item.id) {
                // The line an agent was started at is the way to it.
                let id = a.id.clone();
                Box::pin(act_in_session(address, token, open, state, Action::OpenAgent { id }, tx)).await;
            } else if !sc.expanded.remove(&r.key) {
                sc.expanded.insert(r.key);
            }
        }
        Action::Older => {
            let (Some(o), Some(hub)) = (open.session.clone(), open.hub.clone()) else { return };
            if !o.older_more() || o.older_loading() {
                return;
            }
            let tx = tx.clone();
            tokio::spawn(async move {
                let r = o.load_older(hub).await.map_err(|e| e.to_string());
                let _ = tx.send(FromSession::Older(r));
            });
        }
        Action::JumpPrompt { forward } => {
            let (Some(o), Some(sc)) = (&open.session, &state.screen) else { return };
            let rows: Vec<usize> = o.view().prompts().iter().map(|p| p.row as usize).collect();
            let at = sc.cursor;
            let to = if forward { rows.iter().find(|r| **r > at) } else { rows.iter().rev().find(|r| **r < at) };
            match to {
                Some(r) => state.jump(*r),
                None => state.say(if forward { "no later prompt" } else { "no earlier prompt here" }, false),
            }
        }
        _ => {}
    }
}

/// Text to the clipboard by the terminal (item 13): OSC 52, which a terminal over ssh honours
/// too; inside tmux also passed through to the terminal outside, for a tmux that does not take
/// it itself (set-clipboard off) but lets it through (allow-passthrough on).
pub(super) fn copy(state: &mut State, text: &str, what: &str) {
    use std::io::Write;
    if text.is_empty() {
        return state.say(format!("{what}: nothing to copy"), true);
    }
    let mut out = std::io::stdout();
    let mut sent = false;
    for seq in osc52(text, std::env::var_os("TMUX").is_some()) {
        sent |= out.write_all(seq.as_bytes()).is_ok();
    }
    let _ = out.flush();
    if sent {
        state.say(format!("copied {what} ({} characters)", text.chars().count()), false);
    } else {
        state.say("the terminal could not be written to", true);
    }
}

/// The escapes that put `text` on the clipboard: OSC 52, and in tmux the same wrapped for
/// passthrough (its escapes doubled).
fn osc52(text: &str, tmux: bool) -> Vec<String> {
    use base64::Engine;
    let osc = format!("\x1b]52;c;{}\x07", base64::engine::general_purpose::STANDARD.encode(text));
    let mut out = vec![osc.clone()];
    if tmux {
        out.push(format!("\x1bPtmux;{}\x1b\\", osc.replace('\x1b', "\x1b\x1b")));
    }
    out
}

/// Copying from the preview or the open session (item 13): their conversations are the
/// loop's, not the state's.
pub(super) fn copy_from(open: &Open, state: &mut State, action: Action) {
    match action {
        Action::CopyPreview => {
            let Some((key, o)) = &open.preview else { return state.say("its conversation has not come yet", true) };
            let view = o.view();
            let reply = view
                .rows(0, view.len())
                .into_iter()
                .rev()
                .find(|r| r.kind != saarthi_core::rows::RowKind::Header && r.item.role == saarthi_core::Role::Assistant)
                .map(|r| r.item.text)
                // A long turn of tool calls can fill all it holds: the hub's record has the reply.
                .or_else(|| state.sessions.get(key).map(|s| s.last_reply.clone()).filter(|t| !t.trim().is_empty()));
            match reply {
                Some(text) => copy(state, &text, "Claude's latest reply"),
                None => state.say("no reply of Claude's yet", true),
            }
        }
        Action::SelectPreview => {
            let Some((_, o)) = &open.preview else { return state.say("its conversation has not come yet", true) };
            let (lines, _) = super::session::conversation_text(o);
            let at = lines.len().saturating_sub(1);
            state.select("the conversation", lines, at);
        }
        Action::CopyRow { row } => {
            let Some(o) = &open.session else { return };
            match o.view().rows(row as u32, 1).pop() {
                Some(r) => copy(state, &super::session::row_text(&r), "the row"),
                None => state.say("no row under the cursor", true),
            }
        }
        Action::SelectFrom { row } => {
            let Some(o) = &open.session else { return };
            let (lines, starts) = super::session::conversation_text(o);
            let at = starts.get(row).copied().unwrap_or(lines.len().saturating_sub(1));
            state.select("the conversation", lines, at);
        }
        _ => {}
    }
}

/// Files sessions under a project, one after the other, as the hub labels one a call.
async fn file(c: &mut Client, state: &mut State, sessions: Vec<(String, String)>, project: String) {
    let of = |n: usize| if n == 1 { "1 session".to_string() } else { format!("{n} sessions") };
    let (set, remove) = match project.is_empty() {
        true => (Vec::new(), vec![PROJECT.to_string()]),
        false => (vec![(PROJECT.to_string(), project.clone())], Vec::new()),
    };
    for (i, (node, session)) in sessions.iter().enumerate() {
        let (node, session) = (node.clone(), session.clone());
        let ask = Action::SetLabels {
            node: node.clone(),
            session: session.clone(),
            set: set.clone(),
            remove: remove.clone(),
        };
        if let Err(e) = in_time(tokio::time::timeout(CALL, call(c, ask)).await) {
            return state.say(format!("{} of {} filed: {e}", i, of(sessions.len())), true);
        }
        state.relabel(&node, &session, &set, &remove);
    }
    let n = of(sessions.len());
    state.say(if project.is_empty() { format!("{n} in no project") } else { format!("{n} in {project}") }, false);
}

/// Sends a prompt, a start, a resume or a fork, off the event loop: the box is free at once, and takes the text back when
/// the answer is that it was not taken, or when none comes.
pub(super) fn send(c: &Client, state: &mut State, action: Action, tx: &mpsc::UnboundedSender<Loaded>) {
    let (word, wait) = match action {
        // It may fetch a long conversation, for minutes: the hub says when it gives up.
        Action::Fork { .. } => ("forking…", Duration::MAX),
        Action::Spawn { .. } => ("starting…", CALL),
        Action::Resume { .. } => ("resuming…", CALL),
        _ => ("sending…", CALL),
    };
    // An open session's box shows it.
    if state.screen.is_none() || !matches!(action, Action::Prompt { .. }) {
        state.say(word, false);
    }
    let (mut c, tx) = (c.clone(), tx.clone());
    tokio::spawn(async move {
        let mut went_on_as = None;
        let answer = async {
            let Action::Resume { node, session, prompt, account } = &action else {
                return call(&mut c, action.clone()).await;
            };
            let req = ResumeRequest {
                node_id: node.clone(),
                session_id: session.clone(),
                prompt: prompt.clone(),
                model: String::new(),
                claude_token: account.clone(),
            };
            let r = c.resume(req).await.map_err(|s| why(&s))?.into_inner();
            if !r.ok {
                return Err(r.error);
            }
            if !r.session_id.is_empty() {
                went_on_as = Some((node.clone(), r.session_id));
                return Ok("its copies had diverged: it went on as a fork".to_string());
            }
            Ok(if r.note.is_empty() { "resumed".to_string() } else { format!("resumed: {}", r.note) })
        };
        let got = tokio::time::timeout(wait, answer).await.unwrap_or_else(|_| Err(NO_ANSWER.into()));
        let _ = tx.send(Loaded::Went { action, got, went_on_as });
    });
}

/// It was sent, and nobody said how it went.
const NO_ANSWER: &str = "no answer came, so it may have arrived";

/// Why a call failed: the hub's word, or that it had none.
fn why(s: &tonic::Status) -> String {
    match std::error::Error::source(s) {
        Some(_) => NO_ANSWER.to_string(),
        None => s.message().to_string(),
    }
}

/// How something sent went, put where it was typed. A prompt that was taken shows as sent until the transcript has it.
pub(super) fn went(open: &Open, state: &mut State, action: Action, got: Result<String, String>) {
    let ok = got.is_ok();
    let sent = action.prompt().and_then(|(key, _)| Some((state.drafts.get(&key)?.sent_ms(), key)));
    state.went(&action, got);
    let own = open.under.as_ref().or(open.session.as_ref());
    if let (true, Action::Prompt { text, .. }, Some((sent_ms, key)), Some(o)) = (ok, action, sent, own)
        && state.screen.as_ref().is_some_and(|sc| (&sc.node, &sc.session) == (&key.0, &key.1))
        && !has(o, &text, sent_ms)
    {
        o.expect(SentPrompt { text, time_ms: saarthi_node::outbox::now_ms(), note: None, photos: 0 });
    }
}

/// How far a machine's clock may be behind this one's.
const CLOCKS_MS: i64 = 5_000;

/// Whether the conversation has `text` as a prompt of the person's since `ms`.
fn has(o: &OpenedSession, text: &str, ms: i64) -> bool {
    let view = o.view();
    let mut at = view.prompts().into_iter().rev().filter(|p| p.text.trim() == text);
    at.any(|p| view.rows(p.row, 1).first().is_some_and(|r| r.item.time_ms >= ms - CLOCKS_MS))
}

/// A prompt of which nobody knew whether it arrived leaves the box when the open session shows it, or its queue.
pub(super) fn arrived(o: &OpenedSession, state: &mut State) {
    let Some(sc) = state.screen.as_ref().filter(|sc| sc.agent.is_none()) else { return };
    let Some(d) = state.drafts.get_mut(&(sc.node.clone(), sc.session.clone())) else { return };
    if d.unsure().is_some_and(|(said, ms)| sc.queued.iter().any(|(_, q)| q.trim() == said) || has(o, said, ms)) {
        d.arrived();
        state.say("it had arrived", false);
    }
}

/// Saves a draft, off the event loop.
pub(super) fn save_draft(c: &Client, key: DraftKey, text: String, tx: &mpsc::UnboundedSender<Loaded>) {
    let (mut c, tx) = (c.clone(), tx.clone());
    tokio::spawn(async move {
        let req = SetDraftRequest { node_id: key.0.clone(), session_id: key.1.clone(), text };
        let got = in_time(tokio::time::timeout(CALL, c.set_draft(req)).await).map(|d| d.into_inner().updated_ms);
        let _ = tx.send(Loaded::Kept { key, got });
    });
}

/// The draft the hub keeps for the open session, typed here or on another client.
pub(super) async fn ask_draft(c: &mut Client, state: &mut State) {
    let Some(key) = state.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone())) else { return };
    let asked = state.draft(&key).at();
    let req = GetDraftRequest { node_id: key.0, session_id: key.1 };
    if let Ok(Ok(d)) = tokio::time::timeout(CALL, c.get_draft(req)).await {
        state.apply_draft(d.into_inner(), Some(asked));
    }
}

pub(super) async fn perform(c: &mut Client, state: &mut State, action: Action) {
    if let Action::SetProject { sessions, project } = action {
        return file(c, state, sessions, project).await;
    }
    let labels = match &action {
        Action::SetLabels { node, session, set, remove } => {
            Some((node.clone(), session.clone(), set.clone(), remove.clone()))
        }
        _ => None,
    };
    let outcome = tokio::time::timeout(CALL, call(c, action)).await;
    match outcome {
        Ok(Ok(done)) => {
            if let Some((node, session, set, remove)) = labels {
                state.relabel(&node, &session, &set, &remove);
            }
            state.say(done, false)
        }
        Ok(Err(e)) => state.say(e, true),
        Err(_) => state.say("the hub did not answer in time", true),
    }
}

/// Carries out one action; Ok is what to tell the person, Err why it failed.
pub(super) async fn call(c: &mut Client, action: Action) -> Result<String, String> {
    let report = |r: Result<tonic::Response<CommandResponse>, tonic::Status>, done: &str| match r {
        Ok(r) => {
            let r = r.into_inner();
            if r.ok {
                Ok(if r.note.is_empty() { done.to_string() } else { format!("{done}: {}", r.note) })
            } else {
                Err(r.error)
            }
        }
        Err(s) => Err(why(&s)),
    };
    let resolve = |node: String, pending: String, decision: resolution::Decision| ResolveRequest {
        node_id: node,
        resolution: Some(Resolution { pending_id: pending, decision: Some(decision) }),
    };
    match action {
        Action::Quit | Action::Reload | Action::FilterChanged => Ok(String::new()),
        Action::Open { .. } | Action::OpenAgent { .. } | Action::Close => Ok(String::new()),
        Action::Activate { .. } | Action::Older | Action::JumpPrompt { .. } => Ok(String::new()),
        Action::Unqueue { node, session, id, send } => {
            let req = UnqueueRequest { node_id: node, session_id: session, queued_id: id, send };
            report(c.unqueue(req).await, if send { "sent now" } else { "dropped" })
        }
        Action::TaskOutput { .. }
        | Action::EditDraft
        | Action::SetProject { .. }
        | Action::Copy { .. }
        | Action::CopyPreview
        | Action::SelectPreview
        | Action::CopyRow { .. }
        | Action::SelectFrom { .. } => Ok(String::new()),
        Action::SetLabels { node, session, set, remove } => {
            let req = SetLabelsRequest { node_id: node, session_id: session, set: set.into_iter().collect(), remove };
            report(c.set_labels(req).await, "labels")
        }
        // These go through the core, in `act_with_hub`.
        Action::HistoryLoad { .. }
        | Action::StatsLoad
        | Action::Search { .. }
        | Action::Resume { .. }
        | Action::DeleteSession { .. }
        | Action::Health { .. }
        | Action::SetKeepAwake { .. }
        | Action::SetDefaultAccount { .. }
        | Action::SetExpiry { .. }
        | Action::SetAccountModel { .. } => Ok(String::new()),
        Action::StopTask { node, session, task } => {
            let req = StopTaskRequest { node_id: node, session_id: session, task_id: task };
            report(c.stop_task(req).await, "stopping it")
        }
        Action::SetPermissionMode { node, session, mode } => {
            let req = SetPermissionModeRequest { node_id: node, session_id: session, mode: mode.clone() };
            report(c.set_permission_mode(req).await, &format!("now {mode}"))
        }
        Action::Fork { node, session, to, cwd, prompt, model, token } => {
            let req = ForkRequest {
                node_id: node,
                session_id: session,
                to_node_id: to,
                cwd,
                create: true,
                prompt,
                model,
                claude_token: token,
                ..Default::default()
            };
            match c.fork(req).await {
                Ok(r) => {
                    let r = r.into_inner();
                    if r.ok {
                        let id = &r.session_id[..r.session_id.len().min(8)];
                        Ok(if r.note.is_empty() {
                            format!("forked as {id}")
                        } else {
                            format!("forked as {id}: {}", r.note)
                        })
                    } else {
                        Err(r.error)
                    }
                }
                Err(s) => Err(why(&s)),
            }
        }
        Action::SwitchAccount { node, session, account } => {
            let req = SwitchAccountRequest { node_id: node, session_id: session, claude_token: account.clone() };
            report(c.switch_account(req).await, &format!("now under {account}"))
        }
        Action::SetModel { node, session, model, effort } => {
            let req = SetModelRequest { node_id: node, session_id: session, model: model.clone(), effort };
            report(c.set_model(req).await, &format!("now {model}"))
        }
        Action::Allow { node, pending } => {
            let req = resolve(node, pending, resolution::Decision::Allow(Default::default()));
            report(c.resolve(req).await, "allowed")
        }
        Action::Deny { node, pending, message } => {
            let req = resolve(node, pending, resolution::Decision::Deny(Deny { message }));
            report(c.resolve(req).await, "denied")
        }
        Action::AnswerQuestion { node, session, answers } => {
            let map: HashMap<String, AnswerValue> =
                answers.into_iter().map(|(q, values)| (q, AnswerValue { values })).collect();
            let req =
                AnswerQuestionRequest { node_id: node, session_id: session, answers: Some(Answers { answers: map }) };
            report(c.answer_question(req).await, "answered")
        }
        Action::Answer { node, pending, answers } => {
            let map: HashMap<String, AnswerValue> =
                answers.into_iter().map(|(q, values)| (q, AnswerValue { values })).collect();
            let req = resolve(node, pending, resolution::Decision::Answers(Answers { answers: map }));
            report(c.resolve(req).await, "answered")
        }
        Action::Prompt { node, session, text } => {
            let req = PromptRequest { node_id: node, session_id: session, text, attachments: Vec::new(), queue: false };
            report(c.prompt(req).await, "sent")
        }
        Action::Interrupt { node, session } => {
            let req = InterruptRequest { node_id: node, session_id: session, then_prompt: None };
            report(c.interrupt(req).await, "interrupted")
        }
        Action::Kill { node, session } => {
            let req = KillRequest { node_id: node, session_id: session };
            report(c.kill(req).await, "ended")
        }
        Action::Spawn { node, cwd, prompt, model, mode, token, project } => {
            let req = SpawnRequest {
                node_id: node,
                cwd,
                prompt,
                model,
                create: true,
                permission_mode: mode,
                profile: String::new(),
                claude_token: token,
                labels: [(PROJECT.to_string(), project)].into_iter().filter(|(_, p)| !p.is_empty()).collect(),
            };
            match c.spawn(req).await {
                Ok(r) => {
                    let r = r.into_inner();
                    if r.ok {
                        Ok(format!("started {}", &r.session_id[..r.session_id.len().min(8)]))
                    } else {
                        Err(r.error)
                    }
                }
                Err(s) => Err(why(&s)),
            }
        }
    }
}

/// Edits `text` in `$VISUAL`, `$EDITOR` or `vi`, as git does, in a temporary file; the text
/// as saved, without the newline editors add at the end (item 7).
pub(super) fn edit_in_editor(text: &str) -> anyhow::Result<String> {
    use anyhow::Context;
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|e| !e.trim().is_empty())
        .or_else(|| std::env::var("EDITOR").ok().filter(|e| !e.trim().is_empty()))
        .unwrap_or_else(|| "vi".into());
    // A file only this user can read, removed afterwards.
    let path = std::env::temp_dir().join(format!(
        "saarthi-prompt-{}-{}.md",
        std::process::id(),
        saarthi_node::outbox::now_ms()
    ));
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
        f.write_all(text.as_bytes())?;
    }
    struct Gone(std::path::PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let file = Gone(path);
    // Through the shell, so an editor with arguments (`code --wait`) works.
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(&file.0)
        .status()
        .with_context(|| format!("starting {editor}"))?;
    anyhow::ensure!(status.success(), "{editor} exited with {status}");
    let out = std::fs::read_to_string(&file.0)?;
    Ok(out.strip_suffix('\n').unwrap_or(&out).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_osc_52_and_passed_through_tmux() {
        assert_eq!(osc52("hi", false), vec!["\x1b]52;c;aGk=\x07".to_string()]);
        let both = osc52("hi", true);
        assert_eq!(both[1], "\x1bPtmux;\x1b\x1b]52;c;aGk=\x07\x1b\\");
    }
}
