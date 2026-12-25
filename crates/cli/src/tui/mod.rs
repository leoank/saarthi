//! `saarthi tui`: the hub in the terminal (ADR-0047, ADR-0083). Its home is a dashboard of
//! every node with its live sessions, the permission requests and questions waiting for a
//! person, and the Claude accounts' usage, kept current from the control service's `Watch`
//! stream; a key allows, denies or answers a request, prompts, interrupts or ends a session,
//! or starts a new one. Enter opens a session full screen: its conversation as the app shows
//! it, from the core's view of it (`saarthi_core::opened`, `rows`, `markdown`), live.

mod actions;
mod ask;
mod loads;
#[cfg(test)]
mod prompts;
mod session;
mod state;
mod theme;
mod tokens;
mod view;
mod watch;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use saarthi_proto::control::v1::*;
use tokio::sync::mpsc;

use actions::{
    act_in_session, act_with_hub, arrived, ask_draft, copy, copy_from, edit_in_editor, follow, hub_action, perform,
    save_draft, send, session_action, went,
};
use loads::{
    Loaded, MODELS_EVERY_MS, apply_loaded, fetch_models, fetch_output, fetch_projects, reload, reload_in_background,
    tokens,
};
use state::{Action, Key, State};
use watch::{
    FromSession, Open, PreviewReady, Watched, cache_dir, cost, end_preview, preview_ready, sync_preview, watch,
};

/// How long one request to the hub may take before the dashboard gives up on it.
const CALL: Duration = Duration::from_secs(30);

/// Where the Agents tab's filter is kept between runs, beside the sessions' cache.
fn filter_file() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("filter.json"))
}

/// How it looks, where `ctl.toml` or the environment says so (ADR-0106).
pub struct Looks {
    pub theme: Option<String>,
    /// The headings' Hindi, where the terminal can draw it.
    pub hindi: bool,
}

