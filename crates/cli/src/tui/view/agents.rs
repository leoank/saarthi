//! The Agents tab: the list and the preview beside it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Padding, Paragraph};
use saarthi_core::format::{ago, amount, short_path};
use saarthi_core::projects::PROJECT;
use saarthi_core::session_info;
use saarthi_core::vocabulary::{SessionState, session_state, state_sign, state_word};
use saarthi_proto::event::v1::{Launch, Session};

use super::shells::fold;
use super::{ACCENT, SELECTED, line_text};
use crate::tui::state::{PAGE_ROWS, Row, State, summary};

/// The last part of a path, and the rest with the home directory as `~`.
fn place(cwd: &str) -> (String, String) {
    let cwd = cwd.trim_end_matches('/');
    let name = cwd.rsplit('/').next().unwrap_or("session").to_string();
    (name, short_path(cwd.rsplit_once('/').map(|(p, _)| p).unwrap_or("")))
}

/// The agents, as the app's home: a line of counts, then what waits for you, then the
/// sessions at work and those ready, each a card.
pub(super) fn agents(
    f: &mut Frame,
    area: Rect,
    s: &State,
    previewed: Option<&saarthi_core::opened::OpenedSession>,
    now_ms: i64,
) {
    let [summary_area, list_area] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(area);
    let up = s.nodes.values().filter(|n| n.connected).count();
    let mut counts = vec![
        Span::raw(" ● ").fg(if up > 0 { Color::Green } else { Color::DarkGray }),
        Span::raw(format!(
            "{up}/{} machines up · {} live session{}",
            s.nodes.len(),
            s.sessions.len(),
            if s.sessions.len() == 1 { "" } else { "s" }
        )),
    ];
    if !s.pending.is_empty() {
        counts.push(Span::raw(format!(" · {} waiting for you", s.pending.len())).fg(Color::Yellow));
    }
    let shells: usize = s.sessions.values().map(crate::tui::state::running_shells).sum();
    if shells > 0 {
        counts.push(Span::raw(format!(" · {} in the background", crate::tui::state::shells(shells))).fg(ACCENT));
    }
    let phrases = {
        let name = s.nodes.get(&s.filter.node_id).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
        saarthi_core::lists::filter_phrases(&s.filter, name, s.you.clone(), true)
    };
    let filter = if phrases.is_empty() {
        Span::raw("f filter: all sessions ").dim()
    } else {
        Span::raw(format!("f filter: {} ", phrases.join(" · "))).fg(ACCENT)
    };
    let used: usize = counts.iter().map(|c| c.width()).sum::<usize>() + filter.width();
    counts.push(Span::raw(" ".repeat((area.width as usize).saturating_sub(used))));
    counts.push(filter);
    f.render_widget(Paragraph::new(Line::from(counts)), summary_area);

    let rows = s.rows();
    if rows.is_empty() {
        let text = vec![
            Line::from(""),
            Line::from("No live sessions on any machine.").centered(),
            Line::from("n starts one on a machine that allows it.").dim().centered(),
        ];
        f.render_widget(Paragraph::new(text), list_area);
        return;
    }
    // The preview of the session under the cursor: beside the list when there is room,
    // under it otherwise, none when the window is small or `v` hid it. Split first, so the
    // cards are laid out at the list's own width rather than run under the preview.
    let (list_area, preview_area) = if s.no_preview {
        (list_area, None)
    } else if list_area.width >= 110 {
        let [l, p] = Layout::horizontal([Constraint::Min(60), Constraint::Percentage(40)]).areas(list_area);
        (l, Some(p))
    } else if list_area.height >= 26 {
        let [l, p] = Layout::vertical([Constraint::Min(10), Constraint::Length(12)]).areas(list_area);
        (l, Some(p))
    } else {
        (list_area, None)
    };
    let width = list_area.width as usize;
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| match row {
            Row::Section(label, n) => {
                let color = if *label == "waiting for you" { Color::Yellow } else { Color::DarkGray };
                let head = format!(" ── {label} ");
                let tail = format!(" {n} ");
                let fill = width.saturating_sub(head.chars().count() + tail.len());
                ListItem::new(vec![
                    Line::from(""),
                    Line::from(vec![
                        Span::raw(head).fg(color),
                        Span::raw("─".repeat(fill)).fg(color).dim(),
                        Span::raw(tail).dim(),
                    ]),
                ])
            }
            Row::Waiting(node, id) => {
                let Some((_, p)) = s.pending.iter().find(|(n, p)| n == node && &p.id == id) else {
                    return ListItem::new("");
                };
                let machine = s.nodes.get(node).map(|n| n.name.clone()).unwrap_or_default();
                let sess = s.sessions.get(&(node.clone(), p.session_id.clone()));
                let title = sess.map(card_title).unwrap_or_else(|| "a session".into());
                let question = p.kind() == saarthi_proto::event::v1::PendingKind::Question;
                ListItem::new(vec![
                    Line::from(vec![
                        Span::raw(format!("  {} ", state_sign(SessionState::NeedsYou))).fg(Color::Yellow).bold(),
                        Span::raw(summary(p)).bold(),
                    ]),
                    Line::from(vec![
                        Span::raw(format!("    {title} · {machine} · {}", ago(p.created_ms, now_ms))).dim(),
                        Span::raw(if question {
                            "   ⏎ open · a answer · d decline"
                        } else {
                            "   ⏎ open · a allow · d deny"
                        })
                        .dim(),
                    ]),
                ])
            }
            Row::Session(node, id) => match s.sessions.get(&(node.clone(), id.clone())) {
                Some(sess) => session_card(s, sess, now_ms, width),
                None => ListItem::new(""),
            },
        })
        .collect();
    s.preview_shown.set(preview_area.is_some());
    let mut state = ListState::default().with_selected(Some(s.row));
    let list = List::new(items).highlight_style(Style::new().bg(SELECTED)).highlight_symbol(Line::from("▌").fg(ACCENT));
    f.render_stateful_widget(list, list_area, &mut state);
    if let Some(area) = preview_area {
        preview(f, area, s, previewed, now_ms);
    }
}

