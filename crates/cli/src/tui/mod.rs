//! `saarthi tui`: the hub in the terminal (ADR-0047, ADR-0083). Its home is a dashboard of
//! every node with its live sessions, the permission requests and questions waiting for a
//! person, and the Claude accounts' usage, kept current from the control service's `Watch`
//! stream; a key allows, denies or answers a request, prompts, interrupts or ends a session,
//! or starts a new one. Enter opens a session full screen: its conversation as the app shows
//! it, from the core's view of it (`saarthi_core::opened`, `rows`, `markdown`), live.

mod session;
mod state;
mod tokens;
mod view;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use saarthi_core::opened::{OpenedListener, OpenedSession, SentPrompt};
use saarthi_core::rows::RowKind;
use saarthi_core::{ContextUsage, ModelInUse, ModelTotals, QueuedPrompt};
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{AnswerValue, Answers, Deny, Resolution, resolution};
use tokio::sync::mpsc;

use crate::ctl::Client;
use state::{Action, Key, State};

/// How long one request to the hub may take before the dashboard gives up on it.
const CALL: Duration = Duration::from_secs(30);

/// What an open session's stream and its older pages report.
enum FromSession {
    Changed,
    Older(Result<bool, String>),
    Error(String),
    Model(ModelInUse),
    Context(ContextUsage),
    Usage(Vec<ModelTotals>),
    Queue(Vec<QueuedPrompt>),
}

/// Passes an open session's news to the event loop.
struct Listen(mpsc::UnboundedSender<FromSession>);

impl OpenedListener for Listen {
    fn on_changed(&self) {
        let _ = self.0.send(FromSession::Changed);
    }
    fn on_usage(&self, totals: Vec<ModelTotals>) {
        let _ = self.0.send(FromSession::Usage(totals));
    }
    fn on_context(&self, context: ContextUsage) {
        let _ = self.0.send(FromSession::Context(context));
    }
    fn on_queue(&self, queued: Vec<QueuedPrompt>) {
        let _ = self.0.send(FromSession::Queue(queued));
    }
    fn on_model(&self, model: ModelInUse) {
        let _ = self.0.send(FromSession::Model(model));
    }
    fn on_error(&self, message: String) {
        let _ = self.0.send(FromSession::Error(message));
    }
}

fn cost(totals: &[ModelTotals]) -> f64 {
    totals.iter().map(|t| t.cost_usd).sum()
}

/// The session open full screen and how to reach the hub for it: the core's client, made on
/// the first open.
#[derive(Default)]
struct Open {
    hub: Option<Arc<saarthi_core::Hub>>,
    session: Option<Arc<OpenedSession>>,
    /// The session the Agents tab previews, once its conversation is followed (item 12); the
    /// one the cursor rests on, being started; and a count that moves each time the preview
    /// changes, so a start overtaken by the cursor is dropped.
    preview: Option<((String, String), Arc<OpenedSession>)>,
    preview_want: Option<(String, String)>,
    preview_gen: Arc<std::sync::atomic::AtomicU64>,
}

/// How long the cursor rests on a session before its conversation is followed.
const PREVIEW_REST: Duration = Duration::from_millis(200);

/// A preview's start, finished in the background: the conversation followed, or why not.
struct PreviewReady {
    at: u64,
    key: (String, String),
    hub: Option<Arc<saarthi_core::Hub>>,
    got: Result<Arc<OpenedSession>, String>,
    /// Its usage by the accounts that served it (item 21), when the hub answered.
    usage: Option<state::AccountUsage>,
}

