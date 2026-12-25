//! What is drawn over a tab or an open session: a question, a picker, a line of text.

use ratatui::Frame;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use saarthi_core::format::short_path;

use super::form::form_overlay;
use super::help::help;
use super::shells::{output_overlay, tasks_overlay};
use super::{ACCENT, SELECTED, popup};
use crate::tui::state::{Mode, Pick, Purpose, State};

pub(super) fn overlay(f: &mut Frame, s: &State, now_ms: i64) {
    match s.mode() {
        Mode::Normal => {}
        Mode::Help { scroll } => help(f, s, *scroll),
        Mode::Input { purpose, text } => {
            let title = match purpose {
                Purpose::Prompt { .. } => "Prompt",
                Purpose::Deny { .. } => "Deny, with a message for Claude (optional)",
                Purpose::Search => "Search every session",
                Purpose::Expiry { .. } => "Token expires on (YYYY-MM-DD, or clear)",
                Purpose::Labels { .. } => "Labels: key=value sets one, -key takes it off",
            };
            let mut lines: Vec<Line> = text.split('\n').map(|l| Line::from(l.to_string())).collect();
            if let Some(last) = lines.last_mut() {
                last.push_span(Span::raw("▏"));
            }
            if let Purpose::Labels { node, session } = purpose {
                let have = s.labels_of(node, session);
                lines.push(
                    Line::from(if have.is_empty() { "none yet".to_string() } else { format!("now: {have}") }).dim(),
                );
            }
            let h = lines.len() as u16 + 2;
            popup(f, title, lines, 70, h.min(14));
        }
        Mode::ConfirmKill { node, session } => {
            let name = s.sessions.get(&(node.clone(), session.clone())).map(|x| x.cwd.clone()).unwrap_or_default();
            popup(
                f,
                "End this session?",
                vec![
                    Line::from(short_path(&name)),
                    Line::from(""),
                    Line::from("y ends it; any other key keeps it").dim(),
                ],
                60,
                5,
            );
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
                width.saturating_sub(2) as usize,
            );
            let height = lines.len() as u16 + 2;
            popup(f, "Claude asks", lines, width, height);
        }
        Mode::Model { node, session, at, effort } => model_overlay(f, s, node, session, *at, *effort),
        Mode::Account { at, .. } => {
            let lines: Vec<Line> = s
                .tokens
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let line = Line::from(format!("{} {}", if k == *at { "▸" } else { " " }, t.name));
                    if k == *at { line.fg(ACCENT).bold() } else { line }
                })
                .collect();
            let h = lines.len() as u16 + 2;
            popup(f, "Run under", lines, 34, h);
        }
        Mode::Resume { account, prompt, .. } => {
            let choices = s.resume_choices();
            let name = choices.get(*account).map(|c| c.0.clone()).unwrap_or_default();
            let mut lines = vec![
                Line::from(vec![Span::raw("Account  ").dim(), Span::raw(format!("‹ {name} ›")).fg(ACCENT).bold()]),
                Line::from(""),
                Line::from("Prompt (none resumes it idle)").dim(),
            ];
            let mut typed: Vec<Line> = prompt.split('\n').map(|l| Line::from(l.to_string())).collect();
            if let Some(last) = typed.last_mut() {
                last.push_span(Span::raw("▏"));
            }
            lines.extend(typed);
            let h = lines.len() as u16 + 2;
            popup(f, "Resume", lines, 70, h.min(14));
        }
        Mode::ConfirmDelete { node, session } => {
            let title = s
                .history
                .items
                .iter()
                .find(|h| &h.session.node_id == node && &h.session.id == session)
                .map(|h| if h.title.is_empty() { h.session.cwd.clone() } else { h.title.clone() })
                .unwrap_or_default();
            popup(
                f,
                "Delete this session?",
                vec![
                    Line::from(title),
                    Line::from(""),
                    Line::from("The hub forgets it for good; Claude Code's own transcript on its machine stays.").dim(),
                    Line::from("y deletes it; any other key keeps it").dim(),
                ],
                70,
                8,
            );
        }
        Mode::Filter { field, history, pick } => filter_overlay(f, s, *field, *history, pick.as_ref()),
        Mode::Project { sessions, query, at } => project_overlay(f, s, sessions, query, *at),
        Mode::DefaultAccount { node, at } => {
            let lines: Vec<Line> = s
                .default_choices()
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let line = Line::from(format!("{} {}", if k == *at { "▸" } else { " " }, c.0));
                    if k == *at { line.fg(ACCENT).bold() } else { line }
                })
                .collect();
            let name = s.nodes.get(node).map(|n| n.name.clone()).unwrap_or_default();
            let h = lines.len() as u16 + 2;
            popup(f, &format!("{name} starts sessions under"), lines, 50, h);
        }
        Mode::AccountModel { name, at } => {
            let room = f.area().height.saturating_sub(6) as usize;
            let lines = model_lines(&s.model_choices(name), *at, room);
            let h = lines.len() as u16 + 2;
            popup(f, &format!("{name} starts on"), lines, 56, h);
        }
        // Beside the talk where there is room, which the session draws.
        Mode::Agents { at } if f.area().width < crate::tui::session::TEAM_FROM || s.under.is_some() => {
            let width = f.area().width.saturating_sub(4).min(76);
            let (lines, sight) = crate::tui::session::team_lines(&s.team(), Some(*at), width as usize - 2, now_ms);
            let height = (lines.len() as u16 + 1).min(f.area().height.saturating_sub(4));
            let skip = sight.end.saturating_sub(height as usize - 2);
            popup(f, "Agents", lines.into_iter().skip(skip).collect(), width, height);
        }
        Mode::Agents { .. } => {}
        Mode::Tasks { node, session, at } => tasks_overlay(f, s, node, session, *at, now_ms),
        Mode::Select { title, lines, anchor, at, .. } => select_overlay(f, title, lines, *anchor, *at),
        Mode::Output { node, session, task, text, truncated, back } => {
            output_overlay(f, s, (node, session, task), text, *truncated, *back, now_ms)
        }
        Mode::New(form) => form_overlay(f, s, form),
    }
}

