//! The form that starts a session, or forks one.

use ratatui::Frame;
use ratatui::text::{Line, Span};
use saarthi_core::format::short_path;
use saarthi_core::harnesses::{harness_note, harness_word};

use super::popup;
use crate::tui::state::{Field, NewForm, State};
use crate::tui::theme::{self as t, Ink};

/// The form that starts a session, or forks one.
pub(super) fn form_overlay(f: &mut Frame, s: &State, form: &NewForm) {
    let nodes = s.spawnable();
    let Some(node) = nodes.get(form.node.min(nodes.len().saturating_sub(1))) else {
        return;
    };
    let accounts = s.form_accounts(node, form);
    let agent = s.form_agent(node, form);
    let (modes, models) = (s.form_modes(node, form), s.form_models(node, form));
    let mode = modes.get(form.mode).or(modes.first()).copied();
    let fork = form.fork.is_some();
    let of = |field: Field| -> (&str, String, bool) {
        let on = form.field == field;
        match field {
            Field::Node => ("Machine", node.name.clone(), true),
            Field::Agent => {
                ("Agent", harness_word(agent.map(|h| h.name.as_str()).unwrap_or_default()), node.harnesses.len() > 1)
            }
            Field::RunsAs => match s.form_profile(node, form).0 {
                p if p.is_empty() => ("Runs as", "(no sandbox yet)".into(), true),
                p => ("Runs as", p, true),
            },
            Field::Directory => ("Folder", form.cwd.clone(), false),
            Field::Prompt if form.prompt.is_empty() && !on => ("Prompt", "(none: starts idle)".into(), false),
            Field::Prompt => ("Prompt", form.prompt.clone(), false),
            Field::Model => match models {
                Some(m) => match model_label(&m.choices, &form.model) {
                    None if !m.unlisted.is_empty() => ("Model", form.model.clone(), false),
                    None => ("Model", model_label(&m.choices, "").unwrap_or_default(), true),
                    Some(label) => ("Model", label, true),
                },
                None => ("Model", "(asking which there are)".into(), false),
            },
            Field::Permissions if fork => ("Permissions", "as it ran".into(), false),
            Field::Permissions => ("Permissions", mode.map(|m| m.word.to_string()).unwrap_or_default(), true),
            Field::Account => {
                ("Account", accounts.get(form.account).map(|a| a.0.clone()).unwrap_or_default(), accounts.len() > 1)
            }
            Field::Project if fork => ("Project", "as its session".into(), true),
            Field::Project => match s.form_project(&node.id, form) {
                p if p.is_empty() && !on => ("Project", "(none)".into(), false),
                p => ("Project", p, false),
            },
        }
    };
    let width = f.area().width.saturating_sub(4).min(80);
    let mut lines = Vec::new();
    for field in s.form_fields(node, form) {
        let (label, value, choice) = of(field);
        let on = field == form.field;
        let quiet = value.starts_with('(') && !on;
        let ink = if on {
            t::strong()
        } else if quiet {
            t::dim()
        } else {
            t::text()
        };
        let label = format!(" {:<12} ", label.to_lowercase());
        // As it is typed in a session.
        if field == Field::Prompt && !quiet {
            let typed = crate::tui::prompt::typed(&form.prompt, "what should it do?", width as usize - 5 - 14, 10);
            for (k, mut l) in typed.into_iter().enumerate() {
                let label = if k == 0 { label.clone() } else { " ".repeat(14) };
                l.spans.insert(0, Span::styled(label, t::dim()));
                // The cursor is where one types.
                if !on {
                    l.spans.retain(|s| s.content != t::CURSOR);
                }
                lines.push(t::pick(on, l, width as usize - 4));
            }
            continue;
        }
        let mut said = vec![(label, t::dim()), (if on && choice { format!("‹ {value} ›") } else { value }, ink)];
        if on && !choice {
            said.push((t::CURSOR.into(), t::place()));
        }
        // One that is longer than its line goes on under itself.
        let of_it = crate::tui::session::wrap(&said, width as usize - 5, 14);
        lines.extend(of_it.into_iter().map(|l| t::pick(on, l, width as usize - 4)));
    }
    lines.push(Line::from(""));
    if let Some(m) = models.filter(|m| form.field == Field::Model && !m.unlisted.is_empty()) {
        let says = format!("  {}: type a name, or go on with the default", m.unlisted);
        lines.extend(crate::tui::session::wrap(&[(says, t::soft())], width as usize - 4, 2));
    }
    if let Some(why) = &form.why {
        lines.extend(crate::tui::session::reason("not started", why, width as usize - 4));
    }
    let roots = node.spawn_roots.iter().map(|r| short_path(r)).collect::<Vec<_>>().join(" or ");
    let under = [("  under ".into(), t::dim()), (roots, t::dim())];
    lines.extend(crate::tui::session::wrap(&under, width as usize - 4, 8));
    if let Some((says, changed)) = s.form_folder(node, form).filter(|_| !fork) {
        let ink = if changed { t::asks() } else { t::soft() };
        lines.push(Line::from(vec![
            Span::styled(format!("  {says}"), ink),
            Span::styled(" · ctrl-s shows them", t::dim()),
        ]));
    }
    let note = agent.map(|h| harness_note(&h.name, mode.map_or("", |m| m.value))).unwrap_or_default();
    let (_, why) = s.form_profile(node, form);
    if !why.is_empty() {
        lines.extend(crate::tui::session::wrap(&[(format!("  {why}"), t::asks())], width as usize - 4, 2));
    } else if !note.is_empty() {
        lines.extend(crate::tui::session::wrap(&[(format!("  {note}"), t::soft())], width as usize - 4, 2));
    }
    if !fork && mode.is_some_and(|m| m.value == "bypassPermissions") {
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
    // A directory may be longer than its line.
    let rows = |l: &Line| super::help::wrapped_rows(&l.to_string(), width as usize - 4);
    let height = lines.iter().map(rows).sum::<usize>() as u16 + 1;
    let title = if form.fork.is_some() { "fork session" } else { "new session" };
    popup(f, s, Some(t::NEW_SESSION), title, lines, width, height);
}

/// The new-session form's model: the picked line's label and what it names; none where it is not one of them.
fn model_label(choices: &[saarthi_core::models::ModelChoice], model: &str) -> Option<String> {
    let c = choices.iter().find(|c| c.value == model)?;
    Some(match c.detail.is_empty() || c.detail == c.label || c.value.starts_with("claude-") {
        true => c.label.clone(),
        false => format!("{} · {}", c.label, c.detail),
    })
}