/// Follows the conversation of the session the Agents tab previews, and stops following the
/// last one (item 12). Nothing here waits: once the cursor has rested, a task reaches the
/// hub if it must, reads the session's cache and starts its stream, and hands the result
/// back (pre-review T17); a session the cursor only passes over is never read or written.
fn sync_preview(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    preview_tx: &mpsc::UnboundedSender<FromSession>,
    ready_tx: &mpsc::UnboundedSender<PreviewReady>,
    want: Option<(String, String)>,
) {
    if want == open.preview_want {
        return;
    }
    end_preview(open, false);
    open.preview_want = want.clone();
    let Some(key) = want else { return };
    let at = open.preview_gen.load(std::sync::atomic::Ordering::SeqCst);
    let (moves, preview_tx, ready_tx) = (open.preview_gen.clone(), preview_tx.clone(), ready_tx.clone());
    let (hub, address, token) = (open.hub.clone(), address.clone(), token.to_string());
    tokio::spawn(async move {
        tokio::time::sleep(PREVIEW_REST).await;
        let current = || moves.load(std::sync::atomic::Ordering::SeqCst) == at;
        if !current() {
            return;
        }
        let made = hub.is_none();
        let hub = match hub {
            Some(h) => h,
            None => match tokio::time::timeout(CALL, address.core_hub(&token)).await {
                Ok(Ok(h)) => h,
                Ok(Err(e)) => {
                    return drop(ready_tx.send(PreviewReady {
                        at,
                        key,
                        hub: None,
                        got: Err(format!("the hub: {e:#}")),
                        usage: None,
                    }));
                }
                Err(_) => {
                    return drop(ready_tx.send(PreviewReady {
                        at,
                        key,
                        hub: None,
                        got: Err("the hub did not answer".into()),
                        usage: None,
                    }));
                }
            },
        };
        let (node, session) = key.clone();
        let cache = cache_dir().map(|d| d.join(format!("{node}_{session}.json")).to_string_lossy().into_owned());
        let Ok(o) = tokio::task::spawn_blocking(move || OpenedSession::new(node, session, false, cache)).await else {
            return;
        };
        // A failed start is said, not left as "coming…" for ever (T18).
        let got = match tokio::time::timeout(CALL, o.start(hub.clone(), Arc::new(Listen(preview_tx)))).await {
            Ok(Ok(())) => Ok(o.clone()),
            Ok(Err(e)) => Err(format!("its conversation: {e}")),
            Err(_) => Err("its conversation: the hub did not answer".into()),
        };
        if !current() {
            o.stop();
            return;
        }
        // Its tokens by account: in (with the cache) and out.
        let usage = match tokio::time::timeout(CALL, hub.session_usage(key.0.clone(), key.1.clone())).await {
            Ok(Ok(st)) => {
                Some(st.groups.into_iter().map(|g| (g.key, g.input + g.cache_read + g.cache_write, g.output)).collect())
            }
            _ => None,
        };
        let _ = ready_tx.send(PreviewReady { at, key, hub: made.then_some(hub), got, usage });
    });
}

/// A preview's start come back: followed if the cursor still rests on it.
fn preview_ready(open: &mut Open, state: &mut State, r: PreviewReady) {
    if let Some(h) = r.hub {
        open.hub.get_or_insert(h);
    }
    let current = r.at == open.preview_gen.load(std::sync::atomic::Ordering::SeqCst)
        && open.preview_want.as_ref() == Some(&r.key);
    if current && let Some(u) = r.usage {
        state.preview_usage = Some((r.key.clone(), u));
    }
    match (r.got, current) {
        (Ok(o), true) => {
            o.apply();
            open.preview = Some((r.key, o));
        }
        (Ok(o), false) => o.stop(),
        (Err(e), true) => state.say(format!("the preview: {e}"), true),
        (Err(_), false) => {}
    }
}

/// Stops following the previewed session; what it holds goes to the cache off the loop, or
/// at once with `now` (before the same session opens full screen, or the TUI quits).
fn end_preview(open: &mut Open, now: bool) {
    open.preview_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    open.preview_want = None;
    if let Some((_, p)) = open.preview.take() {
        p.stop();
        if now {
            let _ = p.save();
        } else {
            tokio::task::spawn_blocking(move || {
                let _ = p.save();
            });
        }
    }
}

/// Where an open session's items are kept between runs: `$XDG_CACHE_HOME/saarthi/tui`, else
/// `~/.cache/saarthi/tui`.
fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let dir = base.join("saarthi").join("tui");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Where the Agents tab's filter is kept between runs, beside the sessions' cache.
fn filter_file() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("filter.json"))
}

/// What the watch task reports.
enum Watched {
    /// The stream is open: reload everything, then follow updates.
    Up,
    Update(Box<update::Body>),
    /// The stream ended; it is retried.
    Down(String),
}

