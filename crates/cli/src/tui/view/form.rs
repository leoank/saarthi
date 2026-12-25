//! The form that starts a session, or forks one.

use ratatui::Frame;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use saarthi_core::format::short_path;
use saarthi_core::vocabulary::MODES;

use super::{ACCENT, popup};
use crate::tui::state::{FORM_FIELDS, NewForm, State};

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
            if form.prompt.is_empty() && form.field != 2 { "(none: starts idle)".into() } else { form.prompt.clone() },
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
    let mut lines = Vec::new();
    for (i, (label, value, choice)) in fields.into_iter().enumerate() {
        let on = i == form.field;
        let value = match (on, choice) {
            (true, true) => format!("‹ {value} ›"),
            (true, false) => format!("{value}▏"),
            _ => value,
        };
        let style = if on { Style::new().fg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::new() };
        lines.push(Line::from(vec![Span::raw(format!("{label:>12}  ")).dim(), Span::styled(value, style)]));
    }
    lines.push(Line::from(""));
    lines.push(
        Line::from(format!(
            "Under {}",
            node.spawn_roots.iter().map(|r| short_path(r)).collect::<Vec<_>>().join(" or ")
        ))
        .dim(),
    );
    if MODES[form.mode].value == "bypassPermissions" {
        lines.push(Line::from("Every tool runs without asking.").fg(Color::Red));
    }
    if form.fork.is_some() {
        lines.push(
            Line::from(
                "Its conversation, with its paths moved here and its project memory; tell Claude what else changed.",
            )
            .dim(),
        );
    }
    let height = lines.len() as u16 + 2;
    popup(f, if form.fork.is_some() { "Fork session" } else { "New session" }, lines, 80, height);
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
