//! The History tab.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use saarthi_core::format::{ago, lasted};
use saarthi_core::projects::project_of;
use saarthi_core::vocabulary::{SessionState, state_sign, state_word};
use unicode_width::UnicodeWidthStr;

use crate::tui::state::State;
use crate::tui::theme::{self as t, Ink};

/// Every session the hub has, newest first by day, or a search's hits (phase item 9).
pub(super) fn history(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let h = &s.history;
    let machine = |id: &str| s.live.nodes.get(id).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
    // No wider than an eye goes from a title to its machine.
    let area = Rect { width: area.width.min(130), ..area };
    let [head, list_area] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(area);
    let phrases = saarthi_core::lists::filter_phrases(&h.filter, machine(&h.filter.node_id), s.you.clone(), true);
    let mut note = Vec::new();
    if !h.marked.is_empty() {
        note.push(format!("{} marked, P files them", h.marked.len()));
    }
    note.push(if phrases.is_empty() { "all machines".into() } else { format!("only {}", phrases.join(" · ")) });
    if h.loading {
        note.push("loading".into());
    }
    let title =
        if h.query.is_empty() { "every session".to_string() } else { format!("matching \u{201c}{}\u{201d}", h.query) };
    let quiet = phrases.is_empty() && h.marked.is_empty();
    let note = Span::styled(format!("{} ", note.join(" · ")), if quiet { t::dim() } else { t::strong() });
    let heading = t::heading(t::HISTORY, Some(&title), note, t::soft(), t::rule(), head.width as usize);
    f.render_widget(Paragraph::new(heading), Rect { height: 1, ..head });
    let width = list_area.width as usize - 1;
    let listed = if h.query.is_empty() {
        h.days.iter().flat_map(|d| &d.groups).map(|g| 1 + g.continued.len()).sum()
    } else {
        h.hits.len()
    };
    let selected = h.row.min(listed.saturating_sub(1));
    // Each listed session in two lines, as the agents are; the days as rules between them.
    let card =
        |k: usize, sess: &saarthi_core::SessionInfo, title: &str, extra: String, indent: &str| -> Vec<Line<'static>> {
            let (sign, state) = match sess.ended_ms {
                Some(end) => (SessionState::Ended, format!("ran {}", lasted(end - sess.started_ms))),
                None if sess.busy => (SessionState::Working, state_word(SessionState::Working)),
                None => (SessionState::Ready, "live".to_string()),
            };
            // What was first typed, else its own title, else its repository; cut to the line.
            let title = [title, sess.title.as_str()].into_iter().find(|t| !t.trim().is_empty()).map(str::to_string);
            let title = title.unwrap_or_else(|| saarthi_core::lists::session_repo(&sess.cwd, &sess.git_branch));
            let title = title.lines().next().unwrap_or_default().to_string();
            let marked = h.marked.contains(&(sess.node_id.clone(), sess.id.clone()));
            let name = machine(&sess.node_id);
            let first = t::ends(
                vec![
                    Span::styled(if marked { "☑" } else { " " }, t::works()),
                    Span::raw(indent.to_string()),
                    Span::styled(state_sign(sign), t::state(sign)),
                    Span::raw(" "),
                    Span::styled(title, if sess.ended_ms.is_some() { t::text() } else { t::strong() }),
                ],
                vec![
                    Span::styled(format!("{state}  "), if sess.ended_ms.is_some() { t::dim() } else { t::state(sign) }),
                    Span::styled(format!("{} ", t::strokes(&name)), t::dim()),
                    Span::styled(name, t::soft()),
                ],
                width - 1,
            );
            let mut where_ = saarthi_core::lists::session_repo(&sess.cwd, &sess.git_branch);
            if !sess.git_branch.is_empty() && sess.git_branch != "HEAD" {
                where_ = format!("{where_}:{}", sess.git_branch);
            }
            let mut info = vec![where_, ago(sess.started_ms, now_ms)];
            let by = saarthi_core::lists::launcher_label(&sess.launched_by, "");
            let begun = saarthi_core::lists::begun_by(&sess.launched_by, &super::starter_title(s, sess));
            if !begun.is_empty() {
                info.push(begun);
            } else if !by.is_empty() && !sess.launched_by.starts_with("node:") {
                info.push(format!("by {by}"));
            }
            if !extra.is_empty() {
                info.push(extra);
            }
            let project = match project_of(sess) {
                p if p.is_empty() => Span::styled("no project: P", t::dim()),
                p => Span::styled(p.to_string(), t::soft()),
            };
            let pad = "   ".to_string() + &" ".repeat(indent.width());
            let second =
                t::ends(vec![Span::raw(pad), Span::styled(info.join(" · "), t::dim())], vec![project], width - 1);
            [first, second].into_iter().map(|l| t::pick(k == selected, l, width + 1)).collect()
        };
    let mut items: Vec<ListItem> = Vec::new();
    let mut picks: Vec<usize> = Vec::new();
    if !h.query.is_empty() {
        for hit in &h.hits {
            let k = picks.len();
            picks.push(items.len());
            let mut lines = card(k, &hit.session, &hit.session.title, String::new(), "");
            let snippet: String = hit
                .snippet
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(width.saturating_sub(8))
                .collect();
            if !snippet.is_empty() {
                let said = Line::from(Span::styled(format!("   \u{2026}{snippet}\u{2026}"), t::soft()));
                lines.push(t::pick(k == selected, said, width + 1));
            }
            items.push(ListItem::new(lines));
        }
    } else {
        for day in &h.days {
            let head = format!("── {} ", day.label);
            let fill = (width + 1).saturating_sub(head.width());
            let mut lines = vec![Line::from(vec![
                Span::styled("── ", t::rule()),
                Span::styled(format!("{} ", day.label), t::soft()),
                Span::styled("─".repeat(fill), t::rule()),
            ])];
            if !items.is_empty() {
                lines.insert(0, Line::from(""));
            }
            items.push(ListItem::new(lines));
            for g in &day.groups {
                let cost = |c: f64| if c >= 0.01 { format!("${c:.2}") } else { String::new() };
                picks.push(items.len());
                items.push(ListItem::new(card(
                    picks.len() - 1,
                    &g.item.session,
                    &g.item.title,
                    cost(g.item.cost_usd),
                    "",
                )));
                for c in &g.continued {
                    picks.push(items.len());
                    items.push(ListItem::new(card(picks.len() - 1, &c.session, &c.title, cost(c.cost_usd), "↳ ")));
                }
            }
        }
        if !h.next.is_empty() {
            items.push(ListItem::new(vec![
                Line::from(""),
                Line::from(if h.loading { "   loading older…" } else { "   ↓ at the end loads older" }).ink(t::dim()),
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
            ("No sessions yet.".to_string(), "They appear once a machine has reported them.".to_string())
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(format!("   {what}")).ink(t::text()),
                Line::from(format!("   {hint}")).ink(t::dim()),
            ])
            .wrap(Wrap { trim: false }),
            list_area,
        );
        return;
    }
    let at = picks.get(h.row.min(picks.len() - 1)).copied();
    let mut state = ListState::default().with_selected(at);
    f.render_stateful_widget(List::new(items), list_area, &mut state);
}
