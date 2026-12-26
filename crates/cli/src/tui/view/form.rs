//! The form that starts a session, or forks one.

use ratatui::Frame;
use ratatui::text::{Line, Span};
use saarthi_core::format::short_path;
use saarthi_core::vocabulary::MODES;

use super::popup;
use crate::tui::state::{FORM_FIELDS, NewForm, State};
use crate::tui::theme::{self as t, Ink};

/// The form that starts a session, or forks one.
pub(super) fn form_overlay(f: &mut Frame, s: &State, form: &NewForm) {
    let nodes = s.spawnable();
    let Some(node) = nodes.get(form.node.min(nodes.len().saturating_sub(1))) else {
        return;
    };
    let accounts = if form.fork.is_some() { s.resume_choices() } else { s.account_choices(node) };
    let account = accounts.get(form.account).map(|a| a.0.clone()).unwrap_or_default();
    let fields: [(&str, String, bool); FORM_FIELDS] = [
        ("Node", node.name.clone(), true),
        ("Directory", form.cwd.clone(), false),
        (
            "Prompt",
            if form.prompt.is_empty() && form.field != 2 {
                "(none: starts idle)".into()
            } else {
                form.prompt.replace('\n', " ⏎ ")
            },
            false,
        ),
        (
            "Model",
            model_label(&s.model_choices(&crate::tui::state::form_account(node, &accounts, form.account)), form.model),
            true,
        ),
        (
            "Permissions",
            if form.fork.is_some() { "as it ran".into() } else { MODES[form.mode].word.to_string() },
            form.fork.is_none(),
        ),
        ("Account", account, true),
        (
            "Project",
            match s.form_project(&node.id, form) {
                _ if form.fork.is_some() => "as its session".into(),
                p if p.is_empty() && form.field != 6 => "(none)".into(),
                p => p,
            },
            form.fork.is_some(),
        ),
    ];
    let width = f.area().width.saturating_sub(4).min(80);
    let mut lines = Vec::new();
    for (i, (label, value, choice)) in fields.into_iter().enumerate() {
        let on = i == form.field;
        let quiet = value.starts_with('(') && !on;
        let mut spans = vec![Span::styled(format!(" {:<12} ", label.to_lowercase()), t::dim())];
        spans.push(Span::styled(
            if on && choice { format!("‹ {value} ›") } else { value },
            if on {
                t::strong()
            } else if quiet {
                t::dim()
            } else {
                t::text()
            },
        ));
        if on && !choice {
            spans.push(t::cursor());
        }
        lines.push(t::pick(on, Line::from(spans), width as usize - 4));
    }
    lines.push(Line::from(""));
    if let Some(why) = &form.why {
        lines.extend(crate::tui::session::reason("not started", why, width as usize - 4));
    }
    lines.push(
        Line::from(format!(
            "  under {}",
            node.spawn_roots.iter().map(|r| short_path(r)).collect::<Vec<_>>().join(" or ")
        ))
        .ink(t::dim()),
    );
    if MODES[form.mode].value == "bypassPermissions" {
        lines.push(Line::from("  Every tool runs without asking.").ink(t::bad()));
    }
    if form.fork.is_some() {
        lines.push(
            Line::from(
                "Its conversation, with its paths moved here and its project memory; tell Claude what else changed.",
            )
            .ink(t::dim()),
        );
    }
    let height = lines.len() as u16 + if form.fork.is_some() { 2 } else { 1 };
    let title = if form.fork.is_some() { "fork session" } else { "new session" };
    popup(f, s, Some(t::NEW_SESSION), title, lines, width, height);
}

/// The new-session form's model: the picked line's label and what it names.
fn model_label(choices: &[saarthi_core::models::ModelChoice], at: usize) -> String {
    match choices.get(at) {
        Some(c) if c.detail.is_empty() || c.value.is_empty() => c.label.clone(),
        Some(c) if c.value.starts_with("claude-") => c.label.clone(),
        Some(c) => format!("{} · {}", c.label, c.detail),
        None => "Default".into(),
    }
}