/// An open session's model and thinking effort.
fn model_overlay(f: &mut Frame, s: &State, node: &str, session: &str, at: usize, effort: usize) {
    let choices = s.session_choices(node, session);
    let room = f.area().height.saturating_sub(8) as usize;
    let mut lines = model_lines(&choices, at, room);
    // the thinking effort, as Claude Code's /effort sets it (item 29), of those the
    // model takes (ADR-0093)
    lines.push(Line::from(""));
    let mut spans = vec![Span::raw("effort ").dim()];
    let efforts = choices.get(at).map(|c| c.efforts.clone()).unwrap_or_default();
    if efforts.is_empty() {
        spans.push(Span::raw(" none: this model does not think ").dim());
    }
    for (k, e) in efforts.iter().enumerate() {
        let s = Span::raw(format!(" {e} "));
        spans.push(if k == effort { s.fg(ACCENT).bold().reversed() } else { s.dim() });
    }
    lines.push(Line::from(spans));
    let h = lines.len() as u16 + 2;
    popup(f, "Reply with", lines, 56, h);
}

/// What a list is filtered by, or a field's values.
fn filter_overlay(f: &mut Frame, s: &State, field: usize, history: bool, pick: Option<&Pick>) {
    let mut lines = Vec::new();
    for (i, name) in crate::tui::state::FILTER_FIELDS.iter().enumerate() {
        let now = s.filter_field(i, history);
        let set = s.picked(i, history, "").into_iter().find(|c| c.0 == now);
        let label = set.as_ref().map(|c| c.1.clone()).unwrap_or_else(|| now.clone());
        let mut spans = vec![Span::raw(format!("{} {name:<12}", if i == field { "▸" } else { " " })), Span::raw(label)];
        if let Some(Some(n)) = set.map(|c| c.2) {
            spans.push(Span::raw(format!("  keeps {n}")).dim());
        }
        let line = Line::from(spans);
        lines.push(if i == field { line.fg(ACCENT).bold() } else { line });
    }
    lines.push(Line::from(""));
    match pick {
        // The field's values, narrowed by what is typed (item 14).
        Some(p) => {
            let choices = s.picked(field, history, &p.query);
            lines.push(Line::from(vec![Span::raw("  find ").dim(), Span::raw(format!("{}▏", p.query))]));
            let start = p.at.saturating_sub(crate::tui::state::PICK_ROWS - 1);
            for (k, c) in choices.iter().enumerate().skip(start).take(crate::tui::state::PICK_ROWS) {
                let mut spans = vec![Span::raw(if k == p.at { "  ▸ " } else { "    " }), Span::raw(c.1.clone())];
                if c.1 != c.0 && !c.0.is_empty() && c.0 != saarthi_core::lists::YOU {
                    spans.push(Span::raw(format!("  {}", c.0)).dim());
                }
                if let Some(n) = c.2 {
                    spans.push(Span::raw(format!("  {n}")).dim());
                }
                let line = Line::from(spans);
                lines.push(if k == p.at { line.fg(ACCENT).bold() } else { line });
            }
            let after = choices.len().saturating_sub(start + crate::tui::state::PICK_ROWS);
            if after > 0 {
                lines.push(Line::from(format!("    … {after} more: type to narrow")).dim());
            }
            if choices.is_empty() {
                lines.push(
                    Line::from(match field {
                        2 if !p.query.trim().is_empty() => "    nothing listed has it: ⏎ sets it as typed",
                        3 if p.query.contains('=') => "    nothing listed has it: ⏎ sets it as typed",
                        3 => "    nothing listed: a label is typed as key=value",
                        _ => "    nothing listed has it",
                    })
                    .dim(),
                );
            }
        }
        None if history => {
            lines.push(Line::from("The machine, launcher and label ask the hub again;").dim());
            lines.push(Line::from("the repository keeps to what is loaded.").dim());
        }
        None => lines.push(Line::from("Requests of sessions it leaves out are left out too.").dim()),
    }
    let h = lines.len() as u16 + 2;
    popup(f, if history { "Show past sessions" } else { "Show sessions" }, lines, 72, h);
}

