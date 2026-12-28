//! What a key asked for, carried out: at the hub, in the open session, or on this machine.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use saarthi_core::opened::{OpenedSession, SentPrompt};
use saarthi_core::projects::PROJECT;
use saarthi_core::rows::RowKind;
use saarthi_core::{CoreError, DraftInfo, HealthPoint, Hub, SendWhen};
use tokio::sync::mpsc;

use super::CALL;
use super::loads::{Loaded, in_time};
use super::state::{Action, DraftKey, State};
use super::watch::{FromSession, Listen, Open, cache_dir, cost, end_preview};

/// What a tab shows, asked for beside the event loop; it comes back as [`Loaded`].
pub(super) fn loads(a: &Action) -> bool {
    matches!(
        a,
        Action::HistoryLoad { .. }
            | Action::StatsLoad
            | Action::Search { .. }
            | Action::LookAtFolder { .. }
            | Action::TrustFolder { .. }
    )
}

pub(super) fn load(hub: &Arc<Hub>, state: &mut State, action: Action, loaded: &mpsc::UnboundedSender<Loaded>) {
    let hub = hub.clone();
    let hf = &state.history.filter;
    let filter = saarthi_core::SessionFilter {
        launched_by: saarthi_core::lists::filter_launcher(hf, state.you.clone()),
        labels: hf.labels.clone(),
        ..Default::default()
    };
    let node = hf.node_id.clone();
    match action {
        Action::HistoryLoad { more } => {
            state.history.loading = true;
            state.history.asked_gen += 1;
            let asked_gen = state.history.asked_gen;
            if !more {
                count(&hub, state, node.clone(), String::new(), filter.clone(), loaded);
            }
            let from = if more { state.history.next.clone() } else { String::new() };
            let tx = loaded.clone();
            tokio::spawn(async move {
                let page = in_time(
                    tokio::time::timeout(CALL, hub.history(node, from, saarthi_core::lists::HISTORY_PAGE, filter))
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
            count(&hub, state, node.clone(), query.clone(), filter.clone(), loaded);
            let tx = loaded.clone();
            tokio::spawn(async move {
                let hits = in_time(tokio::time::timeout(CALL, hub.search(query, node, filter)).await);
                let _ = tx.send(Loaded::Search { asked_gen, hits });
            });
        }
        Action::LookAtFolder { at } => {
            let tx = loaded.clone();
            tokio::spawn(async move {
                let asked = hub.look_at_folder(at.node.clone(), at.cwd.clone(), at.harness.clone());
                let got = in_time(tokio::time::timeout(CALL, asked).await).map(|f| (f, false));
                let _ = tx.send(Loaded::Folder { at, got: Box::new(got), gave: None });
            });
        }
        Action::TrustFolder { at, seen } => {
            let tx = loaded.clone();
            tokio::spawn(async move {
                let gave = Some(!seen.is_empty());
                let asked = hub.trust_folder(at.node.clone(), at.cwd.clone(), at.harness.clone(), seen);
                let got = in_time(tokio::time::timeout(CALL, asked).await).map(|t| (t.folder, t.moved));
                let _ = tx.send(Loaded::Folder { at, got: Box::new(got), gave });
            });
        }
        _ => {}
    }
}

/// How many sessions the history's filter has at the hub, and each other choice in it.
fn count(
    hub: &Arc<Hub>,
    state: &mut State,
    node: String,
    query: String,
    filter: saarthi_core::SessionFilter,
    loaded: &mpsc::UnboundedSender<Loaded>,
) {
    let h = &mut state.history;
    h.counts = None;
    let of = h.filter.clone();
    let carried = h.items.iter().flat_map(|i| i.session.labels.keys().cloned());
    let keys: std::collections::BTreeSet<String> = of.labels.keys().cloned().chain(carried).collect();
    let project = saarthi_core::projects::PROJECT;
    let keys = std::iter::once(project.to_string()).chain(keys.into_iter().filter(|k| k != project)).take(16).collect();
    let (hub, tx) = (hub.clone(), loaded.clone());
    tokio::spawn(async move {
        let asked = tokio::time::timeout(CALL, hub.count_sessions(node, query.clone(), None, filter, keys)).await;
        if let Ok(Some(counts)) = in_time(asked) {
            let _ = tx.send(Loaded::Counted { of, query, counts });
        }
    });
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
async fn follow(o: &OpenedSession, hub: &Arc<Hub>, tx: &mpsc::UnboundedSender<FromSession>) {
    o.start(hub.clone(), Arc::new(Listen(tx.clone()))).await;
}

/// The actions on the session open full screen, which go through the core.
pub(super) async fn act_in_session(
    hub: &Arc<Hub>,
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
            for o in [open.session.take(), open.under.take()].into_iter().flatten() {
                o.stop();
                let _ = o.save();
            }
            state.under = None;
            let cache = cache_dir().map(|d| d.join(format!("{node}_{session}.json")).to_string_lossy().into_owned());
            let o = OpenedSession::new(session.clone(), false, cache);
            state.open(&node, &session, o.view().len() as usize);
            if let Some(sc) = &mut state.screen {
                sc.cost = cost(&o.usage());
                sc.open_question = super::session::open_question(&o);
                sc.prompt = o.view().stopped_prompt();
            }
            follow(&o, hub, tx).await;
            open.session = Some(o);
            ask_draft(hub, state, tx);
        }
        Action::OpenAgent { id } => {
            let Some(sc) = &state.screen else { return };
            let o = OpenedSession::of_agent(sc.session.clone(), id.clone(), false);
            // The session waits as it is, and goes on from there.
            if let Some(was) = open.session.replace(o.clone()) {
                was.stop();
                if sc.agent.is_none() {
                    open.under = Some(was);
                }
            }
            state.open_agent(&id);
            follow(&o, hub, tx).await;
        }
        Action::Close if open.under.is_some() => {
            if let Some(o) = open.session.take() {
                o.stop();
            }
            state.close_agent();
            open.session = open.under.take();
            if let Some(o) = &open.session {
                follow(o, hub, tx).await;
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
                Box::pin(act_in_session(hub, open, state, Action::OpenAgent { id }, tx)).await;
            } else if !sc.expanded.remove(&r.key) {
                sc.expanded.insert(r.key);
            }
        }
        Action::Older => {
            let Some(o) = open.session.clone() else { return };
            let hub = hub.clone();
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
                .or_else(|| {
                    state.live.sessions.get(&key.1).map(|s| s.last_reply.clone()).filter(|t| !t.trim().is_empty())
                });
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

/// Sends a prompt, a start, a resume or a fork, off the event loop: the box is free at once, and takes the text back when
/// the answer is that it was not taken, or when none comes.
pub(super) fn send(hub: &Arc<Hub>, state: &mut State, action: Action, tx: &mpsc::UnboundedSender<Loaded>) {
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
    let id = action.prompt().and_then(|(key, _)| Some(state.drafts.get(&key)?.request_id().to_string()));
    let (hub, tx, id) = (hub.clone(), tx.clone(), id.unwrap_or_default());
    tokio::spawn(async move {
        let mut went_on_as = None;
        let answer = async {
            Ok(match action.clone() {
                Action::Prompt { session, text, .. } => {
                    noted("sent", hub.prompt(session, text, SendWhen::Now, Vec::new(), id).await?.note)
                }
                Action::Resume { node, session, prompt, account } => {
                    let r = hub.resume(session, prompt, String::new(), account, id).await?;
                    if r.session_id.is_empty() {
                        noted("resumed", r.note)
                    } else {
                        went_on_as = Some((node, r.session_id));
                        "its copies had diverged: it went on as a fork".into()
                    }
                }
                Action::Spawn { node, cwd, prompt, model, mode, token, project, harness, profile } => {
                    let labels = [(PROJECT.to_string(), project)].into_iter().filter(|(_, p)| !p.is_empty()).collect();
                    let started = hub.spawn(saarthi_core::StartWith {
                        node_id: node,
                        cwd,
                        prompt,
                        model,
                        create: true,
                        permission_mode: mode,
                        profile,
                        claude_token: token,
                        labels,
                        harness,
                        request_id: id,
                    });
                    format!("started {}", short(&started.await?))
                }
                Action::Fork { session, to, cwd, prompt, model, token, .. } => {
                    let with = saarthi_core::ForkWith {
                        session_id: session,
                        to_node_id: to,
                        cwd,
                        create: true,
                        prompt,
                        model,
                        claude_token: token,
                        labels: HashMap::new(),
                    };
                    let r = hub.fork(with).await?;
                    noted(&format!("forked as {}", short(&r.session_id)), r.note)
                }
                _ => String::new(),
            })
        };
        let got = tokio::time::timeout(wait, answer).await.unwrap_or_else(|_| Err(NO_ANSWER.into()));
        let _ = tx.send(Loaded::Went { action, got: got.map_err(|Said(why)| why), went_on_as });
    });
}

/// What was done, with what the node said of it.
fn noted(done: &str, note: String) -> String {
    if note.is_empty() { done.to_string() } else { format!("{done}: {note}") }
}

fn short(session: &str) -> &str {
    &session[..session.len().min(8)]
}

/// It was sent, and nobody said how it went.
pub(super) const NO_ANSWER: &str = "no answer came, so it may have arrived";

/// Why something was not done, as the box says it.
struct Said(String);

impl From<&str> for Said {
    fn from(why: &str) -> Self {
        Self(why.into())
    }
}

impl From<CoreError> for Said {
    fn from(e: CoreError) -> Self {
        match e {
            CoreError::Unsure { .. } => NO_ANSWER.into(),
            e => Self(e.to_string()),
        }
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
pub(super) fn save_draft(hub: &Arc<Hub>, key: DraftKey, text: String, tx: &mpsc::UnboundedSender<Loaded>) {
    let (hub, tx) = (hub.clone(), tx.clone());
    tokio::spawn(async move {
        let got = in_time(tokio::time::timeout(CALL, hub.set_draft(key.1.clone(), text)).await);
        let _ = tx.send(Loaded::Kept { key, got: got.map(|d| d.updated_ms) });
    });
}

/// The draft the hub keeps for the open session when it has ended: of those that run it tells by itself.
fn ask_draft(hub: &Arc<Hub>, state: &mut State, tx: &mpsc::UnboundedSender<FromSession>) {
    let Some(key) = state.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone())) else { return };
    if state.live.sessions.contains_key(&key.1) {
        return;
    }
    let (hub, tx, asked) = (hub.clone(), tx.clone(), state.draft(&key).at());
    tokio::spawn(async move {
        if let Ok(d) = hub.get_draft(key.1.clone()).await {
            let _ = tx.send(FromSession::Draft(DraftInfo { node_id: key.0, session_id: key.1, ..d }, asked));
        }
    });
}

/// Carries out one action, beside the event loop: a link that is down is waited for, and no key with it.
pub(super) fn perform(hub: &Arc<Hub>, action: Action, tx: &mpsc::UnboundedSender<Loaded>) {
    let (hub, tx) = (hub.clone(), tx.clone());
    tokio::spawn(async move {
        let got = in_time(tokio::time::timeout(CALL, call(&hub, action.clone())).await);
        let _ = tx.send(Loaded::Done { action, got });
    });
}

/// How an action went.
pub(super) fn done(state: &mut State, action: Action, got: Result<Did, String>) {
    let said = match got {
        Ok(Did::Health(points)) => {
            if let Action::Health { node } = action {
                state.health.insert(node, points);
            }
            return;
        }
        Ok(Did::Said(said)) => said,
        Err(why) => return state.not_taken(&action, why),
    };
    state.answers.remove(&action.answers().unwrap_or_default());
    match action {
        Action::SetLabels { node, session, set, remove } => {
            state.relabel(&node, &session, &set, &remove);
            return state.say(noted(&said, state.labels_of(&node, &session)), false);
        }
        Action::SetProject { sessions, project } => {
            let (set, remove) = under(&project);
            sessions.iter().for_each(|(node, session)| state.relabel(node, session, &set, &remove));
        }
        // The node reports the switch in its next sample.
        Action::SetKeepAwake { node, .. } => drop(state.health.remove(&node)),
        Action::DeleteSession { session, .. } => {
            state.history.items.retain(|h| h.session.id != session);
            state.history.hits.retain(|h| h.session.id != session);
        }
        _ => {}
    }
    state.say(said, false);
}

/// Labels to set and to take off, to file a session under a project, or under none.
fn under(project: &str) -> (Vec<(String, String)>, Vec<String>) {
    match project.is_empty() {
        true => (Vec::new(), vec![PROJECT.to_string()]),
        false => (vec![(PROJECT.to_string(), project.to_string())], Vec::new()),
    }
}

/// What came of an action: words for the person, or what they asked to see.
pub(super) enum Did {
    Said(String),
    Health(Vec<HealthPoint>),
}

/// Carries out one action; Ok is what to tell the person.
async fn call(hub: &Hub, action: Action) -> Result<Did, CoreError> {
    let map = |answers: Vec<(String, Vec<String>)>| -> HashMap<String, Vec<String>> { answers.into_iter().collect() };
    Ok(Did::Said(match action {
        Action::Unqueue { session, id, send, .. } => match (hub.unqueue(session, id, send).await?, send) {
            (false, _) => "it was no longer queued".into(),
            (true, true) => "sent now".into(),
            (true, false) => "dropped".into(),
        },
        Action::SetLabels { session, set, remove, .. } => {
            hub.set_labels(vec![session], set.into_iter().collect(), remove).await?;
            "labels".into()
        }
        Action::StopTask { session, task, .. } => noted("stopping it", hub.stop_task(session, task).await?),
        Action::SetPermissionMode { session, mode, .. } => {
            noted(&format!("now {mode}"), hub.set_permission_mode(session, mode).await?)
        }
        Action::SwitchAccount { session, account, .. } => {
            noted(&format!("now under {account}"), hub.switch_account(session, account).await?)
        }
        Action::SendAgain { session, refused, text, most, account } => {
            noted("sent again", hub.send_again(session, refused, text, most, account).await?.note)
        }
        Action::RaiseQuota { quota, most } => {
            hub.raise_quota(quota, most).await?;
            "the quota is raised".into()
        }
        Action::SetModel { session, model, effort, .. } => {
            noted(&format!("now {model}"), hub.set_model(session, model, effort).await?)
        }
        Action::Allow { pending, .. } => {
            hub.allow(pending).await?;
            "allowed".into()
        }
        Action::Deny { pending, message, .. } => {
            hub.deny(pending, message).await?;
            "denied".into()
        }
        Action::AnswerQuestion { session, answers, .. } => {
            hub.answer_question(session, map(answers)).await?;
            "answered".into()
        }
        Action::Answer { pending, answers, .. } => {
            hub.answer(pending, map(answers)).await?;
            "answered".into()
        }
        Action::Interrupt { session, .. } => {
            hub.interrupt(session).await?;
            "interrupted".into()
        }
        Action::Kill { session, .. } => {
            hub.kill(session).await?;
            "ended".into()
        }
        Action::SetProject { sessions, project } => {
            let (set, remove) = under(&project);
            let n = if sessions.len() == 1 { "1 session".to_string() } else { format!("{} sessions", sessions.len()) };
            hub.set_labels(sessions.into_iter().map(|(_, s)| s).collect(), set.into_iter().collect(), remove).await?;
            if project.is_empty() { format!("{n} in no project") } else { format!("{n} in {project}") }
        }
        Action::Health { node } => {
            return Ok(Did::Health(hub.health(node, saarthi_node::outbox::now_ms() - 3_600_000).await?));
        }
        Action::SetKeepAwake { node, on } => {
            noted(if on { "keep awake on" } else { "keep awake off" }, hub.set_keep_awake(node, on).await?)
        }
        Action::SetDefaultAccount { node, name } => {
            hub.set_default_claude_token(node, name.clone(), String::new()).await?;
            if name.is_empty() { "now on its own login".into() } else { format!("now under {name}") }
        }
        Action::SetExpiry { name, expires_ms } => {
            hub.set_claude_token_expiry(name, expires_ms).await?;
            if expires_ms == 0 { "expiry estimated again" } else { "expiry set" }.into()
        }
        Action::SetAccountModel { name, model } => {
            hub.set_claude_token_model(name, model.clone()).await?;
            if model.is_empty() { "Claude Code's own default".into() } else { format!("starts on {model}") }
        }
        Action::DeleteSession { session, .. } => {
            hub.delete_session(session).await?;
            "deleted".into()
        }
        // The rest is done where it is asked for.
        _ => String::new(),
    }))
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
