//! What is drawn over a tab or an open session: a question, a picker, a line of text.

use ratatui::Frame;
use ratatui::text::{Line, Span};
use saarthi_core::format::short_path;
use saarthi_core::quotas::quota_of_session;
use saarthi_core::vocabulary::mode_word;

use super::form::form_overlay;
use super::help::help;
use super::popup;
use super::shells::{name_of, shell_overlay, tasks_overlay};
use crate::tui::state::{Mode, Pick, Purpose, State};
use crate::tui::theme::{self as t, Ink};
use crate::tui::{prompt, session};

/// What fits in a sheet `width` wide, as [`popup`] draws it.
fn inside(f: &Frame, width: u16) -> usize {
    width.min(f.area().width.saturating_sub(4)).saturating_sub(4) as usize
}

/// A word or a line being typed, behind the prompt's mark, with the cursor at its end.
fn typed(text: &str) -> Vec<Line<'static>> {
    prompt::typed(text, "", 60, 10)
}

/// Why the prompt in a sheet stands there again.
fn not_taken(s: &State, node: &str, session: &str, width: usize) -> Vec<Line<'static>> {
    let why = s.drafts.get(&(node.to_string(), session.to_string())).and_then(|d| d.why.as_ref());
    why.map(|w| crate::tui::session::reason("not sent", w, width)).unwrap_or_default()
}

/// The session that a prompt in a sheet is for, as its own page has it where one types.
fn about(s: &State, node: &str, session: &str, width: usize, now_ms: i64) -> Vec<Line<'static>> {
    let its = s.live.sessions.get(session);
    let waiting: Vec<_> = s.waiting().iter().filter(|p| p.session_id == session).collect();
    let machine = s.live.nodes.get(node).map(|n| n.name.clone()).unwrap_or_default();
    let quota = its.and_then(|x| quota_of_session(&s.live.quotas, x));
    session::known(None, None, its, &machine, &waiting, quota.as_ref(), now_ms).in_a_sheet(width)
}

/// The choices of a picker, one a line.
fn choices(names: impl Iterator<Item = String>, at: usize, width: usize) -> Vec<Line<'static>> {
    names
        .enumerate()
        .map(|(k, name)| {
            let style = if k == at { t::strong() } else { t::text() };
            t::pick(k == at, Line::from(Span::styled(format!(" {name}"), style)), width)
        })
        .collect()
}

