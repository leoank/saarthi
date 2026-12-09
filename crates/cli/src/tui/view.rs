//! Drawing the app: a bar of tabs along the top (Agents, History, Machines, Accounts), the
//! place the tab shows, a line for what just happened and the keys, and a box over it all for
//! the current mode. A session opened from the agents takes the whole window
//! (`session.rs`).

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph, Wrap};
use saarthi_proto::control::v1::Node;
use saarthi_proto::event::v1::{Launch, Session};

use super::state::{FORM_FIELDS, MODELS, MODES, Mode, Purpose, Row, State, Tab, busy, summary};

/// Terracotta, as in the app.
pub const ACCENT: Color = Color::Rgb(0xd9, 0x77, 0x57);
/// The selected card's background.
const SELECTED: Color = Color::Indexed(236);

pub fn draw(f: &mut Frame, s: &State, open: Option<&saarthi_core::opened::OpenedSession>, now_ms: i64) {
    if let (Some(sc), Some(o)) = (&s.screen, open) {
        let [top, main] = Layout::vertical([Constraint::Length(1), Constraint::Min(6)]).areas(f.area());
        header(f, top, s, false);
        let session = s.sessions.get(&(sc.node.clone(), sc.session.clone()));
        let waiting: Vec<_> = s.waiting().into_iter().filter(|(n, p)| n == &sc.node && p.session_id == sc.session).map(|(_, p)| p).collect();
        super::session::draw(f, main, sc, s.mode(), o, session, &waiting, now_ms);
        overlay(f, s);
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
        Tab::Agents => agents(f, main, s, now_ms),
        Tab::History => history(f, main),
        Tab::Machines => machines(f, main, s, now_ms),
        Tab::Accounts => accounts(f, main, s, now_ms),
    }
    f.render_widget(Paragraph::new(status_line(s, now_ms)), status);
    f.render_widget(Paragraph::new(keys_line(s)).dim(), keys);
    overlay(f, s);
}

