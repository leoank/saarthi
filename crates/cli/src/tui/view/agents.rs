//! The Agents tab: the list and the preview beside it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Padding, Paragraph};
use saarthi_core::format::{ago, amount, short_path};
use saarthi_core::projects::PROJECT;
use saarthi_core::session_info;
use saarthi_core::vocabulary::{SessionState, session_state, state_sign, state_word};
use saarthi_proto::event::v1::{Launch, Session};

use crate::tui::state::{PAGE_ROWS, Row, State, summary};
use crate::tui::theme::{self as t, Ink};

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
    let mut counts = vec![Span::styled(
        format!(
            " {up}/{} machines up · {} live session{}",
            s.nodes.len(),
            s.sessions.len(),
            if s.sessions.len() == 1 { "" } else { "s" }
        ),
        t::dim(),
    )];
    if !s.pending.is_empty() {
        counts.push(Span::styled(format!(" · {} waiting for you", s.pending.len()), t::asks()));
    }
    let shells: usize = s.sessions.values().map(crate::tui::state::running_shells).sum();
    if shells > 0 {
        counts.push(Span::styled(format!(" · {} in the background", crate::tui::state::shells(shells)), t::works()));
    }
    let phrases = {
        let name = s.nodes.get(&s.filter.node_id).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
        saarthi_core::lists::filter_phrases(&s.filter, name, s.you.clone(), true)
    };
    let filter = if phrases.is_empty() {
        Span::styled("all sessions ", t::dim())
    } else {
        Span::styled(format!("only {} ", phrases.join(" · ")), t::strong())
    };
    f.render_widget(Paragraph::new(t::ends(counts, vec![filter], area.width as usize)), summary_area);

    let rows = s.rows();
    if rows.is_empty() {
        let text = vec![
            Line::from(""),
            t::heading(t::QUIET, None, Span::raw(""), t::soft(), t::rule(), list_area.width as usize),
            Line::from(""),
            Line::from("   No live sessions on any machine.").ink(t::text()),
            Line::from("   n starts one on a machine that allows it.").ink(t::dim()),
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
    // A line of rest under each row, where the window is high enough for more than a few.
    let airy = list_area.height >= 24;
    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .map(|(k, row)| {
            let mut lines = match row {
                Row::Section(label, n) => return ListItem::new(section(label, *n, width, k > 0, airy)),
                Row::Waiting(node, id) => request_row(s, node, id, now_ms, width - 1),
                Row::Session(node, id) => match s.sessions.get(&(node.clone(), id.clone())) {
                    Some(sess) => session_row(s, sess, now_ms, width - 1),
                    None => Vec::new(),
                },
            };
            let on = k == s.row;
            for l in &mut lines {
                l.spans.insert(0, t::mark(on));
                if on {
                    *l = std::mem::take(l).ink(t::chosen());
                }
            }
            if airy {
                lines.push(Line::from(""));
            }
            ListItem::new(lines)
        })
        .collect();
    s.preview_shown.set(preview_area.is_some());
    let mut state = ListState::default().with_selected(Some(s.row));
    f.render_stateful_widget(List::new(items), list_area, &mut state);
    if let Some(area) = preview_area {
        preview(f, area, s, previewed, now_ms);
    }
}

/// A heading of the list: what waits is in the colour of that, and nothing else is.
fn section(label: &str, n: usize, width: usize, after: bool, airy: bool) -> Vec<Line<'static>> {
    let (word, ink, line) = match label {
        "waiting for you" => (t::NEEDS_YOU, t::asks(), t::asks_rule()),
        "working" => (t::WORKING, t::works(), t::rule()),
        _ => (t::READY, t::soft(), t::rule()),
    };
    let note = Span::styled(format!("{n} "), if word == t::NEEDS_YOU { t::asks() } else { t::soft() });
    let mut out = vec![t::heading(word, None, note, ink, line, width)];
    if t::hangs() || airy {
        out.push(Line::from(""));
    }
    // Where rows have a line of rest under them, that parts the sections too.
    if after && !airy {
        out.insert(0, Line::from(""));
    }
    out
}