pub async fn run(route: &crate::route::Route, token: &str) -> Result<()> {
    let hub = route;
    let mut c = route.client(token).await?;
    let mut state = State::new(&route.address);
    // The history's days are the person's, as their clock says now.
    state.offset_s = jiff::Zoned::now().offset().seconds();
    // The Agents tab's filter, as it was left.
    if let Some(f) = filter_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| saarthi_core::lists::filter_from_json(&t))
    {
        state.filter = f;
    }

    let (key_tx, mut keys) = mpsc::channel::<Option<Key>>(64);
    // Off while `$EDITOR` has the terminal (item 7): its keys are its own.
    let reading = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let reader = reading.clone();
    std::thread::spawn(move || {
        loop {
            if !reader.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            match event::poll(Duration::from_millis(100)) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(_) => return,
            }
            let key = match event::read() {
                Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => key(k.code, k.modifiers),
                Ok(Event::Resize(..)) => None,
                Ok(_) => continue,
                Err(_) => return,
            };
            if key_tx.blocking_send(key).is_err() {
                return;
            }
        }
    });

    let (watch_tx, mut watched) = mpsc::channel::<Watched>(256);
    tokio::spawn(watch(route.client(token).await?, watch_tx));

    let (session_tx, mut from_session) = mpsc::unbounded_channel::<FromSession>();
    let (preview_tx, mut from_preview) = mpsc::unbounded_channel::<FromSession>();
    let (ready_tx, mut preview_started) = mpsc::unbounded_channel::<PreviewReady>();
    let (loaded_tx, mut loaded) = mpsc::unbounded_channel::<Loaded>();
    let mut open = Open::default();

    let mut terminal = ratatui::init();
    let outcome = async {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        // Redraws a spinner while something loads; idle otherwise.
        let mut frame = tokio::time::interval(Duration::from_millis(120));
        let mut accounts = tokio::time::interval(Duration::from_secs(60));
        let mut models_at = 0i64;
        loop {
            sync_preview(hub, token, &mut open, &preview_tx, &ready_tx, state.preview_wanted());
            // The shells sheet's detail: what the shell under its cursor wrote (item 28).
            if let Some(key) = state.due_sheet(saarthi_node::outbox::now_ms()) {
                let (mut c, tx) = (c.clone(), loaded_tx.clone());
                tokio::spawn(async move {
                    let req = TaskOutputRequest { node_id: key.0.clone(), session_id: key.1.clone(), task_id: key.2.clone() };
                    let got = match tokio::time::timeout(CALL, c.task_output(req)).await {
                        Ok(Ok(r)) => {
                            let r = r.into_inner();
                            Ok((r.output, r.truncated))
                        }
                        Ok(Err(e)) => Err(e.message().to_string()),
                        Err(_) => Err("the hub did not answer in time".to_string()),
                    };
                    let _ = tx.send(Loaded::Sheet { key, got });
                });
            }
            let shown = open.session.clone();
            let previewed = open.preview.as_ref().map(|(_, o)| o.clone());
            terminal.draw(|f| view::draw(f, &state, shown.as_deref(), previewed.as_deref(), saarthi_node::outbox::now_ms()))?;
            tokio::select! {
                k = keys.recv() => match k {
                    Some(Some(k)) => match state.key(k) {
                        Some(Action::Quit) => return anyhow::Ok(()),
                        Some(Action::Reload) => {
                            reload_in_background(&c, &mut state, &loaded_tx);
                            if state.tab == state::Tab::History && state.history.query.is_empty() {
                                act_with_hub(hub, token, &mut open, &mut state, Action::HistoryLoad { more: false }, &loaded_tx).await;
                            }
                        }
                        Some(Action::FilterChanged) => {
                            if let Some(p) = filter_file() {
                                let _ = std::fs::write(p, saarthi_core::lists::filter_to_json(&state.filter));
                            }
                        }
                        Some(Action::TaskOutput { node, session, task }) => fetch_output(&c, &mut state, node, session, task, &loaded_tx),
                        // It may fetch a long conversation, for minutes: the hub says when it gives up.
                        Some(a @ Action::Fork { .. }) => {
                            state.say("forking…", false);
                            let (mut c, tx) = (c.clone(), loaded_tx.clone());
                            tokio::spawn(async move {
                                let _ = tx.send(Loaded::Forked(call(&mut c, a).await));
                            });
                        }
                        Some(Action::Copy { text, what }) => copy(&mut state, &text, &what),
                        Some(a @ (Action::CopyPreview | Action::SelectPreview | Action::CopyRow { .. } | Action::SelectFrom { .. })) => copy_from(&open, &mut state, a),
                        Some(a) if hub_action(&a) => {
                            let accounts = matches!(a, Action::SetExpiry { .. } | Action::SetAccountModel { .. });
                            // A resumed session that forked opens as the fork.
                            if let Some((node, session)) = act_with_hub(hub, token, &mut open, &mut state, a, &loaded_tx).await {
                                act_in_session(hub, token, &mut open, &mut state, Action::Open { node, session }, &session_tx).await;
                            }
                            if accounts && let Ok(t) = tokens(&mut c).await {
                                state.tokens = t;
                            }
                        }
                        Some(Action::EditDraft) => {
                            reading.store(false, std::sync::atomic::Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(150)).await;
                            ratatui::restore();
                            let draft = state.screen.as_ref().map(|sc| sc.draft.clone()).unwrap_or_default();
                            let edited = tokio::task::spawn_blocking(move || edit_in_editor(&draft)).await;
                            terminal = ratatui::init();
                            terminal.clear()?;
                            reading.store(true, std::sync::atomic::Ordering::SeqCst);
                            match edited {
                                Ok(Ok(text)) => {
                                    if let Some(sc) = state.screen.as_mut() {
                                        sc.draft = text;
                                        sc.draft_edited_ms = saarthi_node::outbox::now_ms();
                                    }
                                }
                                Ok(Err(e)) => state.say(format!("the editor: {e:#}"), true),
                                Err(e) => state.say(format!("the editor: {e}"), true),
                            }
                        }
                        Some(a) if session_action(&a) => {
                            let opening = matches!(a, Action::Open { .. });
                            // What is typed stays the session's draft when it closes.
                            if matches!(a, Action::Close) && let Some((node_id, session_id, text)) = state.draft_on_leaving() {
                                let req = SetDraftRequest { node_id, session_id, text };
                                if let Ok(Err(e)) = tokio::time::timeout(CALL, c.set_draft(req)).await {
                                    state.say(format!("the draft was not kept: {}", e.message()), true);
                                }
                            }
                            act_in_session(hub, token, &mut open, &mut state, a, &session_tx).await;
                            // The draft the hub keeps for it, typed here or on another client.
                            if opening && let Some((node, session)) = state.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone())) {
                                let req = GetDraftRequest { node_id: node, session_id: session };
                                if let Ok(Ok(d)) = tokio::time::timeout(CALL, c.get_draft(req)).await {
                                    state.apply_draft(d.into_inner(), saarthi_node::outbox::now_ms());
                                }
                            }
                        }
                        Some(a) => {
                            // A prompt to the open session shows as sent until the transcript has it.
                            let sent = match (&a, &open.session) {
                                (Action::Prompt { node, session, text }, Some(o))
                                    if state.screen.as_ref().is_some_and(|sc| &sc.node == node && &sc.session == session) =>
                                {
                                    Some((o.clone(), text.clone()))
                                }
                                _ => None,
                            };
                            perform(&mut c, &mut state, a).await;
                            if let Some((o, text)) = sent
                                && state.status.as_ref().is_some_and(|(_, error)| !error)
                            {
                                o.expect(SentPrompt { text, time_ms: saarthi_node::outbox::now_ms(), note: None, photos: 0 });
                            }
                        }
                        None => {}
                    },
                    Some(None) => {}
                    None => return Ok(()),
                },
                Some(l) = loaded.recv() => apply_loaded(&mut state, l),
                Some(r) = preview_started.recv() => preview_ready(&mut open, &mut state, r),
                // The previewed conversation moved on; the next drawing shows it.
                Some(m) = from_preview.recv() => {
                    if let (FromSession::Changed | FromSession::Older(_), Some((_, o))) = (m, &open.preview) {
                        o.apply();
                    }
                }
                m = from_session.recv() => match m {
                    Some(FromSession::Changed) => {
                        if let Some(o) = &open.session {
                            state.rows_changed(o.apply() as usize, 0);
                            // a question left open in it (item 26)
                            if let Some(sc) = state.screen.as_mut() {
                                sc.open_question = session::open_question(o);
                            }
                        }
                    }
                    Some(FromSession::Older(r)) => match (r, &open.session) {
                        (Ok(true), Some(o)) => {
                            let before = o.view().len() as usize;
                            let after = o.apply() as usize;
                            state.rows_changed(after, after.saturating_sub(before));
                        }
                        (Ok(_), _) => {}
                        (Err(e), _) => state.say(format!("older lines: {e}"), true),
                    },
                    Some(FromSession::Error(e)) => state.say(format!("the session's stream ended: {e}"), true),
                    Some(FromSession::Model(m)) => {
                        if let Some(sc) = &mut state.screen {
                            sc.model = Some((m.label, m.effort));
                        }
                    }
                    Some(FromSession::Context(c)) => {
                        if let Some(sc) = &mut state.screen {
                            sc.context = Some((c.used_tokens, c.max_tokens));
                        }
                    }
                    Some(FromSession::Usage(t)) => {
                        if let Some(sc) = &mut state.screen {
                            sc.cost = cost(&t);
                        }
                    }
                    Some(FromSession::Queue(q)) => {
                        if let Some(sc) = &mut state.screen {
                            sc.queued = q.into_iter().map(|p| (p.id, p.text)).collect();
                        }
                    }
                    None => {}
                },
                w = watched.recv() => match w {
                    Some(Watched::Up) => reload(&mut c, &mut state).await,
                    Some(Watched::Update(body)) => state.apply(*body),
                    Some(Watched::Down(why)) => {
                        state.linked = false;
                        state.say(format!("lost the hub: {why}"), true);
                    }
                    None => return Ok(()),
                },
                _ = accounts.tick() => {
                    if let Ok(t) = tokens(&mut c).await {
                        state.tokens = t;
                    }
                    let now = saarthi_node::outbox::now_ms();
                    if now - models_at >= MODELS_EVERY_MS {
                        models_at = now;
                        fetch_models(&c, &state, &loaded_tx);
                    }
                }
                _ = frame.tick(), if state.loading() => {}
                _ = tick.tick() => {
                    // What was typed, kept on the hub once typing pauses (item 7).
                    if let Some((node_id, session_id, text)) = state.draft_to_save(saarthi_node::outbox::now_ms()) {
                        let req = SetDraftRequest { node_id, session_id, text };
                        if let Ok(Err(e)) = tokio::time::timeout(CALL, c.set_draft(req)).await {
                            state.say(format!("the draft was not kept: {}", e.message()), true);
                        }
                    }
                    // A running shell's output, shown in full, moves on by itself.
                    if let Some(Action::TaskOutput { node, session, task }) = state.due_output(saarthi_node::outbox::now_ms()) {
                        fetch_output(&c, &mut state, node, session, task, &loaded_tx);
                    }
                }
            }
        }
    }
    .await;
    if let Some(o) = open.session.take() {
        o.stop();
        let _ = o.save();
    }
    end_preview(&mut open, true);
    ratatui::restore();
    outcome
}