/// The session under the cursor (phase PHS-20261214-rk9bm8 items 5 and 12): its state and
/// where and how it runs in a few lines, what waits on the person on top, its running
/// shells, then the end of its conversation, live as it is written. With the keys (→ or l) it
/// scrolls, `y` copies Claude's latest reply and `V` selects lines to copy.
pub(super) fn preview(
    f: &mut Frame,
    area: Rect,
    s: &State,
    previewed: Option<&saarthi_core::opened::OpenedSession>,
    now_ms: i64,
) {
    let title = if s.preview_focus {
        Span::raw(" preview · y copy · V select · ← back ").fg(ACCENT)
    } else {
        Span::raw(" preview · → scrolls · v hides ").dim()
    };
    let border = if s.preview_focus { Style::new().fg(ACCENT) } else { Style::new().dim() };
    let block = Block::default()
        .borders(Borders::LEFT | Borders::TOP)
        .title(title)
        .border_style(border)
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some((node, id)) = s.selected_session() else {
        f.render_widget(Paragraph::new(Line::from("Nothing under the cursor.").dim()), inner);
        return;
    };
    let Some(sess) = s.sessions.get(&(node.clone(), id.clone())) else {
        f.render_widget(Paragraph::new(Line::from("Its session is not listed.").dim()), inner);
        return;
    };
    let width = inner.width as usize;
    let waiting = s.waiting_for(&node, &id);
    let state = session_state(&session_info(sess.clone()), waiting as u32);
    let state = Span::raw(standing(sess, state, now_ms)).fg(state_color(state));
    // Everything item 5 showed, as it showed it (the owner, after item 12 shortened it).
    let field =
        |label: &str, value: String| Line::from(vec![Span::raw(format!("{label:<9} ")).dim(), Span::raw(value)]);
    let mut head = vec![Line::from(vec![Span::raw(format!("{}  ", card_title(sess))).bold(), state])];
    let machine = s.nodes.get(&node).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
    let how = match sess.launch() {
        Launch::Wrapper => "at a terminal, under saarthi run",
        Launch::Spawned => "headless, started from saarthi",
        _ => "at a terminal, plain claude",
    };
    head.push(field("machine", format!("{machine} · {how}")));
    head.push(field("folder", sess.cwd.clone()));
    if !sess.git_branch.is_empty() {
        head.push(field("branch", sess.git_branch.clone()));
    }
    let by = saarthi_core::lists::launcher_label(&sess.launched_by, &s.you);
    head.push(field(
        "started",
        if by.is_empty() { ago(sess.started_ms, now_ms) } else { format!("{} · {by}", ago(sess.started_ms, now_ms)) },
    ));
    head.push(field(
        "account",
        if sess.claude_token.is_empty() { "the machine's own login".into() } else { sess.claude_token.clone() },
    ));
    // Its tokens so far, by the accounts that served it (item 21): a switch shows as two.
    if let Some((_, usage)) = s.preview_usage.as_ref().filter(|(k, _)| k == &(node.clone(), id.clone()))
        && !usage.is_empty()
    {
        let parts: Vec<String> =
            usage.iter().map(|(a, i, o)| format!("{a} {} in · {} out", amount(*i), amount(*o))).collect();
        head.push(field("used", parts.join("; ")));
    }
    if !sess.permission_mode.is_empty() {
        head.push(field("mode", sess.permission_mode.clone()));
    }
    if !sess.labels.contains_key(PROJECT) {
        head.push(field("project", "none yet · P files it".into()).dim());
    }
    if !sess.labels.is_empty() {
        let labels: std::collections::BTreeMap<_, _> = sess.labels.iter().collect();
        head.push(field("labels", labels.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")));
    }
    // What waits on the person.
    for (_, p) in s.pending.iter().filter(|(n, p)| n == &node && p.session_id == id) {
        head.push(Line::from(vec![Span::raw("! ").fg(Color::Yellow).bold(), Span::raw(summary(p)).fg(Color::Yellow)]));
    }
    // Its running shells with their whole commands.
    let running: Vec<_> = sess.background_tasks.iter().filter(|t| t.status == "running").collect();
    if !running.is_empty() {
        head.push(Line::from(""));
        head.push(Line::from(format!("◌ {} in the background", crate::tui::state::shells(running.len()))).fg(ACCENT));
        for t in running {
            let what = if t.command.is_empty() { t.description.clone() } else { t.command.clone() };
            head.push(Line::from(format!("  {what}  ({})", ago(t.started_ms, now_ms))));
        }
    }
    // Wrapped here, so the conversation below starts where the details end.
    let head: Vec<Line> = head
        .into_iter()
        .flat_map(|l| {
            if l.width() <= width {
                return vec![l];
            }
            let style = l.style;
            fold(&line_text(&l), width, usize::MAX).0.into_iter().map(|t| Line::from(t).style(style)).collect()
        })
        .collect();
    // In a short pane the details keep at least a few lines for the conversation.
    let room = (inner.height as usize).saturating_sub(4).max(1);
    let head: Vec<Line> = head.into_iter().take(room).collect();
    let [top, body] = Layout::vertical([Constraint::Length(head.len() as u16 + 1), Constraint::Min(1)]).areas(inner);
    f.render_widget(Paragraph::new(head), top);

    let height = body.height as usize;
    let lines = match previewed {
        Some(o) if !o.view().is_empty() => {
            let back = s.preview_back.get();
            let want = height.saturating_add(back).saturating_add(PAGE_ROWS);
            let all = crate::tui::session::tail_lines(o, Some(sess), width, want, now_ms);
            // all it has came back: the scroll stops at its top
            let max = if all.len() < want { all.len().saturating_sub(height) } else { back.saturating_add(PAGE_ROWS) };
            s.preview_max.set(max);
            // Home's "all the way" becomes where the top is, so later frames lay out no more
            // than they show (T12).
            let back = back.min(max);
            s.preview_back.set(back);
            let end = all.len().saturating_sub(back);
            all[end.saturating_sub(height)..end].to_vec()
        }
        _ => {
            s.preview_max.set(0);
            // Until its conversation comes: the latest reply the hub knows.
            let mut lines = vec![
                Line::from(if previewed.is_some() { "its conversation, coming…" } else { "Claude's latest reply" })
                    .dim(),
            ];
            lines.extend(sess.last_reply.lines().map(|l| Line::from(l.to_string())));
            lines
        }
    };
    f.render_widget(Paragraph::new(lines), body);
    if !sess.prompt_suggestion.is_empty() && s.preview_back.get() == 0 && height > 4 {
        let at = Rect { y: body.y + body.height.saturating_sub(1), height: 1, ..body };
        f.render_widget(Clear, at);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw("suggests  ").dim(),
                Span::raw(sess.prompt_suggestion.clone()).italic(),
            ])),
            at,
        );
    }
}