pub(super) fn overlay(f: &mut Frame, s: &State, now_ms: i64) {
    match s.mode() {
        Mode::Normal => {}
        Mode::Help { scroll } => help(f, s, *scroll),
        Mode::Input { purpose, text } => {
            let hint = if matches!(purpose, Purpose::Prompt { .. }) { "what next?" } else { "" };
            let (word, title) = match purpose {
                Purpose::Prompt { .. } => (Some(t::YOUR_PROMPT), "your prompt"),
                Purpose::Deny { .. } => (None, "deny, with a message for Claude (optional)"),
                Purpose::Search => (Some(t::HISTORY), "search every session"),
                Purpose::Expiry { .. } => (Some(t::ACCOUNTS), "token expires on (YYYY-MM-DD, or clear)"),
                Purpose::Labels { .. } => (None, "labels: key=value sets one, -key takes it off"),
            };
            let mut lines = prompt::typed(text, hint, inside(f, 70), 8);
            if let Purpose::Prompt { node, session } = purpose {
                lines.extend(not_taken(s, node, session, inside(f, 70)));
                lines.push(Line::from(""));
                lines.extend(about(s, node, session, inside(f, 70), now_ms));
                // How it stands where one types in the session itself, which one chooses once.
                lines.push(Line::from(vec![
                    Span::styled("  in the session this stands  ", t::dim()),
                    Span::styled(s.prompt_way.says(), t::soft()),
                    Span::styled("  tab", t::dim()),
                ]));
            }
            if let Purpose::Labels { node, session } = purpose {
                let have = s.labels_of(node, session);
                let have = if have.is_empty() { "none yet".to_string() } else { format!("now: {have}") };
                lines.push(Line::from(format!("  {have}")).ink(t::dim()));
            }
            let h = lines.len() as u16 + 1;
            popup(f, s, word, title, lines, 70, h.min(14));
        }
        Mode::ConfirmKill { session, .. } => {
            let name = s.live.sessions.get(session).map(|x| x.cwd.clone()).unwrap_or_default();
            let lines = vec![
                Line::from(short_path(&name)).ink(t::strong()),
                Line::from(""),
                Line::from("What it is doing stops; its conversation stays in the history.").ink(t::soft()),
            ];
            popup(f, s, None, "end this session?", lines, 66, 4);
        }
        // In an open session the question is asked in its box.
        Mode::Answer { .. } if s.screen.is_some() => {}
        Mode::Answer { questions, at, cursor, picks, own, .. } => {
            let width = 80.min(f.area().width.saturating_sub(4));
            let lines = crate::tui::session::question_lines(
                questions,
                *at,
                *cursor,
                picks,
                own,
                width.saturating_sub(4) as usize,
            );
            let height = lines.len() as u16 + 1;
            popup(f, s, Some(t::ASKS), "Claude asks", lines, width, height);
        }
        Mode::Model { session, at, effort, typed, modes, .. } => {
            model_overlay(f, s, session, (*at, *effort, typed), *modes)
        }
        Mode::Account { at, .. } => {
            let lines = choices(s.live.accounts.iter().map(|a| a.name.clone()), *at, inside(f, 60));
            let h = lines.len() as u16 + 1;
            popup(f, s, Some(t::ACCOUNTS), "run under", lines, 60, h);
        }
        Mode::Trust => super::trust::trust_overlay(f, s, now_ms),
        Mode::GoOn(g) => {
            let lines = choices(g.ways.iter().map(|w| g.says(w)), g.at, inside(f, 60));
            let h = lines.len() as u16 + 1;
            popup(f, s, None, "it goes on", lines, 60, h);
        }
        Mode::Resume { node, session, account, prompt } => {
            let choices = s.resume_choices();
            let name = choices.get(*account).map(|c| c.0.clone()).unwrap_or_default();
            let mut lines = vec![
                Line::from(vec![Span::styled("account  ", t::dim()), Span::styled(format!("‹ {name} ›"), t::strong())]),
                Line::from(""),
                Line::from("prompt (none resumes it idle)").ink(t::dim()),
            ];
            lines.extend(prompt::typed(prompt, "", inside(f, 70), 8));
            lines.extend(not_taken(s, node, session, inside(f, 70)));
            let h = lines.len() as u16 + 1;
            popup(f, s, None, "resume", lines, 70, h.min(14));
        }
        Mode::ConfirmDelete { node, session } => {
            let title = s
                .history
                .items
                .iter()
                .find(|h| &h.session.node_id == node && &h.session.id == session)
                .map(|h| if h.title.is_empty() { h.session.cwd.clone() } else { h.title.clone() })
                .unwrap_or_default();
            let lines = vec![
                Line::from(title).ink(t::strong()),
                Line::from(""),
                Line::from("The hub forgets it for good; Claude Code's own transcript on its machine stays.")
                    .ink(t::soft()),
            ];
            popup(f, s, None, "delete this session?", lines, 70, 6);
        }
        Mode::Filter { field, history, pick } => filter_overlay(f, s, *field, *history, pick.as_ref()),
        Mode::Project { sessions, query, at } => project_overlay(f, s, sessions, query, *at),
        Mode::DefaultAccount { node, at } => {
            let lines = choices(s.default_choices().into_iter().map(|c| c.0), *at, inside(f, 60));
            let name = s.live.nodes.get(node).map(|n| n.name.clone()).unwrap_or_default();
            let h = lines.len() as u16 + 1;
            popup(f, s, Some(t::ACCOUNTS), &format!("{name} starts sessions under"), lines, 60, h);
        }
        Mode::AccountModel { name, at } => {
            let room = f.area().height.saturating_sub(6) as usize;
            let lines = model_lines(&s.account_models(name), *at, *at, room, inside(f, 60));
            let h = lines.len() as u16 + 1;
            popup(f, s, Some(t::MODEL), &format!("{name} starts on"), lines, 60, h);
        }
        // Over the talk, which the session draws.
        Mode::Agents { .. } => {}
        Mode::Tasks { session, at, .. } => tasks_overlay(f, s, session, *at, now_ms),
        Mode::Select { title, lines, anchor, at, .. } => select_overlay(f, s, title, lines, *anchor, *at),
        Mode::Shell { session, task, .. } => shell_overlay(f, s, session, task, now_ms),
        Mode::StopShell { session, task, .. } => {
            let name = s.tasks(session).iter().find(|t| t.id == *task).map(name_of).unwrap_or_default();
            let lines = vec![
                Line::from(name).ink(t::strong()),
                Line::from(""),
                Line::from("It ends where it is; the session goes on.").ink(t::soft()),
            ];
            popup(f, s, None, "stop this shell?", lines, 66, 4);
        }
        Mode::New(form) => form_overlay(f, s, form),
    }
}