/// The actions on the history, which go through the core.
fn hub_action(a: &Action) -> bool {
    matches!(
        a,
        Action::HistoryLoad { .. }
            | Action::StatsLoad
            | Action::Search { .. }
            | Action::Resume { .. }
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

/// What a load run in the background brought back, for the loop to apply: the history's
/// pages and searches, and the statistics, so the screen keeps answering keys while the hub
/// works (phase PHS-20261214-rk9bm8 item 9). `asked_gen` drops an answer overtaken by a newer
/// question.
enum Loaded {
    History {
        asked_gen: u64,
        more: bool,
        page: Result<Vec<saarthi_core::HistoryItem>, String>,
    },
    Search {
        asked_gen: u64,
        hits: Result<Vec<saarthi_core::SearchHit>, String>,
    },
    Stats {
        asked_gen: u64,
        data: Result<Box<saarthi_core::StatsInfo>, String>,
    },
    Output {
        node: String,
        session: String,
        task: String,
        got: Result<(String, bool), String>,
    },
    Reloaded(Box<Result<Snapshot, String>>),
    /// The output of the shell under the sheet's cursor, for its detail pane (item 28).
    Sheet {
        key: (String, String, String),
        got: Result<(String, bool), String>,
    },
    /// How a fork went: what to tell the person.
    Forked(Result<String, String>),
    /// Each account's models, for the pickers (ADR-0093); an account the hub could not list
    /// is left out.
    Models(std::collections::BTreeMap<String, Vec<saarthi_core::models::ModelInfo>>),
}

/// Applies a background load's answer, unless a newer question overtook it.
fn apply_loaded(state: &mut State, l: Loaded) {
    match l {
        Loaded::History { asked_gen, more, page } if asked_gen == state.history.asked_gen => match page {
            Ok(page) => state.history_page(page, more),
            Err(e) => {
                state.history.loading = false;
                state.history.error = Some(e);
            }
        },
        Loaded::Search { asked_gen, hits } if asked_gen == state.history.asked_gen => {
            state.history.loading = false;
            match hits {
                Ok(hits) => state.history.hits = hits,
                Err(e) => state.say(e, true),
            }
        }
        Loaded::Stats { asked_gen, data } if asked_gen == state.stats.asked_gen => {
            let st = &mut state.stats;
            st.loading = false;
            match data {
                Ok(d) => {
                    st.error = None;
                    st.data = Some(*d);
                }
                Err(e) => st.error = Some(e),
            }
        }
        Loaded::Output { node, session, task, got } => state.output_arrived(node, session, task, got),
        Loaded::Sheet { key, got } => state.sheet_arrived(key, got),
        Loaded::Models(m) if !m.is_empty() => state.models = m,
        Loaded::Forked(Ok(done)) => state.say(done, false),
        Loaded::Forked(Err(e)) => state.say(e, true),
        Loaded::Reloaded(got) => {
            state.reloading_since = None;
            let ok = got.is_ok();
            apply_all(state, *got);
            if ok {
                state.say("reloaded", false);
            }
        }
        _ => {}
    }
}

/// A call's outcome as the loop shows it, in time or not.
fn in_time<T, E: std::fmt::Display>(r: Result<Result<T, E>, tokio::time::error::Elapsed>) -> Result<T, String> {
    match r {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("the hub did not answer in time".into()),
    }
}

/// Loads, searches, resumes or deletes (phase item 9); a resume that forked names the fork.
/// Loads and searches run in the background and come back as [`Loaded`].
async fn act_with_hub(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    state: &mut State,
    action: Action,
    loaded: &mpsc::UnboundedSender<Loaded>,
) -> Option<(String, String)> {
    let hub = core_hub(address, token, open, state).await?;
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
            let (by, (_, days)) = (super::tui::state::STATS_BY[st.by], super::tui::state::STATS_RANGE[st.range]);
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
                return None;
            }
            state.history.loading = true;
            let asked_gen = state.history.asked_gen;
            let tx = loaded.clone();
            tokio::spawn(async move {
                let hits = in_time(tokio::time::timeout(CALL, hub.search(query, node, filter)).await);
                let _ = tx.send(Loaded::Search { asked_gen, hits });
            });
        }
        Action::Resume { node, session, prompt, account } => {
            match tokio::time::timeout(CALL, hub.resume(node.clone(), session, prompt, String::new(), account)).await {
                Ok(Ok(r)) if !r.session_id.is_empty() => {
                    state.say("its copies had diverged: it went on as a fork", false);
                    return Some((node, r.session_id));
                }
                Ok(Ok(r)) => state
                    .say(if r.note.is_empty() { "resumed".to_string() } else { format!("resumed: {}", r.note) }, false),
                Ok(Err(e)) => state.say(e.to_string(), true),
                Err(_) => state.say("no answer yet: it may still resume, so look before you ask again", true),
            }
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
    None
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

fn session_action(a: &Action) -> bool {
    matches!(
        a,
        Action::Open { .. } | Action::Close | Action::Activate { .. } | Action::Older | Action::JumpPrompt { .. }
    )
}

/// The actions on the session open full screen, which go through the core.
async fn act_in_session(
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
            if let Some(o) = open.session.take() {
                o.stop();
                let _ = o.save();
            }
            let cache = cache_dir().map(|d| d.join(format!("{node}_{session}.json")).to_string_lossy().into_owned());
            let o = OpenedSession::new(node.clone(), session.clone(), false, cache);
            state.open(&node, &session, o.view().len() as usize);
            if let Some(sc) = &mut state.screen {
                sc.cost = cost(&o.usage());
                sc.open_question = session::open_question(&o);
            }
            match tokio::time::timeout(CALL, o.start(hub, Arc::new(Listen(tx.clone())))).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => state.say(format!("the session: {e}"), true),
                Err(_) => state.say("the hub did not answer", true),
            }
            open.session = Some(o);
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

fn key(code: KeyCode, mods: KeyModifiers) -> Option<Key> {
    Some(match code {
        KeyCode::Char(c) if mods.contains(KeyModifiers::CONTROL) => Key::Ctrl(c),
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        _ => return None,
    })
}

/// Follows `Watch`, reconnecting every few seconds after it ends.
async fn watch(mut c: Client, tx: mpsc::Sender<Watched>) {
    loop {
        let why = match c.watch(WatchRequest::default()).await {
            Ok(stream) => {
                if tx.send(Watched::Up).await.is_err() {
                    return;
                }
                let mut stream = stream.into_inner();
                loop {
                    match stream.message().await {
                        Ok(Some(u)) => {
                            if let Some(body) = u.body
                                && tx.send(Watched::Update(Box::new(body))).await.is_err()
                            {
                                return;
                            }
                        }
                        Ok(None) => break "the hub closed the stream".to_string(),
                        Err(e) => break e.message().to_string(),
                    }
                }
            }
            Err(e) => e.message().to_string(),
        };
        if tx.send(Watched::Down(why)).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// How often the pickers' model lists are asked for again; the hub keeps each an hour.
const MODELS_EVERY_MS: i64 = 600_000;

/// Each account's models (ADR-0093), in the background: the accounts the hub showed, else the
/// first it lets this client see.
fn fetch_models(c: &Client, state: &State, tx: &mpsc::UnboundedSender<Loaded>) {
    let mut names: Vec<String> = state.tokens.iter().map(|t| t.name.clone()).collect();
    if names.is_empty() {
        names.push(String::new());
    }
    let (mut c, tx) = (c.clone(), tx.clone());
    tokio::spawn(async move {
        let mut got = std::collections::BTreeMap::new();
        for name in names {
            let req = ListModelsRequest { claude_token: name };
            if let Ok(Ok(r)) = tokio::time::timeout(CALL, c.list_models(req)).await {
                let r = r.into_inner();
                got.insert(r.claude_token, r.models.into_iter().map(Into::into).collect());
            }
        }
        let _ = tx.send(Loaded::Models(got));
    });
}

async fn tokens(c: &mut Client) -> Result<Vec<ClaudeToken>> {
    Ok(c.list_claude_tokens(ListClaudeTokensRequest {}).await?.into_inner().tokens)
}

/// Everything the dashboard shows, as the hub has it now.
struct Snapshot {
    nodes: Vec<Node>,
    sessions: Vec<saarthi_proto::event::v1::Session>,
    pending: Vec<(String, saarthi_proto::event::v1::PendingRequest)>,
    you: String,
    accounts: Vec<ClaudeToken>,
    draft: Option<saarthi_proto::control::v1::Draft>,
}

async fn fetch_all(c: &mut Client) -> Result<Snapshot, String> {
    let all = async {
        let listed = c.list_nodes(ListNodesRequest {}).await?.into_inner();
        let (nodes, you) = (listed.nodes, listed.you);
        let sessions = c
            .list_sessions(ListSessionsRequest { node_id: String::new(), include_ended: false, ..Default::default() })
            .await?
            .into_inner()
            .sessions;
        let pending = c
            .list_pending(ListPendingRequest {})
            .await?
            .into_inner()
            .pending
            .into_iter()
            .filter_map(|p| Some((p.node_id, p.request?)))
            .collect();
        anyhow::Ok((nodes, sessions, pending, you))
    };
    match tokio::time::timeout(CALL, all).await {
        Ok(Ok((nodes, sessions, pending, you))) => {
            // A hub without Claude tokens answers with none; an older one may not answer.
            let accounts = tokens(c).await.unwrap_or_default();
            // This person's new-session draft (item 7).
            let draft = c.get_draft(GetDraftRequest::default()).await.ok().map(|d| d.into_inner());
            Ok(Snapshot { nodes, sessions, pending, you, accounts, draft })
        }
        Ok(Err(e)) => Err(format!("{e:#}")),
        Err(_) => Err("the hub did not answer".into()),
    }
}

fn apply_all(state: &mut State, got: Result<Snapshot, String>) {
    match got {
        Ok(snap) => {
            state.you = snap.you;
            state.load(snap.nodes, snap.sessions, snap.pending, snap.accounts);
            if let Some(d) = snap.draft {
                state.apply_draft(d, saarthi_node::outbox::now_ms());
            }
        }
        Err(e) => state.say(e, true),
    }
}

/// Everything at once: after connecting and after a reconnect.
async fn reload(c: &mut Client, state: &mut State) {
    let got = fetch_all(c).await;
    apply_all(state, got);
}

/// Everything again on `r`, in the background, the status line turning while it comes.
fn reload_in_background(c: &Client, state: &mut State, tx: &mpsc::UnboundedSender<Loaded>) {
    if state.reloading_since.is_some() {
        return;
    }
    state.reloading_since = Some(saarthi_node::outbox::now_ms());
    let mut c = c.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let got = fetch_all(&mut c).await;
        let _ = tx.send(Loaded::Reloaded(Box::new(got)));
    });
}

/// Text to the clipboard by the terminal (item 13): OSC 52, which a terminal over ssh honours
/// too; inside tmux also passed through to the terminal outside, for a tmux that does not take
/// it itself (set-clipboard off) but lets it through (allow-passthrough on).
fn copy(state: &mut State, text: &str, what: &str) {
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
fn copy_from(open: &Open, state: &mut State, action: Action) {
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
            let (lines, _) = session::conversation_text(o);
            let at = lines.len().saturating_sub(1);
            state.select("the conversation", lines, at);
        }
        Action::CopyRow { row } => {
            let Some(o) = &open.session else { return };
            match o.view().rows(row as u32, 1).pop() {
                Some(r) => copy(state, &session::row_text(&r), "the row"),
                None => state.say("no row under the cursor", true),
            }
        }
        Action::SelectFrom { row } => {
            let Some(o) = &open.session else { return };
            let (lines, starts) = session::conversation_text(o);
            let at = starts.get(row).copied().unwrap_or(lines.len().saturating_sub(1));
            state.select("the conversation", lines, at);
        }
        _ => {}
    }
}

/// What a background shell wrote, fetched off the event loop (item 10): a slow node, or a
/// session that is slow to answer, never stops keys being read. Its answer opens over the
/// session, rather than as a line, if the person still waits for it.
fn fetch_output(
    c: &Client,
    state: &mut State,
    node: String,
    session: String,
    task: String,
    tx: &mpsc::UnboundedSender<Loaded>,
) {
    // The latest asked for wins: an earlier one still on its way is dropped when it comes
    // (pre-review T15). Following asks again only once the last has come (`due_output`).
    state.asked_output(&node, &session, &task);
    let mut c = c.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let req = TaskOutputRequest { node_id: node.clone(), session_id: session.clone(), task_id: task.clone() };
        let got = match tokio::time::timeout(CALL, c.task_output(req)).await {
            Ok(Ok(r)) => {
                let r = r.into_inner();
                Ok((r.output, r.truncated))
            }
            Ok(Err(e)) => Err(e.message().to_string()),
            Err(_) => Err("the hub did not answer in time".to_string()),
        };
        let _ = tx.send(Loaded::Output { node, session, task, got });
    });
}

