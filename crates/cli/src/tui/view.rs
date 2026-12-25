//! Drawing the app: a bar of tabs along the top (Agents, History, Machines, Accounts), the
//! place the tab shows, a line for what just happened and the keys, and a box over it all for
//! the current mode. A session opened from the agents takes the whole window
//! (`session.rs`).

use std::collections::HashMap;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap};
use saarthi_proto::control::v1::Node;
use saarthi_proto::event::v1::{Launch, Session};

use super::state::{FORM_FIELDS, MODES, Mode, PAGE_ROWS, Purpose, Row, State, Tab, summary};

/// The app's (ADR-0097).
pub const ACCENT: Color = super::tokens::ACCENT.rgb;
/// The selected card's background.
const SELECTED: Color = Color::Indexed(236);

/// Draws the dashboard, or the session `open` full screen; `previewed` is the conversation of
/// the session the Agents tab previews, when it is being followed (item 12).
pub fn draw(
    f: &mut Frame,
    s: &State,
    open: Option<&saarthi_core::opened::OpenedSession>,
    previewed: Option<&saarthi_core::opened::OpenedSession>,
    now_ms: i64,
) {
    if let (Some(sc), Some(o)) = (&s.screen, open) {
        let [top, main] = Layout::vertical([Constraint::Length(1), Constraint::Min(6)]).areas(f.area());
        header(f, top, s, false);
        let session = s.sessions.get(&(sc.node.clone(), sc.session.clone()));
        let waiting: Vec<_> = s
            .waiting()
            .into_iter()
            .filter(|(n, p)| n == &sc.node && p.session_id == sc.session)
            .map(|(_, p)| p)
            .collect();
        super::session::draw(f, main, sc, s.mode(), o, session, &waiting, now_ms);
        overlay(f, s, now_ms);
        return;
    }
    let [top, rule, main, status, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    header(f, top, s, true);
    f.render_widget(Paragraph::new("─".repeat(rule.width as usize)).dim(), rule);
    match s.tab {
        Tab::Agents => agents(f, main, s, previewed, now_ms),
        Tab::History => history(f, main, s, now_ms),
        Tab::Machines => machines(f, main, s, now_ms),
        Tab::Accounts => accounts(f, main, s, now_ms),
        Tab::Stats => stats(f, main, s),
    }
    // The accounts keep their line; what just happened, or what is loading, takes the keys'
    // line for a moment instead.
    f.render_widget(Paragraph::new(accounts_line(s, now_ms)), status);
    match status_line(s, now_ms) {
        Some(line) => f.render_widget(Paragraph::new(line), keys),
        None => f.render_widget(Paragraph::new(keys_line(s)).dim(), keys),
    }
    overlay(f, s, now_ms);
}

/// The brand, the tabs and, at the right, the hub and its link.
fn header(f: &mut Frame, area: Rect, s: &State, tabs: bool) {
    let mut spans = vec![Span::raw(" ◆ saarthi ").fg(ACCENT).bold()];
    if tabs {
        for (i, t) in Tab::ALL.iter().enumerate() {
            spans.push(Span::raw(" "));
            let label = format!(" {} {} ", i + 1, t.label());
            spans.push(if *t == s.tab {
                Span::raw(label).fg(Color::Black).bg(ACCENT).bold()
            } else {
                Span::raw(label).dim()
            });
        }
    }
    let hub = s.hub.trim_start_matches("http://").trim_start_matches("https://").to_string();
    let link = if s.linked { Span::raw("● ").fg(Color::Green) } else { Span::raw("● ").fg(Color::Yellow) };
    let right =
        vec![link, Span::raw(hub).dim(), Span::raw(if s.linked { " " } else { " reconnecting… " }).fg(Color::Yellow)];
    let used: usize =
        spans.iter().map(|sp| sp.width()).sum::<usize>() + right.iter().map(|sp| sp.width()).sum::<usize>();
    spans.push(Span::raw(" ".repeat((area.width as usize).saturating_sub(used))));
    spans.extend(right);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// What just happened, or else the accounts' usage at a glance.
/// A spinner while the hub is asked for something, else the last outcome while it is fresh;
/// None leaves the line to the keys.
fn status_line(s: &State, now_ms: i64) -> Option<Line<'static>> {
    if s.loading() {
        const FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        let frame = FRAMES[((now_ms / 120).rem_euclid(FRAMES.len() as i64)) as usize];
        let what = if s.reloading_since.is_some() {
            "reloading…"
        } else if s.stats.loading {
            "asking for the numbers…"
        } else {
            "loading sessions…"
        };
        return Some(Line::from(vec![Span::raw(format!(" {frame} ")).fg(ACCENT), Span::raw(what).fg(ACCENT)]));
    }
    let (text, error) = s.fresh_status(now_ms)?;
    let style = if error { Style::new().fg(Color::Red) } else { Style::new().fg(Color::Green) };
    Some(Line::from(vec![Span::raw(" "), Span::styled(text.to_string(), style)]))
}

fn block(title: &str, focused: bool) -> Block<'static> {
    let style = if focused { Style::new().fg(ACCENT) } else { Style::new().dim() };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(style)
        .title(Span::styled(format!(" {title} "), style.bold()))
}

/// The last part of a path, and the rest with the home directory as `~`.
fn place(cwd: &str) -> (String, String) {
    let cwd = cwd.trim_end_matches('/');
    let name = cwd.rsplit('/').next().unwrap_or("session").to_string();
    (name, home(cwd.rsplit_once('/').map(|(p, _)| p).unwrap_or("")))
}