/// A row of the list: how it stands and its title, with where and when at the right end; under them what it wants or
/// said last, with what it works on.
fn row(
    sign: Span<'static>,
    title: String,
    right: Vec<Span<'static>>,
    said: Vec<Span<'static>>,
    works_on: Vec<Span<'static>>,
    width: usize,
) -> Vec<Line<'static>> {
    let width = width.saturating_sub(1);
    vec![
        t::ends(vec![Span::raw(" "), sign, Span::raw(" "), Span::styled(title, t::strong())], right, width),
        t::ends([vec![Span::raw("   ")], said].concat(), works_on, width),
    ]
}

/// Where and when, a machine by its strokes and name.
fn whence(machine: &str, age: String) -> Vec<Span<'static>> {
    vec![
        Span::styled(format!("{} ", t::strokes(machine)), t::dim()),
        Span::styled(machine.to_string(), t::soft()),
        Span::styled(format!(" {:>10}", age), t::dim()),
    ]
}

fn request_row(s: &State, node: &str, id: &str, now_ms: i64, width: usize) -> Vec<Line<'static>> {
    let Some((_, p)) = s.pending.iter().find(|(n, p)| n == node && p.id == id) else { return Vec::new() };
    let machine = s.nodes.get(node).map(|n| n.name.clone()).unwrap_or_default();
    let sess = s.sessions.get(&(node.to_string(), p.session_id.clone()));
    let title = sess.map(card_title).unwrap_or_else(|| "a session".into());
    let asks = match p.kind() {
        saarthi_proto::event::v1::PendingKind::Question => {
            format!("asks: {}", summary(p).trim_start_matches("Question").trim())
        }
        _ => format!("allow {}", summary(p)),
    };
    row(
        Span::styled(state_sign(SessionState::NeedsYou), t::asks()),
        title,
        whence(&machine, ago(p.created_ms, now_ms)),
        vec![Span::styled(asks, t::asks())],
        sess.map(works_on).unwrap_or_default(),
        width,
    )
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
    // Beside the list a line parts them, under it another; it is lit while the keys are here.
    let beside = area.x > 0;
    let block = Block::default()
        .borders(if beside { Borders::LEFT } else { Borders::TOP })
        .border_style(if s.preview_focus { t::place() } else { t::rule() })
        .padding(Padding::horizontal(if beside { 2 } else { 1 }));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some((node, id)) = s.selected_session() else {
        f.render_widget(Paragraph::new(Line::from("Nothing under the cursor.").ink(t::dim())), inner);
        return;
    };
    let Some(sess) = s.sessions.get(&(node.clone(), id.clone())) else {
        f.render_widget(Paragraph::new(Line::from("Its session is not listed.").ink(t::dim())), inner);
        return;
    };
    let width = inner.width as usize;
    let waiting = s.waiting_for(&node, &id);
    let state = session_state(&session_info(sess.clone()), waiting as u32);
    let sign = if state == SessionState::Working { t::wheel(now_ms).to_string() } else { state_sign(state) };
    let state = Span::styled(format!("{sign} {}", standing(sess, state)), t::state(state));
    // Everything item 5 showed, as it showed it (the owner, after item 12 shortened it).
    let field = |label: &str, value: String| {
        Line::from(vec![Span::styled(format!("{label:<9} "), t::dim()), Span::styled(value, t::soft())])
    };
    let mut head = vec![Line::from(vec![Span::styled(format!("{}  ", card_title(sess)), t::strong()), state])];
    let machine = s.nodes.get(&node).map(|n| n.name.clone()).unwrap_or_else(|| "a gone machine".into());
    let how = match sess.launch() {
        Launch::Wrapper => "at a terminal, under saarthi run",
        Launch::Spawned => "headless, started from saarthi",
        _ => "at a terminal, plain claude",
    };
    head.push(field("machine", format!("{machine}, {how}")));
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
        head.push(field("project", "none yet · P files it".into()));
    }
    if !sess.labels.is_empty() {
        let labels: std::collections::BTreeMap<_, _> = sess.labels.iter().collect();
        head.push(field("labels", labels.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")));
    }
    // What waits on the person.
    for (_, p) in s.pending.iter().filter(|(n, p)| n == &node && p.session_id == id) {
        head.push(Line::from(Span::styled(
            format!("{} {}", state_sign(SessionState::NeedsYou), summary(p)),
            t::asks(),
        )));
    }
    // Its running shells with their whole commands.
    let running: Vec<_> = sess.background_tasks.iter().filter(|shell| shell.status == "running").collect();
    if !running.is_empty() {
        head.push(Line::from(""));
        let shells = format!("{} {} in the background", t::wheel(now_ms), crate::tui::state::shells(running.len()));
        head.push(Line::from(Span::styled(shells, t::works())));
        for shell in running {
            let what = if shell.command.is_empty() { &shell.description } else { &shell.command };
            head.push(Line::from(Span::styled(format!("  {what}  ({})", ago(shell.started_ms, now_ms)), t::soft())));
        }
    }
    // Wrapped here, so the conversation below starts where the details end.
    let head: Vec<Line> = head
        .into_iter()
        .flat_map(|l| {
            if l.width() <= width {
                return vec![l];
            }
            // A field's value goes on under itself.
            let indent = if l.spans.len() == 2 && l.spans[0].width() == 10 { 10 } else { 2 };
            let pieces: Vec<_> = l.spans.into_iter().map(|s| (s.content.to_string(), s.style)).collect();
            crate::tui::session::wrap(&pieces, width, indent)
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
                    .ink(t::dim()),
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
                Span::styled("suggests  ", t::dim()),
                Span::styled(sess.prompt_suggestion.clone(), t::soft()),
            ])),
            at,
        );
    }
}