async fn perform(c: &mut Client, state: &mut State, action: Action) {
    let outcome = tokio::time::timeout(CALL, call(c, action)).await;
    match outcome {
        Ok(Ok(done)) => state.say(done, false),
        Ok(Err(e)) => state.say(e, true),
        Err(_) => state.say("the hub did not answer in time", true),
    }
}

/// Carries out one action; Ok is what to tell the person, Err why it failed.
async fn call(c: &mut Client, action: Action) -> Result<String, String> {
    let report = |r: Result<tonic::Response<CommandResponse>, tonic::Status>, done: &str| match r {
        Ok(r) => {
            let r = r.into_inner();
            if r.ok {
                Ok(if r.note.is_empty() { done.to_string() } else { format!("{done}: {}", r.note) })
            } else {
                Err(r.error)
            }
        }
        Err(s) => Err(s.message().to_string()),
    };
    let resolve = |node: String, pending: String, decision: resolution::Decision| ResolveRequest {
        node_id: node,
        resolution: Some(Resolution { pending_id: pending, decision: Some(decision) }),
    };
    match action {
        Action::Quit | Action::Reload | Action::FilterChanged => Ok(String::new()),
        Action::Open { .. } | Action::Close | Action::Activate { .. } | Action::Older | Action::JumpPrompt { .. } => {
            Ok(String::new())
        }
        Action::Unqueue { node, session, id, send } => {
            let req = UnqueueRequest { node_id: node, session_id: session, queued_id: id, send };
            report(c.unqueue(req).await, if send { "sent now" } else { "dropped" })
        }
        Action::TaskOutput { .. }
        | Action::EditDraft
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
                Err(s) => Err(s.message().to_string()),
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
        Action::Spawn { node, cwd, prompt, model, mode, token } => {
            let req = SpawnRequest {
                node_id: node,
                cwd,
                prompt,
                model,
                create: true,
                permission_mode: mode,
                profile: String::new(),
                claude_token: token,
                labels: Default::default(),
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
                Err(s) => Err(s.message().to_string()),
            }
        }
    }
}

/// Edits `text` in `$VISUAL`, `$EDITOR` or `vi`, as git does, in a temporary file; the text
/// as saved, without the newline editors add at the end (item 7).
fn edit_in_editor(text: &str) -> anyhow::Result<String> {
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