/// What to file sessions under.
fn project_overlay(f: &mut Frame, s: &State, sessions: &[(String, String)], query: &str, at: usize) {
    let rows = s.project_rows(sessions, query);
    let mut lines = vec![Line::from(vec![Span::raw("  ").dim(), Span::raw(format!("{query}▏"))]), Line::from("")];
    let start = at.saturating_sub(crate::tui::state::PICK_ROWS - 1);
    for (k, row) in rows.iter().enumerate().skip(start).take(crate::tui::state::PICK_ROWS) {
        let name = if row.name.is_empty() { "no project" } else { &row.name };
        let mut spans = vec![Span::raw(if k == at { "▸ " } else { "  " }), Span::raw(name.to_string())];
        if !row.note.is_empty() {
            spans.push(Span::raw(format!("  {}", row.note)).dim());
        }
        let line = Line::from(spans);
        lines.push(if k == at { line.fg(ACCENT).bold() } else { line });
    }
    let after = rows.len().saturating_sub(start + crate::tui::state::PICK_ROWS);
    if after > 0 {
        lines.push(Line::from(format!("  … {after} more: type to narrow")).dim());
    }
    if rows.is_empty() {
        lines.push(Line::from("  type a project's name").dim());
    }
    lines.push(Line::from(""));
    lines.push(Line::from("type to find one or to name a new one · ⏎ files it · esc leaves it").dim());
    let title = match sessions.len() {
        1 => "Which project is this session of?".to_string(),
        n => format!("Which project are these {n} sessions of?"),
    };
    let h = lines.len() as u16 + 2;
    popup(f, &title, lines, 72, h);
}

/// Lines being selected to copy.
fn select_overlay(f: &mut Frame, title: &str, lines: &[String], anchor: usize, at: usize) {
    // The snapshot, the selected lines marked; long lines cut here, copied whole.
    let area = f.area();
    let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(4));
    let rows = h.saturating_sub(2) as usize;
    let start = at.saturating_sub(rows / 2).min(lines.len().saturating_sub(rows));
    let (from, to) = (anchor.min(at), anchor.max(at));
    let room = w.saturating_sub(4) as usize;
    let shown: Vec<Line> = lines
        .iter()
        .enumerate()
        .skip(start)
        .take(rows)
        .map(|(k, l)| {
            let cut = l.chars().count() > room;
            let text: String = if cut {
                format!("{}…", l.chars().take(room.saturating_sub(1)).collect::<String>())
            } else {
                l.clone()
            };
            let line = Line::from(vec![Span::raw(if k == at { "▸ " } else { "  " }).fg(ACCENT), Span::raw(text)]);
            if (from..=to).contains(&k) { line.bg(SELECTED).bold() } else { line }
        })
        .collect();
    let n = to + 1 - from;
    popup(f, &format!("Select from {title} · {n} line{}", if n == 1 { "" } else { "s" }), shown, w, h);
}

/// A model picker's lines (ADR-0093), the one under the cursor marked, each with what it
/// names; at most `room`, a window around the cursor when there are more.
fn model_lines(choices: &[saarthi_core::models::ModelChoice], at: usize, room: usize) -> Vec<Line<'static>> {
    let room = room.max(3);
    let start = at.saturating_sub(room / 2).min(choices.len().saturating_sub(room));
    choices
        .iter()
        .enumerate()
        .skip(start)
        .take(room)
        .map(|(k, c)| {
            let mark = if k == at { "▸" } else { " " };
            let line =
                Line::from(vec![Span::raw(format!("{mark} {:<18}", c.label)), Span::raw(c.detail.clone()).dim()]);
            if k == at { line.fg(ACCENT).bold() } else { line }
        })
        .collect()
}