/// An open session's model and thinking effort.
fn model_overlay(
    f: &mut Frame,
    s: &State,
    session: &str,
    (at, effort, typed): (usize, usize, &str),
    modes: Option<(usize, bool)>,
) {
    let width = inside(f, 60);
    let room = f.area().height.saturating_sub(6) as usize;
    let mut lines = Vec::new();
    let asked = modes.is_some_and(|(_, sure)| sure);
    let of_modes = mode_lines(s, session, modes, width);
    if s.can(session, |c| c.models) {
        let here = modes.is_none();
        let (choices, unlisted) = s.session_models(session).unwrap_or_default();
        let mut under = Vec::new();
        let named = here && at >= choices.len();
        if s.session_models(session).is_none() {
            under.push(Line::from("  asking which there are…").ink(t::dim()));
        }
        if !unlisted.is_empty() {
            for mut l in prompt::typed(typed, "a model's name", width.saturating_sub(3), 1) {
                l.spans.insert(0, Span::raw(" "));
                if !named {
                    l.spans.retain(|s| s.content != t::CURSOR);
                }
                under.push(t::pick(named, l, width));
            }
            under.extend(crate::tui::session::wrap(&[(format!("  {unlisted}"), t::soft())], width, 2));
        }
        // the thinking effort, as Claude Code's /effort sets it (item 29), of those the
        // model takes (ADR-0093)
        if let Some(c) = choices.get(at) {
            under.push(Line::from(""));
            let mut spans = vec![Span::styled("  effort ", t::dim())];
            if c.efforts.is_empty() {
                spans.push(Span::styled(" none: this model does not think ", t::dim()));
            }
            for (k, e) in c.efforts.iter().enumerate() {
                let on = k == effort;
                spans.push(if here { t::mark(on) } else { Span::raw(" ") });
                let ink = if on { t::strong().patch(if here { t::chosen() } else { t::text() }) } else { t::soft() };
                spans.push(Span::styled(format!("{e} "), ink));
            }
            under.push(Line::from(spans));
        }
        // Where both have no room, the one that the cursor is not in is a line, or steps aside.
        let least = under.len() + choices.len().min(5);
        let fit = least + of_modes.len() <= room;
        let rest = room.saturating_sub(under.len() + if fit { of_modes.len() } else { 2 });
        if fit || here {
            let on = if here { at.min(choices.len()) } else { usize::MAX };
            lines = model_lines(choices, on, at, rest, width);
            lines.extend(under);
        }
        if !fit && here && !of_modes.is_empty() {
            let now = s.live.sessions.get(session).map(|x| mode_word(&x.permission_mode)).unwrap_or_default();
            lines.push(Line::from(""));
            lines.push(Line::from(format!("  permission mode  {now} ↓")).ink(t::dim()));
        }
        if fit || !here {
            lines.extend(of_modes);
        }
    } else {
        lines = of_modes;
    }
    if asked {
        lines.push(Line::from("  Every tool runs without asking, from now on: y if so.").ink(t::bad()));
    }
    let h = lines.len() as u16 + 1;
    popup(f, s, Some(t::MODEL), "reply with", lines, 60, h);
}