/// The agents, as the app's home: a line of counts, then what waits for you, then the
/// sessions at work and those ready, each a card.
fn agents(f: &mut Frame, area: Rect, s: &State, previewed: Option<&saarthi_core::opened::OpenedSession>, now_ms: i64) {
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
    let shells: usize = s.sessions.values().map(super::state::running_shells).sum();
    if shells > 0 {
        counts.push(Span::raw(format!(" · {} in the background", super::state::shells(shells))).fg(ACCENT));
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
                    Line::from(vec![Span::raw("  ! ").fg(Color::Yellow).bold(), Span::raw(summary(p)).bold()]),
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
fn preview(f: &mut Frame, area: Rect, s: &State, previewed: Option<&saarthi_core::opened::OpenedSession>, now_ms: i64) {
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
    let state = if waiting > 0 {
        Span::raw("needs you").fg(Color::Yellow)
    } else if super::state::at_work(sess) {
        Span::raw("working").fg(ACCENT)
    } else {
        Span::raw("ready").fg(Color::Green)
    };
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
        let parts: Vec<String> = usage
            .iter()
            .map(|(a, i, o)| format!("{a} {} in · {} out", crate::ctl::amount(*i), crate::ctl::amount(*o)))
            .collect();
        head.push(field("used", parts.join("; ")));
    }
    if !sess.permission_mode.is_empty() {
        head.push(field("mode", sess.permission_mode.clone()));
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
        head.push(Line::from(format!("◌ {} in the background", super::state::shells(running.len()))).fg(ACCENT));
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
            let all = super::session::tail_lines(o, Some(sess), width, want, now_ms);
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

/// A drawn line's text, without its styles.
pub fn line_text(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// A session's title: its own, else its directory's name.
fn card_title(sess: &Session) -> String {
    if sess.title.is_empty() { place(&sess.cwd).0 } else { sess.title.clone() }
}

/// A live session as the app's home shows it: its state and title, where it runs, and the
/// start of Claude's last reply.
fn session_card(s: &State, sess: &Session, now_ms: i64, width: usize) -> ListItem<'static> {
    let waiting = s.waiting_for(&sess.node_id, &sess.id);
    let (mark, state) = if waiting > 0 {
        (Span::raw("!").fg(Color::Yellow).bold(), Span::raw("needs you").fg(Color::Yellow))
    } else if super::state::at_work(sess) {
        (Span::raw("◐").fg(ACCENT), Span::raw("working").fg(ACCENT))
    } else {
        (Span::raw("●").fg(Color::Green), Span::raw("ready").fg(Color::Green))
    };
    let title = card_title(sess);
    let launch = match sess.launch() {
        Launch::Wrapper => "terminal",
        Launch::Spawned => "headless",
        _ => "bare",
    };
    // Its running background shells beside its state, as Claude Code keeps them in view.
    let running = super::state::running_shells(sess);
    let shells =
        Span::raw(if running > 0 { format!("◌ {}  ", super::state::shells(running)) } else { String::new() })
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

/// Every session the hub has, newest first by day, or a search's hits (phase item 9).
fn history(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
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
    if h.loading {
        said.push(Span::raw(" · loading").fg(ACCENT));
    }
    f.render_widget(Paragraph::new(vec![Line::from(""), Line::from(said)]), head);
    let width = list_area.width as usize;
    // Each listed session as a card; days as rules between them.
    let card = |sess: &saarthi_core::SessionInfo, title: &str, extra: String, indent: &str| -> Vec<Line<'static>> {
        let (mark, state) = match sess.ended_ms {
            Some(end) => (Span::raw("○").dim(), Span::raw(format!("ran {}", span(end - sess.started_ms))).dim()),
            None if sess.busy => (Span::raw("◐").fg(ACCENT), Span::raw("working").fg(ACCENT)),
            None => (Span::raw("●").fg(Color::Green), Span::raw("live").fg(Color::Green)),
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
            Span::raw(format!(" {indent}")),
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

/// How long a session ran: `40 s`, `12 min`, `3 h 5 min`.
fn span(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// The machines the hub knows, with what the hub says of each now; their health and
/// keep-awake are still to come.
fn machines(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let mut lines = vec![Line::from("")];
    let nodes = s.sorted_nodes();
    let row = s.machine_row.min(nodes.len().saturating_sub(1));
    for (i, n) in nodes.iter().enumerate() {
        let mut card = machine_card(s, n, now_ms);
        if i == row {
            if let Some(first) = card.first_mut() {
                first.spans.insert(0, Span::raw("▌").fg(ACCENT));
            }
            card.extend(health_lines(s, &n.id, now_ms));
        } else if let Some(first) = card.first_mut() {
            first.spans.insert(0, Span::raw(" "));
        }
        lines.extend(card);
        lines.push(Line::from(""));
    }
    if s.nodes.is_empty() {
        lines.push(Line::from("  No machine has linked to the hub yet.").dim());
    }
    // Keep the cursor's machine in sight.
    let above: usize = nodes.iter().take(row).map(|n| machine_card(s, n, now_ms).len() + 1).sum();
    let scroll = above.saturating_sub(area.height as usize / 3) as u16;
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((scroll, 0)), area);
}

/// What a machine's node reported of its health over the last hour, each metric as its
/// latest value and a line of its course (phase item 10), and its keep-awake hold.
fn health_lines(s: &State, node: &str, now_ms: i64) -> Vec<Line<'static>> {
    let Some(points) = s.health.get(node) else {
        return vec![Line::from("     ⏎ its health").dim()];
    };
    let latest = s.latest_health(node);
    type Pick = fn(&HashMap<String, f64>) -> Option<f64>;
    let series: [(&str, Pick, bool); 6] = [
        ("cpu", |m| m.get("cpu.util_pct").copied(), true),
        (
            "memory",
            |m| match (m.get("mem.used_bytes"), m.get("mem.total_bytes")) {
                (Some(u), Some(t)) if *t > 0.0 => Some(100.0 * u / t),
                _ => None,
            },
            true,
        ),
        (
            "disk",
            |m| match (m.get("disk.used_bytes"), m.get("disk.total_bytes")) {
                (Some(u), Some(t)) if *t > 0.0 => Some(100.0 * u / t),
                _ => None,
            },
            true,
        ),
        ("gpu", |m| m.get("gpu.util_pct").copied(), true),
        ("battery", |m| m.get("battery.charge_pct").copied(), true),
        ("load 1m", |m| m.get("cpu.load_1m").copied(), false),
    ];
    let mut out = Vec::new();
    for (name, pick, percent) in series {
        let values: Vec<f64> = points
            .iter()
            .filter_map(|p| pick(&p.metrics.iter().map(|m| (m.name.clone(), m.value)).collect()))
            .collect();
        let Some(last) = values.last().copied() else { continue };
        let max = if percent { 100.0 } else { values.iter().cloned().fold(1.0, f64::max) };
        let marks = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
        let spark: String = values
            .iter()
            .rev()
            .take(40)
            .rev()
            .map(|v| marks[((v / max).clamp(0.0, 1.0) * 7.0).round() as usize])
            .collect();
        let value = if percent { format!("{last:>3.0}%") } else { format!("{last:>4.2}") };
        out.push(Line::from(vec![
            Span::raw(format!("     {name:<8} ")).dim(),
            Span::raw(value),
            Span::raw(format!("  {spark}")).fg(ACCENT),
        ]));
    }
    let on = latest.get("node.keep_awake_enabled") == Some(&1.0);
    let holding = latest.get("node.keep_awake") == Some(&1.0);
    out.push(Line::from(vec![
        Span::raw("     keep awake ").dim(),
        if on {
            Span::raw(if holding { "on, holding it awake" } else { "on, nothing working" }).fg(ACCENT)
        } else {
            Span::raw("off")
        },
    ]));
    if let Some(at) = points.last().map(|p| p.time_ms) {
        out.push(Line::from(format!("     reported {} · the last hour", ago(at, now_ms))).dim());
    }
    out
}

fn machine_card(s: &State, n: &Node, now_ms: i64) -> Vec<Line<'static>> {
    let dot = if n.connected { Span::raw(" ● ").fg(Color::Green) } else { Span::raw(" ○ ").dim() };
    let mut facts =
        vec![if n.connected { "online".to_string() } else { format!("offline, seen {}", ago(n.last_seen_ms, now_ms)) }];
    if !n.version.is_empty() {
        facts.push(n.version.clone());
    }
    let live = s.sessions_of(&n.id).len();
    if live > 0 {
        facts.push(format!("{live} live"));
    }
    if !n.app.is_empty() {
        facts.push(format!("in {}", n.app));
    }
    let mut lines = vec![Line::from(vec![
        dot,
        Span::raw(n.name.clone()).bold(),
        Span::raw(format!("   {}", facts.join(" · "))).dim(),
    ])];
    let mut more = Vec::new();
    if !n.default_claude_token.is_empty() {
        more.push(format!("account {}", n.default_claude_token));
    }
    if n.terminal {
        more.push("shells".into());
    }
    if !n.tailnet.is_empty() {
        more.push(format!("tailnet {}", n.tailnet));
    }
    if !more.is_empty() {
        lines.push(Line::from(format!("     {}", more.join(" · "))).dim());
    }
    if !n.spawn_roots.is_empty() {
        let roots: Vec<String> = n.spawn_roots.iter().map(|r| home(r)).collect();
        lines.push(Line::from(format!("     starts sessions under {}", roots.join(", "))).dim());
    }
    lines
}

/// A bar of `width` cells, `pct` of it full.
fn bar(pct: f64, width: usize) -> Span<'static> {
    let full = ((pct / 100.0) * width as f64).round().clamp(0.0, width as f64) as usize;
    let color = if pct >= 90.0 {
        Color::Red
    } else if pct >= 70.0 {
        Color::Yellow
    } else {
        ACCENT
    };
    Span::raw(format!("{}{}", "█".repeat(full), "░".repeat(width - full))).fg(color)
}

/// The Claude accounts with their usage, expiry and default model; `e` and `m` change them.
fn accounts(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let mut lines = vec![Line::from("")];
    if s.tokens.is_empty() {
        lines.push(Line::from("  No Claude accounts on the hub.").dim());
    }
    let row = s.account_row.min(s.tokens.len().saturating_sub(1));
    for (i, t) in s.tokens.iter().enumerate() {
        let days = (t.expires_ms - now_ms) / 86_400_000;
        let mut head =
            vec![if i == row { Span::raw(" ▌").fg(ACCENT) } else { Span::raw("  ") }, Span::raw(t.name.clone()).bold()];
        let left = Span::raw(format!("   token expires in {days} d{}", if t.expiry_set { "" } else { " (estimated)" }));
        head.push(if days < 30 { left.fg(Color::Red) } else { left.dim() });
        if !t.default_model.is_empty() {
            head.push(Span::raw(format!(" · default model {}", t.default_model)).dim());
        }
        lines.push(Line::from(head));
        if t.usage_ms > 0 {
            for (label, pct, resets) in
                [("5 hours", t.five_hour_pct, t.five_hour_resets_s), ("7 days ", t.seven_day_pct, t.seven_day_resets_s)]
            {
                let mut l = vec![Span::raw(format!("    {label}  "))];
                match pct {
                    Some(p) => {
                        l.push(bar(p, 24));
                        l.push(Span::raw(format!(" {p:.0}%")));
                    }
                    None => l.push(Span::raw("–").dim()),
                }
                if let Some(ms) = resets.map(|r| r * 1000 - now_ms).filter(|ms| *ms > 0) {
                    l.push(Span::raw(format!("  resets in {}", until(ms))).dim());
                }
                lines.push(Line::from(l));
            }
            lines.push(Line::from(format!("    usage as of {}", ago(t.usage_ms, now_ms))).dim());
        } else {
            lines.push(Line::from("    no usage seen yet").dim());
        }
        lines.push(Line::from(""));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

/// Usage and time by project, account, model, machine, directory or launcher (ADR-0088): a
/// table of the groups, and under it the one under the cursor in full.
fn stats(f: &mut Frame, area: Rect, s: &State) {
    use crate::ctl::{amount, span};
    let st = &s.stats;
    let (by, (range, _)) = (super::state::STATS_BY[st.by], super::state::STATS_RANGE[st.range]);
    let mut lines = vec![Line::from(vec![
        Span::raw(" by ").dim(),
        Span::raw(by).fg(ACCENT).bold(),
        Span::raw(" over the last ").dim(),
        Span::raw(range).fg(ACCENT).bold(),
        Span::raw(if st.loading { "  loading…" } else { "" }).dim(),
    ])];
    if let Some(e) = &st.error {
        lines.push(Line::from(format!(" {e}")).fg(Color::Red));
    }
    let Some(d) = &st.data else {
        f.render_widget(Paragraph::new(lines), area);
        return;
    };
    lines.push(Line::from(""));
    lines.push(
        Line::from(format!(
            "   {:<26} {:>5} {:>6} {:>9} {:>11} {:>7} {:>7}",
            "", "sess", "turns", "active", "turn p50/90", "output", "in"
        ))
        .dim(),
    );
    let row = st.row.min(d.groups.len().saturating_sub(1));
    let line = |g: &saarthi_core::StatsGroupInfo, name: &str| {
        let mut name = name.to_string();
        if name.chars().count() > 26 {
            name =
                format!("…{}", name.chars().rev().take(25).collect::<Vec<_>>().into_iter().rev().collect::<String>());
        }
        format!(
            "{:<26} {:>5} {:>6} {:>9} {:>11} {:>7} {:>7}",
            name,
            g.sessions,
            g.turns,
            span(g.active_ms),
            format!("{}/{}", span(g.turn_ms_p50), span(g.turn_ms_p90)),
            amount(g.output),
            amount(g.input + g.cache_write),
        )
    };
    for (i, g) in d.groups.iter().enumerate() {
        let name = if g.key.is_empty() { "(none)" } else { g.key.as_str() };
        let text = line(g, name);
        lines.push(if i == row {
            Line::from(vec![Span::raw(" ▌ ").fg(ACCENT), Span::raw(text).bold()])
        } else {
            Line::from(format!("   {text}"))
        });
    }
    if d.groups.is_empty() {
        lines.push(Line::from("   Nothing used in this period.").dim());
    }
    lines.push(Line::from(format!("   {}", line(&d.total, "total"))).dim());
    if let Some(g) = d.groups.get(row) {
        let pct = |part: u64| (part * 100).checked_div(g.output).unwrap_or(0);
        let split = |v: &[saarthi_core::StatsSplitInfo]| {
            v.iter()
                .map(|x| {
                    format!(
                        "{} {}% ({})",
                        if x.key.is_empty() { "?" } else { x.key.trim_start_matches("claude-") },
                        pct(x.output),
                        amount(x.output)
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        lines.push(Line::from(""));
        lines.push(Line::from(format!(" {}", if g.key.is_empty() { "(none)" } else { &g.key })).bold());
        for (label, text) in [
            ("accounts", split(&g.by_account)),
            ("models", split(&g.by_model)),
            ("effort", split(&g.by_effort)),
            (
                "tokens",
                format!(
                    "{} out · {} in · {} written to the cache · {} read from it · subagents {}% of the output",
                    amount(g.output),
                    amount(g.input),
                    amount(g.cache_write),
                    amount(g.cache_read),
                    pct(g.subagent_output)
                ),
            ),
            (
                "turns",
                format!(
                    "{} in {} of work ({} first to last answer) · {} at the median, {} at the 90th, {} the longest",
                    g.turns,
                    span(g.active_ms),
                    span(g.wall_ms),
                    span(g.turn_ms_p50),
                    span(g.turn_ms_p90),
                    span(g.turn_ms_max)
                ),
            ),
            (
                "on its own",
                format!(
                    "at the 90th percentile a turn ran {} API calls and {} tool calls and wrote {} · {} tool calls in all",
                    g.turn_messages_p90,
                    g.turn_tool_uses_p90,
                    amount(g.turn_output_p90),
                    g.tool_uses
                ),
            ),
        ] {
            lines.push(Line::from(vec![Span::raw(format!("   {label:>10}  ")).dim(), Span::raw(text)]));
        }
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn accounts_line(s: &State, now_ms: i64) -> Line<'static> {
    if s.tokens.is_empty() {
        return Line::from(Span::raw(" No Claude accounts on the hub").dim());
    }
    let mut spans = vec![Span::raw(" ")];
    for (i, t) in s.tokens.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::raw(t.name.clone()).bold());
        // Each window's use and, after ↻, how long until it resets.
        let window = |p: Option<f64>, resets: Option<i64>| {
            let pct = p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "–".into());
            match resets.map(|r| r * 1000 - now_ms).filter(|ms| *ms > 0) {
                Some(ms) => format!("{pct} ↻{}", until(ms)),
                None => pct,
            }
        };
        if t.usage_ms > 0 {
            spans.push(
                Span::raw(format!(
                    " 5h {} · 7d {}",
                    window(t.five_hour_pct, t.five_hour_resets_s),
                    window(t.seven_day_pct, t.seven_day_resets_s)
                ))
                .dim(),
            );
        }
        let days = (t.expires_ms - now_ms) / 86_400_000;
        let left = Span::raw(format!(" · {days}d left"));
        spans.push(if days < 30 { left.fg(Color::Red) } else { left.dim() });
    }
    Line::from(spans)
}

/// How long until a time, as short as it reads: 45m, 3h10m, 4d2h.
fn until(ms: i64) -> String {
    let m = (ms + 59_999) / 60_000;
    match m {
        0..60 => format!("{m}m"),
        60..1440 => format!("{}h{:02}m", m / 60, m % 60),
        _ => format!("{}d{}h", m / 1440, (m % 1440) / 60),
    }
}

fn keys_line(s: &State) -> String {
    let keys = match s.mode() {
        Mode::Normal => match s.tab {
            Tab::Agents if s.preview_focus => {
                " ↑↓ PgUp PgDn scroll the preview · Home End · y copy the latest reply · V select · ⏎ open · ← h esc back · ? keys"
            }
            Tab::Agents => {
                " ↑↓ move · ⏎ open · → preview · p prompt · t account · a/d answer · i interrupt · x end · n new · f filter · ? keys"
            }
            Tab::History => {
                " ↑↓ move · ⏎ open · / search · m machine · R resume · D delete · r reload · 1-4 tabs · q quit"
            }
            Tab::Machines => {
                " ↑↓ move · ⏎ its health · w keep awake on/off · a default account · r reload · 1-4 tabs · q quit"
            }
            Tab::Accounts => " ↑↓ move · e token expiry · m default model · r reload · 1-5 tabs · q quit",
            Tab::Stats => " ↑↓ a group · g group by · t period · r reload · 1-5 tabs · q quit",
        },
        Mode::Input { .. } => " type, ctrl-j new line, ⏎ send, esc cancel",
        Mode::Model { .. } => " ↑↓ model  ←→ effort  ⏎ switch  esc cancel",
        Mode::Account { .. } => " ↑↓ pick  ⏎ move it there, from its next request  esc cancel",
        Mode::Tasks { .. } if s.sheet_focus => {
            " ↑↓ PgUp PgDn scroll the detail  y copy the command  V select  ← h esc back to the list"
        }
        Mode::Tasks { .. } => {
            " ↑↓ pick  ⏎ its output  → its detail  y copy the command  V select  s stop it  e whole command  esc back"
        }
        Mode::Resume { .. } => " ←→ account  type a prompt (or none: idle)  ⏎ resume  esc cancel",
        Mode::ConfirmDelete { .. } => " y delete it, anything else cancels",
        Mode::DefaultAccount { .. } | Mode::AccountModel { .. } => " ↑↓ pick  ⏎ set  esc cancel",
        Mode::Filter { pick: Some(_), .. } => " type to narrow  ↑↓ PgUp PgDn pick  ⏎ set it  ctrl-l clear  esc back",
        Mode::Filter { .. } => " ↑↓ field  ⏎ its values  ⌫ any  c clear all  esc done",
        Mode::Output { .. } => {
            " ↑↓ PgUp PgDn scroll  Home End  r again  s stop it  e whole command  y copy  V select  esc back"
        }
        Mode::Select { .. } => " ↑↓ PgUp PgDn Home End extend the selection  y or ⏎ copy it  esc cancel",
        Mode::ConfirmKill { .. } => " y end it, anything else cancels",
        Mode::Answer { .. } => {
            " ↑↓ move · a number picks · space ticks (multi) · type on the last · ⏎ next / send · esc cancel"
        }
        Mode::New(_) => " tab/↑↓ field  ←→ change  type to edit  ⏎ start  esc cancel",
        Mode::Help { .. } => " ↑↓ PgUp PgDn Home End scroll · esc, ? or q close",
    };
    keys.to_string()
}

/// Every key the terminal app takes, by where it takes it (phase PHS-20261214-rk9bm8 item 6).
const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Anywhere",
        &[
            ("1-5, tab", "Agents, History, Machines, Accounts, Stats; shift+tab back"),
            ("n", "start a session: machine, folder (made if missing), prompt, model, permissions, account"),
            ("r", "reload (on Stats: ask for the numbers again)"),
            ("?", "these keys; in an open session, with its box empty"),
            ("q, ctrl-c, ctrl-q", "quit"),
        ],
    ),
    (
        "Agents",
        &[
            ("↑↓, j k", "move between requests and sessions"),
            ("⏎", "open the session (a request: its session, where the box asks it)"),
            ("a / d", "allow or answer, or deny, the request (or the session's first)"),
            ("p", "send the session a prompt"),
            ("i / x", "interrupt it / end it (asks first)"),
            ("L", "label it: key=value sets one, -key takes it off"),
            ("f", "filter: machine, launcher, repository, label; ⏎ on one lists its values, typing narrows them"),
            ("v", "hide or show the preview of the session under the cursor"),
            (
                "→, l",
                "the preview has the keys: ↑↓ PgUp PgDn Home End scroll its conversation, y copies Claude's latest reply, V selects lines to copy, ← h esc back",
            ),
            ("t", "move the session to another of the hub's accounts, from its next request (as ctrl-t in it)"),
        ],
    ),
    (
        "History",
        &[
            ("↑↓, PgUp PgDn", "move; past the last loads older sessions"),
            ("⏎", "read the session in full (a prompt in an ended one resumes it)"),
            ("/", "search every session; esc back to the list"),
            ("f", "filter: machine, launcher, repository, label; ⏎ on one lists its values, typing narrows them"),
            ("m", "one machine, the next, then all"),
            ("R", "resume an ended session: ←→ its account, a prompt or none, ⏎"),
            ("F", "fork the session onto a machine, this or another"),
            ("L", "label the session"),
            ("D", "delete an ended session from the hub, after a y"),
        ],
    ),
    (
        "Machines",
        &[
            ("↑↓, j k", "a machine"),
            ("⏎", "fetch its health again"),
            ("w", "keep-awake on or off"),
            ("a", "the account its sessions start under"),
        ],
    ),
    (
        "Accounts",
        &[
            ("↑↓, j k", "an account"),
            ("e", "the day its token expires (YYYY-MM-DD, or clear)"),
            ("m", "the model its sessions start on"),
        ],
    ),
    (
        "Stats",
        &[
            ("↑↓, j k", "a group, shown in full under the table"),
            ("g", "group by project, account, model, machine, folder, launcher"),
            ("t", "the period: 7, 30, 90 days, all time"),
        ],
    ),
    (
        "An open session",
        &[
            ("typing", "goes into the prompt box; ⏎ sends it, ctrl-j a new line, ctrl-w deletes a word"),
            ("esc", "back to the dashboard, what is typed kept as the draft"),
            ("ctrl-l", "clear what is typed"),
            ("tab", "with the box empty, take the prompt Claude Code suggests"),
            ("⏎", "with the box empty, fold or open the row under the cursor"),
            ("↑↓", "a row; through a row taller than the window, a line"),
            ("PgUp PgDn", "ten rows · Home the top (older lines come in) · End the end"),
            ("ctrl-p / ctrl-n", "your previous or next prompt"),
            ("ctrl-c", "interrupt Claude (a terminal session needs saarthi run)"),
            ("ctrl-x", "end the session, after a y"),
            ("ctrl-e", "edit the prompt in $VISUAL or $EDITOR; the box is kept on the hub as the session's draft"),
            (
                "ctrl-y",
                "copy the row under the cursor: a prompt, a reply as written, a tool call with what it returned",
            ),
            ("ctrl-v", "select lines to copy, from the row under the cursor"),
            ("ctrl-o", "the model it replies with, ↑↓, and its thinking effort, ←→"),
            ("shift+tab", "the next permission mode: accept edits, plan, auto, ask"),
            ("ctrl-t", "the hub's account it runs under, from its next request"),
            ("ctrl-f", "fork it onto a machine, this or another"),
            (
                "ctrl-b",
                "its background shells: ↑↓ pick, ⏎ what one wrote (r again, s stop), → its detail to scroll, y copy its command, V select, e the whole command, esc back",
            ),
            ("ctrl-u / ctrl-k", "send the first queued prompt now / drop it"),
        ],
    ),
    (
        "A request or a question",
        &[
            ("↑↓, 1 2, y n", "choose; ⏎ decides (No asks what to tell Claude)"),
            ("a number", "pick an answer; space ticks one of a multi-select"),
            ("typing", "on Type your own answer: the answer; ⏎ moves on and sends after the last"),
        ],
    ),
    (
        "Copying",
        &[
            (
                "y",
                "in the preview: Claude's latest reply; in the shells sheet: the command; over a shell's output: all of it",
            ),
            ("V", "select lines from the preview, a shell or its output (ctrl-v in an open session)"),
            ("↑↓ PgUp PgDn", "in a selection: extend it; y or ⏎ copies, esc cancels"),
            ("", "copied by the terminal's clipboard (OSC 52), through ssh and tmux; tmux needs set-clipboard on"),
        ],
    ),
    (
        "Forms and filters",
        &[
            ("tab, ↑↓", "the next or previous field"),
            ("←→", "change a choice in a form"),
            ("⏎", "on a filter's field: its values; typing narrows them, ↑↓ picks, ⏎ sets"),
            ("backspace", "a filter's field back to any; in text, delete"),
            ("c", "in a filter: clear it all"),
            ("⏎ / esc", "start or send / cancel"),
        ],
    ),
];

/// The keys, the section for where the person is first, the rest after, scrolled.
fn help(f: &mut Frame, s: &State, scroll: u16) {
    let here = if s.screen.is_some() {
        "An open session"
    } else {
        match s.tab {
            Tab::Agents => "Agents",
            Tab::History => "History",
            Tab::Machines => "Machines",
            Tab::Accounts => "Accounts",
            Tab::Stats => "Stats",
        }
    };
    let mut order: Vec<&(&str, &[(&str, &str)])> = HELP.iter().filter(|(name, _)| *name == here).collect();
    order.extend(HELP.iter().filter(|(name, _)| *name != here));
    let width = HELP.iter().flat_map(|(_, keys)| keys.iter().map(|(k, _)| k.chars().count())).max().unwrap_or(10);
    let mut lines = Vec::new();
    for (name, keys) in order {
        let mut head = vec![Span::raw((*name).to_string()).bold()];
        if *name == here {
            head.push(Span::raw("  (here)").fg(ACCENT));
        }
        lines.push(Line::from(head));
        for (key, what) in keys.iter() {
            lines.push(Line::from(vec![
                Span::raw(format!("  {key:<width$}  ")).fg(ACCENT),
                Span::raw((*what).to_string()),
            ]));
        }
        lines.push(Line::from(""));
    }
    let area = f.area();
    let area = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(3),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(" Keys ")
        .title_bottom(Line::from(" ↑↓ PgUp PgDn scroll · esc, ? or q close ").dim());
    let inner = block.inner(area);
    // Rows the lines take once wrapped at words, as the paragraph wraps them, so the last
    // stays reachable and no further.
    let w = inner.width.max(1) as usize;
    let total = lines.iter().map(|l| wrapped_rows(&l.to_string(), w)).sum::<usize>() as u16;
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let max = total.saturating_sub(inner.height);
    s.help_max.set(max);
    let scroll = scroll.min(max);
    f.render_widget(Clear, area);
    f.render_widget(text.block(block).scroll((scroll, 0)), area);
}

/// How many rows `text` takes wrapped at words in `width` columns, a word longer than a
/// row broken across rows.
fn wrapped_rows(text: &str, width: usize) -> usize {
    use unicode_width::UnicodeWidthStr;
    let (mut rows, mut used) = (1, 0);
    for word in text.split_inclusive(' ') {
        let w = word.width();
        if used + w.min(width) > width && used > 0 {
            rows += 1;
            used = 0;
        }
        if w > width {
            rows += (used + w) / width;
            used = (used + w) % width;
        } else {
            used += w;
        }
    }
    rows
}

/// A shell's status as a mark and its colour.
fn task_mark(status: &str) -> (&'static str, Color) {
    match status {
        "running" => ("●", ACCENT),
        "completed" => ("✓", Color::Green),
        "failed" => ("✗", Color::Red),
        "killed" | "stopped" => ("■", Color::Yellow),
        _ => ("○", Color::DarkGray),
    }
}

/// How long a shell has run, or ran: `running 4m`, `ran 12s`, or when it started.
fn task_took(t: &saarthi_proto::event::v1::BackgroundTask, now_ms: i64) -> String {
    match (t.status.as_str(), t.ended_ms) {
        ("running", _) if t.started_ms > 0 => format!("running {}", span(now_ms - t.started_ms)),
        (_, end) if end > 0 && t.started_ms > 0 => format!("ran {}", span(end - t.started_ms)),
        _ if t.started_ms > 0 => format!("from {}", ago(t.started_ms, now_ms)),
        _ => String::new(),
    }
}

fn overlay(f: &mut Frame, s: &State, now_ms: i64) {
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
                vec![Line::from(home(&name)), Line::from(""), Line::from("y ends it; any other key keeps it").dim()],
                60,
                5,
            );
        }
        // In an open session the question is asked in its box.
        Mode::Answer { .. } if s.screen.is_some() => {}
        Mode::Answer { questions, at, cursor, picks, own, .. } => {
            let width = 80.min(f.area().width.saturating_sub(4));
            let lines =
                super::session::question_lines(questions, *at, *cursor, picks, own, width.saturating_sub(2) as usize);
            let height = lines.len() as u16 + 2;
            popup(f, "Claude asks", lines, width, height);
        }
        Mode::Model { node, session, at, effort } => {
            let choices = s.session_choices(node, session);
            let room = f.area().height.saturating_sub(8) as usize;
            let mut lines = model_lines(&choices, *at, room);
            // the thinking effort, as Claude Code's /effort sets it (item 29), of those the
            // model takes (ADR-0093)
            lines.push(Line::from(""));
            let mut spans = vec![Span::raw("effort ").dim()];
            let efforts = choices.get(*at).map(|c| c.efforts.clone()).unwrap_or_default();
            if efforts.is_empty() {
                spans.push(Span::raw(" none: this model does not think ").dim());
            }
            for (k, e) in efforts.iter().enumerate() {
                let s = Span::raw(format!(" {e} "));
                spans.push(if k == *effort { s.fg(ACCENT).bold().reversed() } else { s.dim() });
            }
            lines.push(Line::from(spans));
            let h = lines.len() as u16 + 2;
            popup(f, "Reply with", lines, 56, h);
        }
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
        Mode::Filter { field, history, pick } => {
            let mut lines = Vec::new();
            for (i, name) in super::state::FILTER_FIELDS.iter().enumerate() {
                let now = s.filter_field(i, *history);
                let set = s.picked(i, *history, "").into_iter().find(|c| c.0 == now);
                let label = set.as_ref().map(|c| c.1.clone()).unwrap_or_else(|| now.clone());
                let mut spans =
                    vec![Span::raw(format!("{} {name:<12}", if i == *field { "▸" } else { " " })), Span::raw(label)];
                if let Some(Some(n)) = set.map(|c| c.2) {
                    spans.push(Span::raw(format!("  keeps {n}")).dim());
                }
                let line = Line::from(spans);
                lines.push(if i == *field { line.fg(ACCENT).bold() } else { line });
            }
            lines.push(Line::from(""));
            match pick {
                // The field's values, narrowed by what is typed (item 14).
                Some(p) => {
                    let choices = s.picked(*field, *history, &p.query);
                    lines.push(Line::from(vec![Span::raw("  find ").dim(), Span::raw(format!("{}▏", p.query))]));
                    let start = p.at.saturating_sub(super::state::PICK_ROWS - 1);
                    for (k, c) in choices.iter().enumerate().skip(start).take(super::state::PICK_ROWS) {
                        let mut spans =
                            vec![Span::raw(if k == p.at { "  ▸ " } else { "    " }), Span::raw(c.1.clone())];
                        if c.1 != c.0 && !c.0.is_empty() && c.0 != saarthi_core::lists::YOU {
                            spans.push(Span::raw(format!("  {}", c.0)).dim());
                        }
                        if let Some(n) = c.2 {
                            spans.push(Span::raw(format!("  {n}")).dim());
                        }
                        let line = Line::from(spans);
                        lines.push(if k == p.at { line.fg(ACCENT).bold() } else { line });
                    }
                    let after = choices.len().saturating_sub(start + super::state::PICK_ROWS);
                    if after > 0 {
                        lines.push(Line::from(format!("    … {after} more: type to narrow")).dim());
                    }
                    if choices.is_empty() {
                        lines.push(
                            Line::from(match *field {
                                2 if !p.query.trim().is_empty() => "    nothing listed has it: ⏎ sets it as typed",
                                3 if p.query.contains('=') => "    nothing listed has it: ⏎ sets it as typed",
                                3 => "    nothing listed: a label is typed as key=value",
                                _ => "    nothing listed has it",
                            })
                            .dim(),
                        );
                    }
                }
                None if *history => {
                    lines.push(Line::from("The machine, launcher and label ask the hub again;").dim());
                    lines.push(Line::from("the repository keeps to what is loaded.").dim());
                }
                None => lines.push(Line::from("Requests of sessions it leaves out are left out too.").dim()),
            }
            let h = lines.len() as u16 + 2;
            popup(f, if *history { "Show past sessions" } else { "Show sessions" }, lines, 72, h);
        }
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
        Mode::Tasks { node, session, at } => {
            // The shells, running first, and the one under the cursor in full beside them.
            let tasks = s.tasks(node, session);
            let area = f.area();
            let area = Rect {
                x: area.x + 2,
                y: area.y + 1,
                width: area.width.saturating_sub(4),
                height: area.height.saturating_sub(3),
            };
            let block = Block::bordered().border_type(BorderType::Rounded).title(format!(
                " Background shells · {} running ",
                tasks.iter().filter(|t| t.status == "running").count()
            ));
            let inner = block.inner(area);
            f.render_widget(Clear, area);
            f.render_widget(block, area);
            let [list_area, detail_area] = if inner.width >= 100 {
                Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
            } else {
                Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(inner)
            };
            let row_w = list_area.width.saturating_sub(4) as usize;
            let rows: Vec<Line> = tasks
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let what = own_description(t)
                        .map(str::to_string)
                        .unwrap_or_else(|| t.command.lines().next().unwrap_or(&t.description).to_string());
                    let (mark, color) = task_mark(&t.status);
                    let took = task_took(t, now_ms);
                    let room = row_w.saturating_sub(took.chars().count() + 4);
                    let what: String = if what.chars().count() > room {
                        format!("{}…", what.chars().take(room.saturating_sub(1)).collect::<String>())
                    } else {
                        what
                    };
                    let line = Line::from(vec![
                        Span::raw(if k == *at { "▸ " } else { "  " }),
                        Span::raw(format!("{mark} ")).fg(color),
                        Span::raw(format!("{what:<room$}  ")),
                        Span::raw(took).dim(),
                    ]);
                    if k == *at { line.bold() } else { line }
                })
                .collect();
            f.render_widget(Paragraph::new(rows), list_area);
            if let Some(t) = tasks.get((*at).min(tasks.len().saturating_sub(1))) {
                let (mark, color) = task_mark(&t.status);
                let mut lines = vec![Line::from(vec![
                    Span::raw(format!("{mark} {}", t.status)).fg(color).bold(),
                    Span::raw(format!(" · {}", task_took(t, now_ms))).dim(),
                ])];
                if let Some(d) = own_description(t) {
                    lines.push(Line::from(d.to_string()));
                }
                lines.push(Line::from(""));
                if t.command.is_empty() {
                    lines.push(Line::from("its command is not known yet: the node learns it at the turn's end").dim());
                } else {
                    // Folded to its first lines until `e` shows it whole (item 11).
                    let room = detail_area.width.saturating_sub(3) as usize;
                    let (cmd, cut) = fold(&t.command, room, if s.shell_whole { usize::MAX } else { COMMAND_LINES });
                    lines.extend(cmd.into_iter().map(|l| Line::from(l).fg(ACCENT)));
                    if cut {
                        lines.push(Line::from("… e shows the whole command").dim());
                    }
                }
                lines.push(Line::from(""));
                lines.push(Line::from(format!("started {} · {} {}", ago(t.started_ms, now_ms), t.kind, t.id)).dim());
                lines.push(
                    Line::from(if t.status == "running" {
                        "⏎ what it writes, as it writes · s stop it"
                    } else {
                        "⏎ what it wrote"
                    })
                    .dim(),
                );
                lines.push(
                    Line::from(if s.sheet_focus {
                        "↑↓ scroll · y copy the command · V select · ← back"
                    } else {
                        "→ into this pane · y copy the command · V select"
                    })
                    .dim(),
                );
                let border = if s.sheet_focus { Style::new().fg(ACCENT) } else { Style::new().dim() };
                let detail =
                    Block::default().borders(Borders::LEFT).border_style(border).padding(Padding::horizontal(1));
                let inner = detail.inner(detail_area);
                f.render_widget(detail, detail_area);
                // The shell's details on top, at most half the pane; what it wrote below them,
                // its end in sight (item 28), → and ↑↓ scrolling back through it.
                let w = inner.width as usize;
                let head_rows: usize = lines.iter().map(|l| wrapped_rows(&line_text(l), w).max(1)).sum();
                let head_h = (head_rows as u16).min(inner.height / 2).max(1);
                let [head, body] = Layout::vertical([Constraint::Length(head_h), Constraint::Min(1)]).areas(inner);
                f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), head);
                let key = (node.clone(), session.clone(), t.id.clone());
                let mut out: Vec<Line> = vec![Line::from("")];
                match s.sheet_output.as_ref().filter(|(k, _)| *k == key) {
                    Some((_, text)) if text.trim().is_empty() => {
                        out.push(Line::from("it has written nothing yet").dim())
                    }
                    Some((_, text)) => {
                        out.push(
                            Line::from(if t.status == "running" { "what it writes" } else { "what it wrote" }).dim(),
                        );
                        // long lines cut to the pane, so its end is where the drawing ends
                        out.extend(text.lines().map(|l| Line::from(fold(l, w, 1).0.concat())));
                    }
                    None => out.push(Line::from("its output, coming…").dim()),
                }
                let h = body.height as usize;
                let max = out.len().saturating_sub(h);
                s.sheet_scroll.set(s.sheet_scroll.get().min(max));
                let end = out.len() - s.sheet_scroll.get();
                f.render_widget(Paragraph::new(out[end.saturating_sub(h)..end].to_vec()), body);
            }
        }
        Mode::Select { title, lines, anchor, at, .. } => {
            // The snapshot, the selected lines marked; long lines cut here, copied whole.
            let area = f.area();
            let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(4));
            let rows = h.saturating_sub(2) as usize;
            let start = at.saturating_sub(rows / 2).min(lines.len().saturating_sub(rows));
            let (from, to) = (*anchor.min(at), *anchor.max(at));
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
                    let line =
                        Line::from(vec![Span::raw(if k == *at { "▸ " } else { "  " }).fg(ACCENT), Span::raw(text)]);
                    if (from..=to).contains(&k) { line.bg(SELECTED).bold() } else { line }
                })
                .collect();
            let n = to + 1 - from;
            popup(f, &format!("Select from {title} · {n} line{}", if n == 1 { "" } else { "s" }), shown, w, h);
        }
        Mode::Output { node, session, task, text, truncated, back } => {
            let area = f.area();
            let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(4));
            let all: Vec<&str> = text.lines().collect();
            let t = s.tasks(node, session).into_iter().find(|t| &t.id == task);
            let head = match &t {
                Some(t) if s.shell_whole => {
                    1 + fold(
                        if t.command.is_empty() { &t.description } else { &t.command },
                        w.saturating_sub(2) as usize,
                        usize::MAX,
                    )
                    .0
                    .len()
                }
                Some(_) => 2,
                None => 0,
            };
            let shown = (h as usize).saturating_sub(2 + head);
            let end = all.len().saturating_sub(*back).max(shown.min(all.len()));
            let mut lines = Vec::new();
            if let Some(t) = &t {
                let (mark, color) = task_mark(&t.status);
                let live = if t.status == "running" { " · following" } else { "" };
                lines.push(
                    Line::from(Span::raw(format!("{mark} {} · {}{live}", t.status, task_took(t, now_ms)))).fg(color),
                );
                // The command on a line, whole with `e` (item 11).
                let cmd = if t.command.is_empty() { &t.description } else { &t.command };
                // room kept on a folded line for the hint after it
                let room = w.saturating_sub(2) as usize;
                let (cmd, cut) =
                    if s.shell_whole { fold(cmd, room, usize::MAX) } else { fold(cmd, room.saturating_sub(10), 1) };
                let n = cmd.len();
                for (k, l) in cmd.into_iter().enumerate() {
                    let mut spans = vec![Span::raw(l).fg(ACCENT)];
                    if cut && k + 1 == n {
                        spans.push(Span::raw(" (e whole)").dim());
                    }
                    lines.push(Line::from(spans));
                }
            }
            lines.extend(all[end.saturating_sub(shown)..end].iter().map(|l| Line::from(l.to_string())));
            if all.is_empty() {
                lines.push(Line::from("(nothing yet)").dim());
            }
            let name = t.as_ref().and_then(|t| own_description(t)).map(str::to_string).unwrap_or_else(|| task.clone());
            let room = w.saturating_sub(16) as usize;
            let name = if name.chars().count() > room {
                format!("{}…", name.chars().take(room.saturating_sub(1)).collect::<String>())
            } else {
                name
            };
            let title = if *truncated { format!("{name} · its end") } else { name };
            popup(f, &title, lines, w, h);
        }
        Mode::New(form) => {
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
                        form.prompt.clone()
                    },
                    false,
                ),
                (
                    "Model",
                    model_label(
                        &s.model_choices(&super::state::form_account(node, &accounts, form.account)),
                        form.model,
                    ),
                    true,
                ),
                (
                    "Permissions",
                    if form.fork.is_some() { "as it ran".into() } else { MODES[form.mode].0.to_string() },
                    form.fork.is_none(),
                ),
                ("Account", account, true),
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
                    node.spawn_roots.iter().map(|r| home(r)).collect::<Vec<_>>().join(" or ")
                ))
                .dim(),
            );
            if MODES[form.mode].1 == "bypassPermissions" {
                lines.push(Line::from("Every tool runs without asking.").fg(Color::Red));
            }
            if form.fork.is_some() {
                lines.push(Line::from("Its conversation, with its paths moved here and its project memory; tell Claude what else changed.").dim());
            }
            let height = lines.len() as u16 + 2;
            popup(f, if form.fork.is_some() { "Fork session" } else { "New session" }, lines, 80, height);
        }
    }
}