pub async fn run(route: &crate::route::Route, token: &str, looks: Looks) -> Result<()> {
    // A theme that is none is said before anything is asked of the hub.
    let depth = theme::depth(|name| std::env::var(name).ok());
    theme::Look::of(looks.theme.as_deref(), looks.hindi, depth, Default::default())?;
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

    let (watch_tx, mut watched) = mpsc::channel::<Watched>(256);
    tokio::spawn(watch(route.client(token).await?, watch_tx));

    let (session_tx, mut from_session) = mpsc::unbounded_channel::<FromSession>();
    let (preview_tx, mut from_preview) = mpsc::unbounded_channel::<FromSession>();
    let (ready_tx, mut preview_started) = mpsc::unbounded_channel::<PreviewReady>();
    let (loaded_tx, mut loaded) = mpsc::unbounded_channel::<Loaded>();
    let mut open = Open::default();

    let mut terminal = start();
    // Before anything reads the keys, as the answers come where they do.
    theme::set(theme::Look::of(looks.theme.as_deref(), looks.hindi, depth, ask::ask())?);
    let (key_tx, mut keys) = mpsc::channel::<Input>(64);
    // Off while `$EDITOR` has the terminal (item 7): its keys are its own.
    let reading = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let reader = reading.clone();
    std::thread::spawn(move || {
        // An answer of the terminal's that came late is typed text by then, and an `a` in it would allow a request.
        let (began, mut answer) = (std::time::Instant::now(), false);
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
                Ok(Event::Key(k))
                    if k.modifiers.contains(KeyModifiers::ALT)
                        && k.code == KeyCode::Char(']')
                        && began.elapsed().as_secs() < 10 =>
                {
                    answer = true;
                    continue;
                }
                Ok(Event::Key(k)) if answer => {
                    let ends = matches!(k.code, KeyCode::Char('\\' | 'g') if !k.modifiers.is_empty());
                    answer = !ends && k.code != KeyCode::Esc;
                    continue;
                }
                Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => {
                    key(k.code, k.modifiers).map_or(Input::Redraw, Input::Key)
                }
                Ok(Event::Paste(text)) => Input::Paste(text),
                Ok(Event::Resize(..)) => Input::Redraw,
                Ok(_) => continue,
                Err(_) => return,
            };
            if key_tx.blocking_send(key).is_err() {
                return;
            }
        }
    });

    let outcome = async {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        // Redraws a spinner while something loads; idle otherwise.
        let mut frame = tokio::time::interval(Duration::from_millis(120));
        let mut accounts = tokio::time::interval(Duration::from_secs(60));
        let mut models_at = 0i64;
        // Since when the person wants to leave, while a prompt or a draft is still on its way.
        let mut leaving: Option<std::time::Instant> = None;
        loop {
            if leaving.is_some_and(|at| !state.unfinished() || at.elapsed() > CALL) {
                return Ok(());
            }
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
                    Some(Input::Paste(text)) => state.paste(&text),
                    Some(Input::Key(k)) => match state.key(k) {
                        Some(Action::Quit) if leaving.is_some() || !state.unfinished() => return anyhow::Ok(()),
                        Some(Action::Quit) => {
                            leaving = Some(std::time::Instant::now());
                            state.say("sending what is on its way; again leaves at once", false);
                        }
                        Some(Action::Reload) => {
                            reload_in_background(&c, &mut state, &loaded_tx);
                            fetch_projects(&c, &loaded_tx);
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
                        Some(a) if a.prompt().is_some() => send(&c, &mut state, a, &loaded_tx),
                        Some(Action::Copy { text, what }) => copy(&mut state, &text, &what),
                        Some(a @ (Action::CopyPreview | Action::SelectPreview | Action::CopyRow { .. } | Action::SelectFrom { .. })) => copy_from(&open, &mut state, a),
                        Some(a) if hub_action(&a) => {
                            let accounts = matches!(a, Action::SetExpiry { .. } | Action::SetAccountModel { .. });
                            act_with_hub(hub, token, &mut open, &mut state, a, &loaded_tx).await;
                            if accounts && let Ok(t) = tokens(&mut c).await {
                                state.tokens = t;
                            }
                        }
                        Some(Action::EditDraft) => {
                            reading.store(false, std::sync::atomic::Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(150)).await;
                            end();
                            let draft = state.boxed().text;
                            let edited = tokio::task::spawn_blocking(move || edit_in_editor(&draft)).await;
                            terminal = start();
                            terminal.clear()?;
                            reading.store(true, std::sync::atomic::Ordering::SeqCst);
                            match edited {
                                Ok(Ok(text)) => {
                                    if let Some(key) = state.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone())) {
                                        let d = state.draft(&key);
                                        d.text = text;
                                        d.typed(saarthi_node::outbox::now_ms());
                                    }
                                }
                                Ok(Err(e)) => state.say(format!("the editor: {e:#}"), true),
                                Err(e) => state.say(format!("the editor: {e}"), true),
                            }
                        }
                        Some(a) if session_action(&a) => {
                            let opening = matches!(a, Action::Open { .. });
                            act_in_session(hub, token, &mut open, &mut state, a, &session_tx).await;
                            if opening {
                                ask_draft(&mut c, &mut state).await;
                            }
                        }
                        Some(a) => perform(&mut c, &mut state, a).await,
                        None => {}
                    },
                    Some(Input::Redraw) => {}
                    None => return Ok(()),
                },
                Some(l) = loaded.recv() => match l {
                    Loaded::Went { action, got, went_on_as } => {
                        // What did not go stands in its box again: that is no moment to leave.
                        if got.is_err() {
                            leaving = None;
                        }
                        let here = state.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone()));
                        let stayed = here.is_none() || here == action.prompt().map(|(key, _)| key);
                        went(&open, &mut state, action, got);
                        if let Some(o) = &open.session {
                            arrived(o, &mut state);
                        }
                        // A resumed session that forked opens as the fork.
                        if let Some((node, session)) = went_on_as && stayed {
                            act_in_session(hub, token, &mut open, &mut state, Action::Open { node, session }, &session_tx).await;
                        }
                    }
                    l => apply_loaded(&mut state, l),
                },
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
                            state.heard_of(o.agents());
                            // a question left open in it (item 26)
                            if let Some(sc) = state.screen.as_mut() {
                                sc.open_question = session::open_question(o);
                            }
                            arrived(o, &mut state);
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
                        if let Some(o) = &open.session {
                            arrived(o, &mut state);
                        }
                    }
                    None => {}
                },
                w = watched.recv() => match w {
                    Some(Watched::Up) => {
                        reload(&mut c, &mut state).await;
                        ask_draft(&mut c, &mut state).await;
                        // The open conversation's stream went with the link.
                        if let (Some(o), Some(hub)) = (open.session.clone(), open.hub.clone()) {
                            follow(&o, hub, &mut state, &session_tx).await;
                        }
                        state.drafts.values_mut().for_each(|d| d.linked());
                        fetch_projects(&c, &loaded_tx);
                    }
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
                    while state.linked && let Some((key, text)) = state.draft_to_save(saarthi_node::outbox::now_ms()) {
                        save_draft(&c, key, text, &loaded_tx);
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
    for o in [open.session.take(), open.under.take()].into_iter().flatten() {
        o.stop();
        let _ = o.save();
    }
    end_preview(&mut open, true);
    end();
    outcome
}

/// What the terminal gave: a key, a text pasted whole, or a reason to draw again.
enum Input {
    Key(Key),
    Paste(String),
    Redraw,
}

/// The terminal for the dashboard. A paste comes as one text: as keys, each of its line ends would be an
/// Enter and send what stands before it.
fn start() -> ratatui::DefaultTerminal {
    let terminal = ratatui::init();
    let _ = ratatui::crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste);
    terminal
}

fn end() {
    let _ = ratatui::crossterm::execute!(std::io::stdout(), event::DisableBracketedPaste);
    ratatui::restore();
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