/// The brand, the tabs and, at the right, the hub and its link.
fn header(f: &mut Frame, area: Rect, s: &State, tabs: bool) {
    let mut spans = vec![Span::raw(" ◆ saarthi ").fg(ACCENT).bold()];
    if tabs {
        for (i, t) in Tab::ALL.iter().enumerate() {
            spans.push(Span::raw(" "));
            let label = format!(" {} {} ", i + 1, t.label());
            spans.push(if *t == s.tab { Span::raw(label).fg(Color::Black).bg(ACCENT).bold() } else { Span::raw(label).dim() });
        }
    }
    let hub = s.hub.trim_start_matches("http://").trim_start_matches("https://").to_string();
    let link = if s.linked { Span::raw("● ").fg(Color::Green) } else { Span::raw("● ").fg(Color::Yellow) };
    let right = vec![link, Span::raw(hub).dim(), Span::raw(if s.linked { " " } else { " reconnecting… " }).fg(Color::Yellow)];
    let used: usize = spans.iter().map(|sp| sp.width()).sum::<usize>() + right.iter().map(|sp| sp.width()).sum::<usize>();
    spans.push(Span::raw(" ".repeat((area.width as usize).saturating_sub(used))));
    spans.extend(right);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// What just happened, or else the accounts' usage at a glance.
fn status_line(s: &State, now_ms: i64) -> Line<'static> {
    if let Some((text, error)) = &s.status {
        let style = if *error { Style::new().fg(Color::Red) } else { Style::new().fg(Color::Green) };
        return Line::from(vec![Span::raw(" "), Span::styled(text.clone(), style)]);
    }
    accounts_line(s, now_ms)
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
fn agents(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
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
    let filter = Span::raw("filter: all sessions (coming) ").dim();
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
                    Line::from(vec![Span::raw(head).fg(color), Span::raw("─".repeat(fill)).fg(color).dim(), Span::raw(tail).dim()]),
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
                        Span::raw(if question { "   ⏎ open · a answer · d decline" } else { "   ⏎ open · a allow · d deny" }).dim(),
                    ]),
                ])
            }
            Row::Session(node, id) => match s.sessions.get(&(node.clone(), id.clone())) {
                Some(sess) => session_card(s, sess, now_ms, width),
                None => ListItem::new(""),
            },
        })
        .collect();
    let mut state = ListState::default().with_selected(Some(s.row));
    let list = List::new(items).highlight_style(Style::new().bg(SELECTED)).highlight_symbol(Line::from("▌").fg(ACCENT));
    f.render_stateful_widget(list, list_area, &mut state);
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
    } else if busy(sess) {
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
    let used = 4 + title.chars().count() + state.width();
    let first = Line::from(vec![
        Span::raw(" "),
        mark,
        Span::raw(format!(" {title}")).bold(),
        Span::raw(" ".repeat(width.saturating_sub(used + 2).max(2))),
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

/// Ended sessions: not in the terminal yet.
fn history(f: &mut Frame, area: Rect) {
    placeholder(
        f,
        area,
        "History",
        &[
            "Ended sessions by machine and day, a search across every transcript, and",
            "resuming one where it stopped: coming next in this phase.",
            "",
            "Until then: saarthi ctl history, saarthi ctl search <words>, or the app's History.",
        ],
    );
}

/// The machines the hub knows, with what the hub says of each now; their health and
/// keep-awake are still to come.
fn machines(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let mut lines = vec![Line::from("")];
    for n in s.sorted_nodes() {
        lines.extend(machine_card(s, n, now_ms));
        lines.push(Line::from(""));
    }
    if s.nodes.is_empty() {
        lines.push(Line::from("  No machine has linked to the hub yet.").dim());
    }
    lines.push(Line::from(vec![
        Span::raw("  coming: ").fg(ACCENT),
        Span::raw("each machine's health (its node, Claude Code, disk) and switching keep-awake from here").dim(),
    ]));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn machine_card(s: &State, n: &Node, now_ms: i64) -> Vec<Line<'static>> {
    let dot = if n.connected { Span::raw(" ● ").fg(Color::Green) } else { Span::raw(" ○ ").dim() };
    let mut facts = vec![if n.connected { "online".to_string() } else { format!("offline, seen {}", ago(n.last_seen_ms, now_ms)) }];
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
    let mut lines = vec![Line::from(vec![dot, Span::raw(n.name.clone()).bold(), Span::raw(format!("   {}", facts.join(" · "))).dim()])];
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
    let color = if pct >= 90.0 { Color::Red } else if pct >= 70.0 { Color::Yellow } else { ACCENT };
    Span::raw(format!("{}{}", "█".repeat(full), "░".repeat(width - full))).fg(color)
}

/// The Claude accounts with their usage and expiry; changing them is still to come.
fn accounts(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let mut lines = vec![Line::from("")];
    if s.tokens.is_empty() {
        lines.push(Line::from("  No Claude accounts on the hub.").dim());
    }
    for t in &s.tokens {
        let days = (t.expires_ms - now_ms) / 86_400_000;
        let mut head = vec![Span::raw("  "), Span::raw(t.name.clone()).bold()];
        let left = Span::raw(format!("   token expires in {days} d{}", if t.expiry_set { "" } else { " (estimated)" }));
        head.push(if days < 30 { left.fg(Color::Red) } else { left.dim() });
        if !t.default_model.is_empty() {
            head.push(Span::raw(format!(" · default model {}", t.default_model)).dim());
        }
        lines.push(Line::from(head));
        if t.usage_ms > 0 {
            for (label, pct) in [("5 hours", t.five_hour_pct), ("7 days ", t.seven_day_pct)] {
                let mut l = vec![Span::raw(format!("    {label}  "))];
                match pct {
                    Some(p) => {
                        l.push(bar(p, 24));
                        l.push(Span::raw(format!(" {p:.0}%")));
                    }
                    None => l.push(Span::raw("–").dim()),
                }
                lines.push(Line::from(l));
            }
            lines.push(Line::from(format!("    usage as of {}", ago(t.usage_ms, now_ms))).dim());
        } else {
            lines.push(Line::from("    no usage seen yet").dim());
        }
        lines.push(Line::from(""));
    }
    lines.push(Line::from(vec![
        Span::raw("  coming: ").fg(ACCENT),
        Span::raw("setting a token's expiry, each machine's default account and each account's default model from here").dim(),
    ]));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

/// A page still to be built: what it will hold, and where to find it meanwhile.
fn placeholder(f: &mut Frame, area: Rect, title: &str, text: &[&str]) {
    let width = text.iter().map(|l| l.chars().count()).max().unwrap_or(40) as u16 + 6;
    let height = text.len() as u16 + 4;
    let rect = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 3,
        width: width.min(area.width),
        height: height.min(area.height),
    };
    let mut lines = vec![Line::from("")];
    lines.extend(text.iter().map(|l| Line::from(format!(" {l}"))));
    f.render_widget(Paragraph::new(lines).block(block(&format!("{title} · coming"), false)), rect);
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
        let pct = |p: Option<f64>| p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "–".into());
        if t.usage_ms > 0 {
            spans.push(Span::raw(format!(" 5h {} · 7d {}", pct(t.five_hour_pct), pct(t.seven_day_pct))).dim());
        }
        let days = (t.expires_ms - now_ms) / 86_400_000;
        let left = Span::raw(format!(" · {days}d left"));
        spans.push(if days < 30 { left.fg(Color::Red) } else { left.dim() });
    }
    Line::from(spans)
}

fn keys_line(s: &State) -> String {
    let keys = match s.mode() {
        Mode::Normal => match s.tab {
            Tab::Agents => " ↑↓ move · ⏎ open · p prompt · a/d answer · i interrupt · x end · n new · 1-4 tabs · ? keys · q quit",
            _ => " 1-4 or tab switch · n new session · r reload · ? keys · q quit",
        },
        Mode::Input { .. } => " type, ctrl-j new line, ⏎ send, esc cancel",
        Mode::Model { .. } => " ↑↓ pick  ⏎ switch  esc cancel",
        Mode::Tasks { .. } => " ↑↓ pick  ⏎ its output  s stop it  esc back",
        Mode::Output { .. } => " ↑↓ PgUp PgDn scroll  Home End  r again  s stop it  esc back",
        Mode::ConfirmKill { .. } => " y end it, anything else cancels",
        Mode::Answer { .. } => " ↑↓ move · a number picks · space ticks (multi) · type on the last · ⏎ next / send · esc cancel",
        Mode::New(_) => " tab/↑↓ field  ←→ change  type to edit  ⏎ start  esc cancel",
        Mode::Help => " any key closes",
    };
    keys.to_string()
}

fn overlay(f: &mut Frame, s: &State) {
    match s.mode() {
        Mode::Normal => {}
        Mode::Help if s.screen.is_some() => {
            let text = vec![
                Line::from("A session, as in Claude Code: type a prompt in the box").bold(),
                Line::from("  ⏎          send it; with the box empty, fold or open the row under the cursor"),
                Line::from("             (a turn's every step; a tool's whole output, thinking, a summary)"),
                Line::from("  ctrl-j     a new line · ctrl-w delete a word · esc clear what is typed"),
                Line::from("  ↑↓         a row; through a row taller than the window, a line"),
                Line::from("  PgUp PgDn  ten rows · Home the top (older lines come in) · End the end"),
                Line::from("  ctrl-p/n   your previous or next prompt"),
                Line::from("  ctrl-c     interrupt Claude · ctrl-x end the session (asks first)"),
                Line::from("  ctrl-o     the model it replies with · shift+tab the next permission mode"),
                Line::from("  ctrl-u/k   send the first queued prompt now, or drop it"),
                Line::from("  ctrl-b     the shells Claude runs in the background: their output, stop one"),
                Line::from("  a request  ↑↓ or 1 2 choose, ⏎ decides (No asks what to tell Claude)"),
                Line::from("  esc        back to the dashboard · ctrl-q quit"),
            ];
            popup(f, "Keys", text, 84, 15);
        }
        Mode::Help => {
            let text = vec![
                Line::from("Agents").bold(),
                Line::from("  ↑↓ / j k   move between requests and sessions"),
                Line::from("  ⏎          open the session (a request: its session, where the box asks it)"),
                Line::from("  a / d      allow or answer, or deny, the request (or the session's first)"),
                Line::from("  p          send the session a prompt · i interrupt it · x end it"),
                Line::from(""),
                Line::from("Anywhere").bold(),
                Line::from("  1-4, tab   Agents, History, Machines, Accounts"),
                Line::from("  n          start a session · r reload · q quit"),
            ];
            popup(f, "Keys", text, 84, 11);
        }
        Mode::Input { purpose, text } => {
            let title = match purpose {
                Purpose::Prompt { .. } => "Prompt",
                Purpose::Deny { .. } => "Deny, with a message for Claude (optional)",
            };
            let mut lines: Vec<Line> = text.split('\n').map(|l| Line::from(l.to_string())).collect();
            if let Some(last) = lines.last_mut() {
                last.push_span(Span::raw("▏"));
            }
            let h = lines.len() as u16 + 2;
            popup(f, title, lines, 70, h.min(14));
        }
        Mode::ConfirmKill { node, session } => {
            let name = s
                .sessions
                .get(&(node.clone(), session.clone()))
                .map(|x| x.cwd.clone())
                .unwrap_or_default();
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
            let lines = super::session::question_lines(questions, *at, *cursor, picks, own, width.saturating_sub(2) as usize);
            let height = lines.len() as u16 + 2;
            popup(f, "Claude asks", lines, width, height);
        }
        Mode::Model { at, .. } => {
            let lines: Vec<Line> = super::state::SESSION_MODELS
                .iter()
                .enumerate()
                .map(|(k, m)| {
                    let line = Line::from(format!("{} {m}", if k == *at { "▸" } else { " " }));
                    if k == *at { line.fg(ACCENT).bold() } else { line }
                })
                .collect();
            let h = lines.len() as u16 + 2;
            popup(f, "Reply with", lines, 30, h);
        }
        Mode::Tasks { node, session, at } => {
            let width = 90.min(f.area().width.saturating_sub(4));
            let lines: Vec<Line> = s
                .tasks(node, session)
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let what = if t.command.is_empty() { &t.description } else { &t.command };
                    let what: String = what.lines().next().unwrap_or_default().chars().take(width.saturating_sub(18) as usize).collect();
                    let mark = if t.status == "running" { "●" } else { "○" };
                    let line = Line::from(vec![
                        Span::raw(format!("{} {mark} ", if k == *at { "▸" } else { " " })),
                        Span::raw(format!("{:<10}", t.status)).dim(),
                        Span::raw(what),
                    ]);
                    if k == *at { line.fg(ACCENT).bold() } else { line }
                })
                .collect();
            let h = lines.len() as u16 + 2;
            popup(f, "Background shells", lines, width, h);
        }
        Mode::Output { task, text, truncated, back, .. } => {
            let area = f.area();
            let (w, h) = (area.width.saturating_sub(4), area.height.saturating_sub(4));
            let all: Vec<&str> = text.lines().collect();
            let shown = h.saturating_sub(2) as usize;
            let end = all.len().saturating_sub(*back).max(shown.min(all.len()));
            let mut lines: Vec<Line> = all[end.saturating_sub(shown)..end].iter().map(|l| Line::from(l.to_string())).collect();
            if all.is_empty() {
                lines.push(Line::from("(nothing yet)").dim());
            }
            let title = if *truncated { format!("{task} · its end") } else { task.clone() };
            popup(f, &title, lines, w, h);
        }
        Mode::New(form) => {
            let nodes = s.spawnable();
            let Some(node) = nodes.get(form.node.min(nodes.len().saturating_sub(1))) else {
                return;
            };
            let accounts = s.account_choices(node);
            let account = accounts.get(form.account).map(|a| a.0.clone()).unwrap_or_default();
            let fields: [(&str, String, bool); FORM_FIELDS] = [
                ("Node", node.name.clone(), true),
                ("Directory", form.cwd.clone(), false),
                ("Prompt", if form.prompt.is_empty() && form.field != 2 { "(none: starts idle)".into() } else { form.prompt.clone() }, false),
                ("Model", MODELS[form.model].0.to_string(), true),
                ("Permissions", MODES[form.mode].0.to_string(), true),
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
                lines.push(Line::from(vec![
                    Span::raw(format!("{label:>12}  ")).dim(),
                    Span::styled(value, style),
                ]));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(format!("Under {}", node.spawn_roots.iter().map(|r| home(r)).collect::<Vec<_>>().join(" or "))).dim());
            if MODES[form.mode].1 == "bypassPermissions" {
                lines.push(Line::from("Every tool runs without asking.").fg(Color::Red));
            }
            let height = lines.len() as u16 + 2;
            popup(f, "New session", lines, 80, height);
        }
    }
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
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(block(title, true));
    f.render_widget(p, rect);
}