/// Lines of a background shell's command shown in its sheet before `e` shows it whole.
const COMMAND_LINES: usize = 2;

/// What Claude said a background shell does, when it said more than the command: Claude
/// Code gives the command itself, or its start, as the description when it was told none.
fn own_description(t: &saarthi_proto::event::v1::BackgroundTask) -> Option<&str> {
    let d = t.description.trim();
    let start = d.trim_end_matches('…').trim_end();
    (!d.is_empty() && !t.command.trim_start().starts_with(start)).then_some(d)
}

/// A text cut into lines of `width` columns, at most `max` of them, and whether it was cut
/// short: a command has few spaces to wrap at, so it is cut anywhere.
fn fold(text: &str, width: usize, max: usize) -> (Vec<String>, bool) {
    let width = width.max(8);
    let mut out = Vec::new();
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push(String::new());
        }
        for chunk in chars.chunks(width) {
            out.push(chunk.iter().collect());
        }
    }
    if out.len() <= max {
        return (out, false);
    }
    out.truncate(max);
    if let Some(l) = out.last_mut() {
        let keep = l.chars().count().min(width.saturating_sub(1));
        *l = format!("{}…", l.chars().take(keep).collect::<String>());
    }
    (out, true)
}

fn popup(f: &mut Frame, title: &str, lines: Vec<Line>, width: u16, height: u16) {
    let area = f.area();
    let w = width.min(area.width.saturating_sub(4));
    let h = height.min(area.height.saturating_sub(2));
    let rect = Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 3,
        width: w,
        height: h,
    };
    f.render_widget(Clear, rect);
    let p = Paragraph::new(lines).wrap(Wrap { trim: false }).block(block(title, true));
    f.render_widget(p, rect);
}