/// How a session stands, in words: with its turn over, what works is its agents.
fn standing(sess: &Session, state: SessionState) -> String {
    match state {
        SessionState::Working if !crate::tui::state::busy(sess) && !sess.agents.is_empty() => {
            saarthi_core::agents::agents_said(&session_info(sess.clone()).agents)
        }
        state => state_word(state),
    }
}

/// A session's title: its own, else its directory's name.
fn card_title(sess: &Session) -> String {
    if sess.title.is_empty() { place(&sess.cwd).0 } else { sess.title.clone() }
}

/// What a session works on, `parcel:retry-queue`, and the project it is of, or that it has none.
fn works_on(sess: &Session) -> Vec<Span<'static>> {
    let (mut place, _) = place(&sess.cwd);
    if !sess.git_branch.is_empty() {
        place = format!("{place}:{}", sess.git_branch);
    }
    let mut out = vec![Span::styled(place, t::dim())];
    match sess.labels.get(PROJECT) {
        Some(p) => out.push(Span::styled(format!("  {p}"), t::soft())),
        None => out.push(Span::styled("  no project: P", t::dim())),
    }
    out
}

/// A live session: how it stands and its title, and the start of Claude's last reply.
fn session_row(s: &State, sess: &Session, now_ms: i64, width: usize) -> Vec<Line<'static>> {
    let waiting = s.waiting_for(&sess.node_id, &sess.id);
    let state = session_state(&session_info(sess.clone()), waiting as u32);
    let sign = if state == SessionState::Working { t::wheel(now_ms).to_string() } else { state_sign(state) };
    let machine = s.nodes.get(&sess.node_id).map(|n| n.name.clone()).unwrap_or_default();
    let running = crate::tui::state::running_shells(sess);
    let reply = sess.last_reply.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
    // What the section over it does not say: that it waits, its agents, its shells.
    let mut notes = Vec::new();
    if state == SessionState::NeedsYou {
        notes.push(state_word(state));
    } else if !sess.agents.is_empty() {
        notes.push(saarthi_core::agents::agents_said(&session_info(sess.clone()).agents));
    }
    if running > 0 {
        notes.push(crate::tui::state::shells(running));
    }
    let mut said = Vec::new();
    if !notes.is_empty() {
        let style = if state == SessionState::NeedsYou { t::asks() } else { t::works() };
        said.push(Span::styled(format!("{}  ", notes.join(", ")), style));
    }
    said.push(Span::styled(reply, t::soft()));
    row(
        Span::styled(sign, t::state(state)),
        card_title(sess),
        whence(&machine, ago(sess.started_ms, now_ms)),
        said,
        works_on(sess),
        width,
    )
}