/// The modes that a session can be switched to, under a heading of their own; the one that it has is said where the cursor
/// is not among them.
fn mode_lines(s: &State, session: &str, at: Option<(usize, bool)>, width: usize) -> Vec<Line<'static>> {
    let modes = s.session_modes(session);
    if modes.is_empty() {
        return Vec::new();
    }
    let now = s.live.sessions.get(session).map(|x| x.permission_mode.clone()).unwrap_or_default();
    let head = t::heading(t::PERMISSION, None, Span::raw(""), t::soft(), t::edge(), width);
    let mut lines = vec![Line::from(""), head];
    lines.extend(t::hangs().then(|| Line::from("")));
    for (k, m) in modes.iter().enumerate() {
        let means = match m.value {
            "default" => "asks before each change",
            "acceptEdits" => "edits go ahead, the rest asks",
            "plan" => "reads and plans, changes nothing",
            "auto" => "the agent decides what is safe",
            _ => "every tool runs without asking",
        };
        let on = at.is_some_and(|(at, _)| at == k);
        let word = Span::styled(format!(" {:<14}", m.word), if on { t::strong() } else { t::text() });
        let mut line = vec![word, Span::styled(means, t::dim())];
        if m.value == now {
            line.push(Span::styled("  now", t::works()));
        }
        lines.push(t::pick(on, Line::from(line), width));
    }
    lines
}

/// What a list is filtered by, or a field's values.
fn filter_overlay(f: &mut Frame, s: &State, field: usize, history: bool, pick: Option<&Pick>) {
    let width = inside(f, 72);
    let mut lines = Vec::new();
    for (i, name) in crate::tui::state::FILTER_FIELDS.iter().enumerate() {
        let now = s.filter_field(i, history);
        let set = s.picked(i, history, "").into_iter().find(|c| c.0 == now);
        let label = set.as_ref().map(|c| c.1.clone()).unwrap_or_else(|| now.clone());
        let on = i == field;
        let mut spans = vec![
            Span::styled(format!(" {name:<12}"), if on { t::strong() } else { t::dim() }),
            Span::styled(label, if on { t::strong() } else { t::text() }),
        ];
        if let Some(Some(n)) = set.map(|c| c.2) {
            spans.push(Span::styled(format!("  keeps {n}"), t::dim()));
        }
        // While its values are picked from, the mark is with them.
        lines.push(t::pick(on && pick.is_none(), Line::from(spans), width));
    }
    lines.push(Line::from(""));
    match pick {
        // The field's values, narrowed by what is typed (item 14).
        Some(p) => {
            let choices = s.picked(field, history, &p.query);
            lines.extend(typed(&p.query));
            let start = p.at.saturating_sub(crate::tui::state::PICK_ROWS - 1);
            for (k, c) in choices.iter().enumerate().skip(start).take(crate::tui::state::PICK_ROWS) {
                let nothing = c.2 == Some(0);
                let style = if nothing {
                    t::dim()
                } else if k == p.at {
                    t::strong()
                } else {
                    t::text()
                };
                let mut spans = vec![Span::styled(format!(" {}", c.1), style)];
                if c.1 != c.0 && !c.0.is_empty() && c.0 != saarthi_core::lists::YOU {
                    spans.push(Span::styled(format!("  {}", c.0), t::dim()));
                }
                if let Some(n) = c.2 {
                    spans.push(Span::styled(if nothing { "  none".to_string() } else { format!("  {n}") }, t::dim()));
                }
                lines.push(t::pick(k == p.at, Line::from(spans), width));
            }
            let after = choices.len().saturating_sub(start + crate::tui::state::PICK_ROWS);
            if after > 0 {
                lines.push(Line::from(format!("  … {after} more: type to narrow")).ink(t::dim()));
            }
            if choices.is_empty() {
                lines.push(
                    Line::from(match field {
                        2 if !p.query.trim().is_empty() => "  nothing listed has it: ⏎ sets it as typed",
                        3 if p.query.contains('=') => "  nothing listed has it: ⏎ sets it as typed",
                        3 => "  nothing listed: a label is typed as key=value",
                        _ => "  nothing listed has it",
                    })
                    .ink(t::dim()),
                );
            }
        }
        None if history => {
            lines.push(Line::from("The machine, launcher and label ask the hub again;").ink(t::dim()));
            lines.push(Line::from("the repository keeps to what is loaded.").ink(t::dim()));
        }
        None => lines.push(Line::from("Requests of sessions it leaves out are left out too.").ink(t::dim())),
    }
    let h = lines.len() as u16 + 1;
    let title = if history { "show past sessions" } else { "show sessions" };
    popup(f, s, None, title, lines, 72, h);
}