/// The home directory as `~`.
fn home(path: &str) -> String {
    let mut parts = path.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("Users" | "home"), Some(_), rest) => {
            format!("~/{}", rest.unwrap_or("")).trim_end_matches('/').to_string()
        }
        _ => path.to_string(),
    }
}

pub fn ago(ms: i64, now_ms: i64) -> String {
    let mins = (now_ms - ms).max(0) / 60_000;
    match mins {
        0 => "just now".into(),
        m if m < 60 => format!("{m} min ago"),
        m if m < 48 * 60 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / (24 * 60)),
    }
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

/// The new-session form's model: the picked line's label and what it names.
fn model_label(choices: &[saarthi_core::models::ModelChoice], at: usize) -> String {
    match choices.get(at) {
        Some(c) if c.detail.is_empty() || c.value.is_empty() => c.label.clone(),
        Some(c) if c.value.starts_with("claude-") => c.label.clone(),
        Some(c) => format!("{} · {}", c.label, c.detail),
        None => "Default".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::Action;
    use super::*;

    use crate::tui::state::{Key, State};
    use saarthi_proto::control::v1::{ClaudeToken, Node, PendingOnNode, update};
    use saarthi_proto::event::v1::{PendingKind, PendingRequest, Session, SessionStatus};

    fn text(s: &State, w: u16, h: u16) -> String {
        shown(s, None, w, h)
    }

    #[test]
    fn a_long_command_folds_and_a_description_that_is_only_the_command_is_not_shown() {
        let (lines, cut) = fold(&"x".repeat(25), 10, 2);
        assert_eq!(lines, vec!["x".repeat(10), format!("{}…", "x".repeat(9))]);
        assert!(cut);
        assert_eq!(fold("a\nb", 10, usize::MAX), (vec!["a".to_string(), "b".to_string()], false));
        let t = |description: &str| saarthi_proto::event::v1::BackgroundTask {
            description: description.into(),
            command: "S=/tmp/x && cd y && make".into(),
            ..Default::default()
        };
        assert_eq!(own_description(&t("S=/tmp/x && cd y && make")), None, "the command again");
        assert_eq!(own_description(&t("S=/tmp/x && cd…")), None, "its start");
        assert_eq!(own_description(&t("")), None);
        assert_eq!(own_description(&t("Build it")), Some("Build it"));
    }

    fn shown(s: &State, open: Option<&saarthi_core::opened::OpenedSession>, w: u16, h: u16) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, s, open, None, 10 * 60_000)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn sample() -> State {
        let mut s = State::new("http://ghost001:7700");
        let node = |id: &str, name: &str, on: bool| Node {
            id: id.into(),
            name: name.into(),
            connected: on,
            spawn_roots: vec!["/home/ank/workspace".into()],
            default_claude_token: if on { "work".into() } else { String::new() },
            ..Default::default()
        };
        let sess = |n: &str, id: &str, cwd: &str, busy: bool| Session {
            id: id.into(),
            node_id: n.into(),
            cwd: cwd.into(),
            started_ms: 0,
            status: if busy { SessionStatus::Busy } else { SessionStatus::Idle }.into(),
            launch: saarthi_proto::event::v1::Launch::Wrapper.into(),
            claude_token: "work".into(),
            ..Default::default()
        };
        s.load(
            vec![node("g", "ghost001", true), node("r", "rogue", true), node("c", "curiosity", false)],
            vec![
                sess("g", "s1", "/home/ank/workspace/saarthi", true),
                sess("r", "s2", "/Users/ank/workspace/hub/leoank/neusis", false),
            ],
            vec![],
            vec![ClaudeToken {
                name: "work".into(),
                usage_ms: 1,
                five_hour_pct: Some(3.0),
                seven_day_pct: Some(37.0),
                expires_ms: 400 * 86_400_000,
                ..Default::default()
            }],
        );
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: "r".into(),
            request: Some(PendingRequest {
                id: "p1".into(),
                session_id: "s2".into(),
                kind: PendingKind::Permission.into(),
                tool_name: "Bash".into(),
                tool_input_json: r#"{"command":"nix flake check"}"#.into(),
                created_ms: 0,
            }),
        }));
        s
    }

    #[test]
    fn rows_are_counted_as_words_wrap() {
        assert_eq!(wrapped_rows("", 10), 1);
        assert_eq!(wrapped_rows("one two three", 20), 1);
        // "aaaa bbbb " fills a row of 10; "cccc" goes to the next
        assert_eq!(wrapped_rows("aaaa bbbb cccc", 10), 2);
        assert_eq!(wrapped_rows("aaaaaa bbbbbb", 10), 2, "a word that does not fit moves down whole");
        assert_eq!(wrapped_rows(&"x".repeat(25), 10), 3, "a word longer than a row is broken");
    }

    #[test]
    fn the_dashboard_shows_nodes_sessions_requests_and_accounts() {
        let mut s = sample();
        // the preview of the session under the cursor, beside the list (item 5)
        let screen = text(&s, 140, 30);
        for want in
            ["preview · → scrolls · v hides", "machine   rogue · at a terminal", "account", "! Bash  nix flake check"]
        {
            assert!(screen.contains(want), "{want:?} missing from the preview\n{screen}");
        }
        // its conversation, the end of it, once followed (item 12); tab gives it the keys
        let (node, id) = s.selected_session().unwrap();
        let o = saarthi_core::opened::OpenedSession::new(node, id, false, None);
        let line = |seq: u64, role: saarthi_core::Role, text: &str| saarthi_core::Item {
            id: seq.to_string(),
            seq,
            time_ms: seq as i64,
            role,
            text: text.into(),
            ..Default::default()
        };
        let mut items = vec![line(1, saarthi_core::Role::User, "first prompt")];
        items.extend((2..60).map(|k| line(k, saarthi_core::Role::Assistant, &format!("reply {k}"))));
        o.view().push(items);
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(140, 30)).unwrap();
        let draw_it = |t: &mut ratatui::Terminal<ratatui::backend::TestBackend>, s: &State| {
            t.draw(|f| draw(f, s, None, Some(&o), 10 * 60_000)).unwrap();
            let buf = t.backend().buffer().clone();
            (0..30u16)
                .map(|y| (0..140u16).map(|x| buf[(x, y)].symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let screen = draw_it(&mut t, &s);
        assert!(screen.contains("reply 59") && !screen.contains("first prompt"), "the end\n{screen}");
        assert_eq!(s.key(Key::Right), None);
        assert!(s.preview_focus && s.tab == Tab::Agents, "→ moved to the preview");
        s.key(Key::Home);
        let screen = draw_it(&mut t, &s);
        assert!(screen.contains("first prompt") && !screen.contains("reply 59"), "its top\n{screen}");
        assert!(screen.contains("← back"), "{screen}");
        // Home then PgUp stays at the top, no overflow (T12); the top is kept as drawn
        s.key(Key::PageUp);
        draw_it(&mut t, &s);
        assert_eq!(s.preview_back.get(), s.preview_max.get());
        assert_eq!(s.key(Key::Char('y')), Some(Action::CopyPreview), "item 13");
        assert_eq!(s.key(Key::Char('V')), Some(Action::SelectPreview));
        let (lines, starts) = crate::tui::session::conversation_text(&o);
        assert_eq!(lines.first().map(String::as_str), Some("❯ first prompt"));
        assert!(
            starts.iter().all(|&k| k >= lines.len() || !lines[k].is_empty()),
            "a row starts on its text, not the blank before it (T16)"
        );
        assert_eq!(lines.last().map(String::as_str), Some("reply 59"));
        assert_eq!(starts.len(), o.view().len() as usize);
        s.select("the conversation", lines, usize::MAX);
        let screen = draw_it(&mut t, &s);
        assert!(screen.contains("Select from the conversation · 1 line") && screen.contains("▸ reply 59"), "{screen}");
        s.key(Key::Up);
        s.key(Key::Up);
        let screen = draw_it(&mut t, &s);
        assert!(screen.contains("· 3 lines"), "{screen}");
        assert!(matches!(s.key(Key::Char('y')), Some(Action::Copy { ref what, .. }) if what == "3 lines"));
        assert_eq!(s.mode(), &Mode::Normal);
        s.key(Key::End);
        s.key(Key::Esc);
        assert!(!s.preview_focus && s.mode() == &Mode::Normal);
        assert_eq!(s.preview_back.get(), 0);
        // another tab takes the focus away (T14)
        s.key(Key::Char('l'));
        assert!(s.preview_focus);
        s.key(Key::Char('3'));
        s.key(Key::Char('1'));
        assert!(!s.preview_focus);
        // a window too small for the preview follows none, and → is not given to it (T13)
        text(&s, 80, 20);
        assert_eq!(s.preview_wanted(), None);
        text(&s, 140, 30);
        assert!(s.preview_wanted().is_some());
        // Tab changes tabs again, preview or not (the owner, 2026-12-16)
        s.key(Key::BackTab);
        assert_eq!(s.tab, Tab::Stats);
        s.key(Key::Tab);
        assert_eq!(s.tab, Tab::Agents);
        // every key, where the person is first, scrolling (item 6)
        s.key(Key::Char('?'));
        let screen = text(&s, 110, 22);
        assert!(screen.contains("Agents  (here)") && screen.contains("v  "), "{screen}");
        s.key(Key::End);
        let screen = text(&s, 110, 22);
        assert!(
            screen.contains("Forms and filters") && !screen.contains("Agents  (here)"),
            "the end of the list\n{screen}"
        );
        // kept within the list: ↑ answers at once after End (pre-review T11)
        let max = s.help_max.get();
        assert!(max > 0 && s.mode() == &Mode::Help { scroll: max }, "{:?} {max}", s.mode());
        s.key(Key::PageDown);
        s.key(Key::Up);
        assert_eq!(s.mode(), &Mode::Help { scroll: max - 1 });
        // in a narrow window too, the last key is reachable
        text(&s, 50, 22);
        s.key(Key::End);
        let narrow = text(&s, 50, 22);
        assert!(narrow.contains("cancel"), "the last key\n{narrow}");
        s.key(Key::Esc);
        s.no_preview = true;
        let screen = text(&s, 110, 22);
        for want in [
            "◆ saarthi",
            "1 Agents",
            "4 Accounts",
            "2/3 machines up · 2 live sessions · 1 waiting for you",
            "── waiting for you",
            "! Bash  nix flake check",
            "⏎ open · a allow · d deny",
            "── working",
            "◐ saarthi",
            "saarthi · ghost001 · terminal",
            "needs you",
            "work 5h 3% · 7d 37%",
        ] {
            assert!(screen.contains(want), "{want:?} missing from\n{screen}");
        }
        // the accounts keep their line while something is said, with when each window resets;
        // what was said gives the keys their line back once it is old
        s.tokens[0].five_hour_resets_s = Some((10 * 60_000 + 2 * 3_600_000) / 1000);
        s.say("labelled", false);
        s.status_ms = 10 * 60_000;
        let screen = text(&s, 110, 22);
        assert!(screen.contains("labelled") && screen.contains("work 5h 3% ↻2h00m · 7d 37%"), "{screen}");
        s.status_ms = 0;
        let screen = text(&s, 110, 22);
        assert!(!screen.contains("labelled") && screen.contains("→ preview"), "{screen}");
        assert_eq!((until(45 * 60_000), until(26 * 3_600_000 + 60_000)), ("45m".to_string(), "1d2h".to_string()));
        // a session's running background shells, on its card and in the counts
        let shell = |status: &str| saarthi_proto::event::v1::BackgroundTask {
            id: "b".into(),
            status: status.into(),
            ..Default::default()
        };
        s.sessions.values_mut().next().unwrap().background_tasks =
            vec![shell("running"), shell("running"), shell("completed")];
        let screen = text(&s, 110, 22);
        assert!(screen.contains("· 2 shells in the background") && screen.contains("◌ 2 shells"), "{screen}");
        s.key(Key::Char('3'));
        let screen = text(&s, 110, 22);
        for want in ["3 Machines", "● ghost001", "○ curiosity", "offline", "account work", "⏎ its health"] {
            assert!(screen.contains(want), "{want:?} missing from the machines\n{screen}");
        }
        s.key(Key::Char('4'));
        let screen = text(&s, 110, 22);
        for want in ["work", "5 hours", "7 days", "3%", "e token expiry"] {
            assert!(screen.contains(want), "{want:?} missing from the accounts\n{screen}");
        }
        assert_eq!(s.key(Key::Char('2')), Some(Action::HistoryLoad { more: false }), "the first page, once");
        let screen = text(&s, 110, 22);
        assert!(screen.contains("every session · all machines") && screen.contains("No sessions yet."), "{screen}");
        s.key(Key::Char('1'));
        s.key(Key::Char('n'));
        let form = text(&s, 110, 24);
        assert!(
            form.contains("New session")
                && form.contains("Node  ghost001")
                && form.contains("/home/ank/workspace▏")
                && form.contains("node default (work)"),
            "{form}"
        );
    }

    #[test]
    fn paths_and_ages_read_short() {
        assert_eq!(home("/Users/me/workspace/x"), "~/workspace/x");
        assert_eq!(home("/home/me"), "~");
        assert_eq!(home("/srv/x"), "/srv/x");
        assert_eq!(ago(0, 30_000), "just now");
        assert_eq!(ago(0, 5 * 60_000), "5 min ago");
        assert_eq!(ago(0, 3 * 3_600_000), "3 h ago");
        assert_eq!(ago(0, 3 * 86_400_000), "3 d ago");
    }

    #[test]
    fn an_open_session_shows_its_conversation_folded_with_the_cursor_on_the_last_row() {
        use saarthi_core::{Item, Role, ToolKind, ToolResult};
        let mut s = sample();
        let item = |seq: u64, role: Role, text: &str| Item {
            id: seq.to_string(),
            seq,
            time_ms: 60_000 + seq as i64 * 1000,
            role,
            text: text.into(),
            ..Default::default()
        };
        let o = saarthi_core::opened::OpenedSession::new("a".into(), "s1".into(), false, None);
        let rows = o.view().push(vec![
            item(1, Role::User, "fix the test"),
            Item {
                kind: ToolKind::Shell,
                tool: "Bash".into(),
                result: Some(ToolResult { text: "ok\nok".into(), ..Default::default() }),
                ..item(2, Role::Tool, "cargo test")
            },
            item(4, Role::Assistant, "It **passes** now."),
            item(5, Role::Turn, "4 s · $0.01"),
        ]);
        s.open("r", "s2", rows as usize);
        {
            let sc = s.screen.as_mut().unwrap();
            sc.model = Some(("Opus 5.5".into(), "high".into()));
            sc.context = Some((42_000, 100_000));
            sc.cost = 1.5;
            sc.queued = vec![("q1".into(), "and then the docs".into())];
        }
        let screen = shown(&s, Some(&o), 100, 30);
        assert!(screen.contains("Opus 5.5 high · 42% context · $1.50"), "{screen}");
        assert!(screen.contains("Bash  nix flake check") && screen.contains("❯ 1. Yes"), "the request's box: {screen}");
        assert!(screen.contains("⏳") && screen.contains("and then the docs"), "{screen}");
        assert!(screen.contains("❯ fix the test"), "{screen}");
        assert!(screen.contains("✻ Worked for 4s · 1 command  (⏎ for every step)"), "{screen}");
        assert!(screen.contains("⏺ It passes now."), "{screen}");
        assert!(!screen.contains("cargo test"), "the tool call folds with its turn: {screen}");
        assert!(screen.contains("▌") && screen.contains("4 s · $0.01"), "{screen}");
        // without the request the prompt box is there
        s.pending.clear();
        let screen = shown(&s, Some(&o), 100, 30);
        assert!(screen.contains("> ▏type a prompt for Claude"), "{screen}");
        // the turn opened, the call shows with the first lines of its output
        o.view().set_open(1, true);
        s.rows_changed(o.view().len() as usize, 0);
        let screen = shown(&s, Some(&o), 100, 30);
        assert!(screen.contains("⏺ Ran cargo test") && screen.contains("⎿  ok"), "{screen}");
    }
}