fn state_color(state: SessionState) -> Color {
    match state {
        SessionState::NeedsYou => Color::Yellow,
        SessionState::Working => ACCENT,
        SessionState::Ready => Color::Green,
        SessionState::Ended => Color::DarkGray,
    }
}

/// How a session stands, in words: with its turn over, what works is its agents.
fn standing(sess: &Session, state: SessionState, now_ms: i64) -> String {
    match state {
        SessionState::Working if !crate::tui::state::busy(sess) && !sess.agents.is_empty() => {
            saarthi_core::agents::agents_said(&session_info(sess.clone()).agents, now_ms)
        }
        state => state_word(state),
    }
}

/// A session's title: its own, else its directory's name.
fn card_title(sess: &Session) -> String {
    if sess.title.is_empty() { place(&sess.cwd).0 } else { sess.title.clone() }
}

/// A live session as the app's home shows it: its state and title, where it runs, and the
/// start of Claude's last reply.
fn session_card(s: &State, sess: &Session, now_ms: i64, width: usize) -> ListItem<'static> {
    let waiting = s.waiting_for(&sess.node_id, &sess.id);
    let state = session_state(&session_info(sess.clone()), waiting as u32);
    let color = state_color(state);
    let mark = Span::raw(state_sign(state)).fg(color);
    let mark = if state == SessionState::NeedsYou { mark.bold() } else { mark };
    let state = Span::raw(standing(sess, state, now_ms)).fg(color);
    let title = card_title(sess);
    let launch = match sess.launch() {
        Launch::Wrapper => "terminal",
        Launch::Spawned => "headless",
        _ => "bare",
    };
    // Its running background shells beside its state, as Claude Code keeps them in view.
    let running = crate::tui::state::running_shells(sess);
    let shells =
        Span::raw(if running > 0 { format!("◌ {}  ", crate::tui::state::shells(running)) } else { String::new() })
            .fg(ACCENT);
    let used = 4 + title.chars().count() + shells.width() + state.width();
    let first = Line::from(vec![
        Span::raw(" "),
        mark,
        Span::raw(format!(" {title}")).bold(),
        Span::raw(" ".repeat(width.saturating_sub(used + 2).max(2))),
        shells,
        state,
    ]);
    let (name, _) = place(&sess.cwd);
    let mut where_ = name;
    if !sess.git_branch.is_empty() {
        where_ = format!("{where_}:{}", sess.git_branch);
    }
    let machine = s.nodes.get(&sess.node_id).map(|n| n.name.clone()).unwrap_or_default();
    let mut info = vec![where_, machine, launch.to_string(), ago(sess.started_ms, now_ms)];
    if !sess.claude_token.is_empty() {
        info.push(sess.claude_token.clone());
    }
    if !sess.labels.contains_key(PROJECT) {
        info.push("no project: P".into());
    }
    let mut lines = vec![first, Line::from(format!("   {}", info.join(" · "))).dim()];
    let reply: String = sess.last_reply.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
    if !reply.is_empty() {
        let room = width.saturating_sub(6);
        let cut: String = reply.chars().take(room).collect();
        let more = if reply.chars().count() > room { "…" } else { "" };
        lines.push(Line::from(format!("   {cut}{more}")).italic().dim());
    }
    ListItem::new(lines)
}