/// What to file sessions under.
fn project_overlay(f: &mut Frame, s: &State, sessions: &[(String, String)], query: &str, at: usize) {
    let rows = s.project_rows(sessions, query);
    let width = inside(f, 72);
    let mut lines = typed(query);
    lines.push(Line::from(""));
    let start = at.saturating_sub(crate::tui::state::PICK_ROWS - 1);
    for (k, row) in rows.iter().enumerate().skip(start).take(crate::tui::state::PICK_ROWS) {
        let name = if row.name.is_empty() { "no project" } else { &row.name };
        let style = if k == at { t::strong() } else { t::text() };
        let mut spans = vec![Span::styled(format!(" {name}"), style)];
        if !row.note.is_empty() {
            spans.push(Span::styled(format!("  {}", row.note), t::dim()));
        }
        lines.push(t::pick(k == at, Line::from(spans), width));
    }
    let after = rows.len().saturating_sub(start + crate::tui::state::PICK_ROWS);
    if after > 0 {
        lines.push(Line::from(format!("  … {after} more: type to narrow")).ink(t::dim()));
    }
    if rows.is_empty() {
        lines.push(Line::from("  type a project's name").ink(t::dim()));
    }
    let title = match sessions.len() {
        1 => "which project is this session of?".to_string(),
        n => format!("which project are these {n} sessions of?"),
    };
    let h = lines.len() as u16 + 1;
    popup(f, s, None, &title, lines, 72, h);
}

/// Lines being selected to copy.
fn select_overlay(f: &mut Frame, s: &State, title: &str, lines: &[String], anchor: usize, at: usize) {
    // The snapshot, the selected lines marked; long lines cut here, copied whole.
    let area = f.area();
    let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(5));
    let rows = h.saturating_sub(1) as usize;
    let start = at.saturating_sub(rows / 2).min(lines.len().saturating_sub(rows));
    let (from, to) = (anchor.min(at), anchor.max(at));
    let room = w.saturating_sub(5) as usize;
    let shown: Vec<Line> = lines
        .iter()
        .enumerate()
        .skip(start)
        .take(rows)
        .map(|(k, l)| {
            // The mark at each line of it, the cursor's end the brighter.
            let on = (from..=to).contains(&k);
            let style = if k == at { t::strong() } else { t::text() };
            t::pick(on, Line::from(Span::styled(t::cut(l, room), style)), room + 1)
        })
        .collect();
    let n = to + 1 - from;
    popup(f, s, None, &format!("select from {title}, {n} line{}", if n == 1 { "" } else { "s" }), shown, w, h);
}

/// A model picker's lines (ADR-0093), the one under the cursor marked, each with what it
/// names; at most `room`, a window around the cursor when there are more.
fn model_lines(
    choices: &[saarthi_core::models::ModelChoice],
    on: usize,
    at: usize,
    room: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let room = room.max(3);
    let start = at.saturating_sub(room / 2).min(choices.len().saturating_sub(room));
    choices
        .iter()
        .enumerate()
        .skip(start)
        .take(room)
        .map(|(k, c)| {
            // One line each: one that went on under itself pushed the effort out of the sheet.
            let label = format!(" {:<18}", t::cut(&c.label, width.saturating_sub(3)));
            let detail = t::cut(&format!(" {}", c.detail), width.saturating_sub(label.chars().count() + 1).max(1));
            let label = Span::styled(label, if k == on { t::strong() } else { t::text() });
            t::pick(k == on, Line::from(vec![label, Span::styled(detail, t::dim())]), width)
        })
        .collect()
}