/// The home directory as `~`.
fn home(path: &str) -> String {
    let mut parts = path.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("Users" | "home"), Some(_), rest) => format!("~/{}", rest.unwrap_or("")).trim_end_matches('/').to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    use crate::tui::state::{Key, State};
    use saarthi_proto::control::v1::{ClaudeToken, Node, PendingOnNode, update};
    use saarthi_proto::event::v1::{PendingKind, PendingRequest, Session, SessionStatus};

    fn text(s: &State, w: u16, h: u16) -> String {
        shown(s, None, w, h)
    }

    fn shown(s: &State, open: Option<&saarthi_core::opened::OpenedSession>, w: u16, h: u16) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, s, open, 10 * 60_000)).unwrap();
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
    fn the_dashboard_shows_nodes_sessions_requests_and_accounts() {
        let mut s = sample();
        let screen = text(&s, 110, 22);
        for want in [
            "◆ saarthi", "1 Agents", "4 Accounts", "2/3 machines up · 2 live sessions · 1 waiting for you",
            "── waiting for you", "! Bash  nix flake check", "⏎ open · a allow · d deny", "── working",
            "◐ saarthi", "saarthi · ghost001 · terminal", "needs you", "work 5h 3% · 7d 37%",
        ] {
            assert!(screen.contains(want), "{want:?} missing from\n{screen}");
        }
        s.key(Key::Char('3'));
        let screen = text(&s, 110, 22);
        for want in ["3 Machines", "● ghost001", "○ curiosity", "offline", "account work", "coming:"] {
            assert!(screen.contains(want), "{want:?} missing from the machines\n{screen}");
        }
        s.key(Key::Char('4'));
        let screen = text(&s, 110, 22);
        for want in ["work", "5 hours", "7 days", "3%", "coming:"] {
            assert!(screen.contains(want), "{want:?} missing from the accounts\n{screen}");
        }
        s.key(Key::Char('2'));
        assert!(text(&s, 110, 22).contains("History · coming"));
        s.key(Key::Char('1'));
        s.key(Key::Char('n'));
        let form = text(&s, 110, 24);
        assert!(form.contains("New session") && form.contains("Node  ghost001") && form.contains("/home/ank/workspace▏") && form.contains("node default (work)"), "{form}");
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
        use saarthi_core::{Item, Role};
        let mut s = sample();
        let item = |seq: u64, role: Role, tool: &str, text: &str| Item {
            seq,
            time_ms: 60_000 + seq as i64 * 1000,
            role,
            tool: tool.into(),
            text: text.into(),
            detail: None,
            diff: None,
            error: false,
        };
        let o = saarthi_core::opened::OpenedSession::new("a".into(), "s1".into(), false, None);
        let rows = o.view().push(vec![
            item(1, Role::User, "", "fix the test"),
            item(2, Role::Tool, "Bash", "cargo test"),
            item(3, Role::ToolResult, "", "ok\nok"),
            item(4, Role::Assistant, "", "It **passes** now."),
            item(5, Role::Turn, "", "4 s · $0.01"),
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
