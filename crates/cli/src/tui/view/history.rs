//! The History tab.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use saarthi_core::format::{ago, lasted};
use saarthi_core::projects::project_of;
use saarthi_core::vocabulary::{SessionState, state_sign, state_word};

use super::{ACCENT, SELECTED};
use crate::tui::state::State;

/// Every session the hub has, newest first by day, or a search's hits (phase item 9).
pub(super) fn history(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let h = &s.history;
    let machine = |id: &str| s.nodes.get(id).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
    let [head, list_area] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(area);
    let mut said = vec![Span::raw(" ")];
    if h.query.is_empty() {
        said.push(Span::raw("every session").bold());
    } else {
        said.push(Span::raw(format!("matching \u{201c}{}\u{201d}", h.query)).bold());
    }
    let phrases = saarthi_core::lists::filter_phrases(&h.filter, machine(&h.filter.node_id), s.you.clone(), true);
    if phrases.is_empty() {
        said.push(Span::raw(" · all machines · f filter").dim());
    } else {
        said.push(Span::raw(format!(" · {} · f filter", phrases.join(" · "))).fg(ACCENT));
    }
    if !h.marked.is_empty() {
        said.push(Span::raw(format!(" · {} marked · P files them", h.marked.len())).fg(ACCENT));
    }
    if h.loading {
        said.push(Span::raw(" · loading").fg(ACCENT));
    }
    f.render_widget(Paragraph::new(vec![Line::from(""), Line::from(said)]), head);
    let width = list_area.width as usize;
    // Each listed session as a card; days as rules between them.
    let card = |sess: &saarthi_core::SessionInfo, title: &str, extra: String, indent: &str| -> Vec<Line<'static>> {
        let (mark, state) = match sess.ended_ms {
            Some(end) => (
                Span::raw(state_sign(SessionState::Ended)).dim(),
                Span::raw(format!("ran {}", lasted(end - sess.started_ms))).dim(),
            ),
            None if sess.busy => (
                Span::raw(state_sign(SessionState::Working)).fg(ACCENT),
                Span::raw(state_word(SessionState::Working)).fg(ACCENT),
            ),
            None => (Span::raw(state_sign(SessionState::Ready)).fg(Color::Green), Span::raw("live").fg(Color::Green)),
        };
        // What was first typed, else its own title, else its repository; cut to the line.
        let title = [title, sess.title.as_str()].into_iter().find(|t| !t.trim().is_empty()).map(str::to_string);
        let title = title.unwrap_or_else(|| saarthi_core::lists::session_repo(&sess.cwd, &sess.git_branch));
        let room = width.saturating_sub(8 + indent.chars().count() + state.width());
        let title = if title.chars().count() > room {
            format!("{}…", title.chars().take(room.saturating_sub(1)).collect::<String>())
        } else {
            title
        };
        let title = title.lines().next().unwrap_or_default().to_string();
        let used = 4 + indent.chars().count() + title.chars().count() + state.width();
        let first = Line::from(vec![
            Span::raw(if h.marked.contains(&(sess.node_id.clone(), sess.id.clone())) { "◆" } else { " " }).fg(ACCENT),
            Span::raw(indent.to_string()),
            mark,
            Span::raw(format!(" {title}")).bold(),
            Span::raw(" ".repeat(width.saturating_sub(used + 2).max(2))),
            state,
        ]);
        let mut where_ = saarthi_core::lists::session_repo(&sess.cwd, &sess.git_branch);
        if !sess.git_branch.is_empty() && sess.git_branch != "HEAD" {
            where_ = format!("{where_}:{}", sess.git_branch);
        }
        let mut info = vec![where_, machine(&sess.node_id), ago(sess.started_ms, now_ms)];
        let by = saarthi_core::lists::launcher_label(&sess.launched_by, "");
        if !by.is_empty() && !sess.launched_by.starts_with("node:") {
            info.push(format!("by {by}"));
        }
        if project_of(sess).is_empty() {
            info.push("no project: P".into());
        }
        if !extra.is_empty() {
            info.push(extra);
        }
        vec![first, Line::from(format!("   {indent}{}", info.join(" · "))).dim()]
    };
    let mut items: Vec<ListItem> = Vec::new();
    let mut picks: Vec<usize> = Vec::new();
    if !h.query.is_empty() {
        for hit in &h.hits {
            picks.push(items.len());
            let mut lines = card(&hit.session, &hit.session.title, String::new(), "");
            let snippet: String = hit
                .snippet
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(width.saturating_sub(8))
                .collect();
            if !snippet.is_empty() {
                lines.push(Line::from(format!("     \u{2026}{snippet}\u{2026}")).italic());
            }
            items.push(ListItem::new(lines));
        }
    } else {
        for day in &h.days {
            let head = format!(" ── {} ", day.label);
            let fill = width.saturating_sub(head.chars().count());
            items.push(ListItem::new(vec![
                Line::from(""),
                Line::from(vec![Span::raw(head).dim(), Span::raw("─".repeat(fill)).dim()]),
            ]));
            for g in &day.groups {
                let cost = |c: f64| if c >= 0.01 { format!("${c:.2}") } else { String::new() };
                picks.push(items.len());
                items.push(ListItem::new(card(&g.item.session, &g.item.title, cost(g.item.cost_usd), "")));
                for c in &g.continued {
                    picks.push(items.len());
                    items.push(ListItem::new(card(&c.session, &c.title, cost(c.cost_usd), "↳ ")));
                }
            }
        }
        if h.more {
            items.push(ListItem::new(vec![
                Line::from(""),
                Line::from(if h.loading { "   loading older…" } else { "   ↓ at the end loads older" }).dim(),
            ]));
        }
    }
    if picks.is_empty() {
        let (what, hint) = if let Some(e) = &h.error {
            ("History did not load.".to_string(), e.clone())
        } else if h.loading {
            ("Loading…".to_string(), String::new())
        } else if !h.query.is_empty() {
            (
                "Nothing matches.".to_string(),
                "Search looks at what was typed and replied, and at titles and folders.".to_string(),
            )
        } else {
            ("No sessions yet.".to_string(), "They appear once a node has reported them.".to_string())
        };
        f.render_widget(
            Paragraph::new(vec![Line::from(""), Line::from(what).centered(), Line::from(hint).dim().centered()]),
            list_area,
        );
        return;
    }
    let selected = picks.get(h.row.min(picks.len() - 1)).copied();
    let mut state = ListState::default().with_selected(selected);
    let list = List::new(items).highlight_style(Style::new().bg(SELECTED)).highlight_symbol(Line::from("▌").fg(ACCENT));
    f.render_stateful_widget(list, list_area, &mut state);
}
