//! Drawing the app: a bar of tabs along the top (Agents, History, Machines, Accounts), the
//! place the tab shows, a line for what just happened and the keys, and a box over it all for
//! the current mode. A session opened from the agents takes the whole window
//! (`session.rs`).

mod agents;
mod form;
mod help;
mod history;
mod machines;
mod overlay;
mod shells;
mod stats;
#[cfg(test)]
mod tests;
mod trust;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use super::state::{Mode, Row, State, Tab};
use super::theme::{self as t, Ink};
use agents::agents;
pub use agents::{card_title, stands, starter_title};
use history::history;
use machines::{accounts, machines};
use overlay::overlay;
use saarthi_core::format::until;
use saarthi_core::lists::begun_by;
use saarthi_core::quotas::quota_of_session;
use stats::stats;

/// Draws the dashboard, or the session `open` full screen; `previewed` is the conversation of
/// the session the Agents tab previews, when it is being followed (item 12).
pub fn draw(
    f: &mut Frame,
    s: &State,
    open: Option<&saarthi_core::opened::OpenedSession>,
    previewed: Option<&saarthi_core::opened::OpenedSession>,
    now_ms: i64,
) {
    let area = f.area();
    let foot = Rect { y: area.bottom().saturating_sub(1), height: 1.min(area.height), ..area };
    t::ground(f.buffer_mut(), Rect { height: 1.min(area.height), ..area }, foot);
    page(f, s, open, previewed, now_ms);
    if over(s) {
        t::veil(f.buffer_mut());
        if let Some(line) = status_line(s, now_ms) {
            f.render_widget(Paragraph::new(line).style(t::page().patch(t::strip())), foot);
        }
    }
    overlay(f, s, now_ms);
    t::hang(f.buffer_mut());
}

/// Whether something lies over the page.
fn over(s: &State) -> bool {
    match s.mode() {
        Mode::Normal => false,
        // In an open session the question is asked where one types, and its agents stand over the talk.
        Mode::Answer { .. } => s.screen.is_none(),
        Mode::Agents { .. } => false,
        _ => true,
    }
}

fn page(
    f: &mut Frame,
    s: &State,
    open: Option<&saarthi_core::opened::OpenedSession>,
    previewed: Option<&saarthi_core::opened::OpenedSession>,
    now_ms: i64,
) {
    if let (Some(sc), Some(o)) = (&s.screen, open) {
        let session = s.live.sessions.get(&sc.session);
        let waiting: Vec<_> = s.waiting().iter().filter(|p| p.session_id == sc.session).collect();
        let unfiled = s.unfiled(&sc.node, &sc.session);
        let machine = s.live.nodes.get(&sc.node).map(|n| n.name.clone()).unwrap_or_default();
        let quota = session.and_then(|sess| quota_of_session(&s.live.quotas, sess));
        let by = session.map(|x| begun_by(&x.launched_by, &agents::starter_title(s, x))).unwrap_or_default();
        let (menu, takes) = (s.menu(), s.command_takes().unwrap_or_default());
        let boxed = super::session::draw(
            f,
            f.area(),
            sc,
            &s.boxed(),
            s.mode(),
            o,
            session,
            &machine,
            &waiting,
            unfiled,
            quota.as_ref(),
            &by,
            s.is_trusted(&sc.session),
            s.prompt_way,
            (menu.as_ref(), &takes),
            now_ms,
        );
        let picks = menu.is_some();
        // Over the end of the talk, of which a line stays under the head.
        if let Some(menu) = menu {
            let (area, over) = (f.area(), boxed.y.saturating_sub(3));
            let lines = super::commands::lines(&menu, area.width as usize, area.height as usize, over as usize);
            let height = (lines.len() as u16).min(over);
            let at = Rect { y: boxed.y - height, height, ..boxed };
            f.render_widget(Clear, at);
            f.render_widget(Paragraph::new(lines).style(t::page()), at);
        }
        // What just happened stands on the keys' line for a moment, and what went well not over those of a menu.
        let bad = s.status.as_ref().is_some_and(|(_, error)| *error);
        if let Some(line) = status_line(s, now_ms).filter(|_| !picks || bad) {
            let area = f.area();
            let at = Rect { y: area.bottom().saturating_sub(1), height: 1, ..area };
            f.render_widget(Clear, at);
            f.render_widget(Paragraph::new(line).style(t::page().patch(t::strip())), at);
        }
        return;
    }
    let [top, rule, main, status, foot] = Layout::vertical([
        Constraint::Length(1),
        // A strip parts the head from the page by itself; the line of rest under it goes first.
        Constraint::Length(if t::painted() && f.area().height < 30 { 0 } else { 1 }),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    header(f, top, s, now_ms);
    if !t::painted() {
        f.render_widget(Paragraph::new("─".repeat(rule.width as usize)).style(t::rule()), rule);
    }
    match s.tab {
        Tab::Agents => agents(f, main, s, previewed, now_ms),
        Tab::History => history(f, main, s, now_ms),
        Tab::Machines => machines(f, main, s, now_ms),
        Tab::Accounts => accounts(f, main, s, now_ms),
        Tab::Stats => stats(f, main, s),
    }
    // The accounts keep their line; what just happened, or what is loading, takes the keys'
    // line for a moment instead.
    f.render_widget(Paragraph::new(accounts_line(s, now_ms, status.width as usize)), status);
    let keys = status_line(s, now_ms).unwrap_or_else(|| t::keys(&keys_of(s), foot.width as usize));
    f.render_widget(Paragraph::new(keys), foot);
}

/// The mark, the tabs and, at the right, the hub. With little room the hub goes first, then the names of the tabs
/// one is not on; that there is no link is always said.
fn header(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let width = area.width as usize;
    let tabs = |names: bool| {
        let mut spans = vec![Span::styled(format!(" {} saarthi ", t::mark_of_ours()), t::strong())];
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let on = *tab == s.tab;
            spans.push(Span::styled(if on { "  ▸" } else { "   " }, t::place()));
            spans.push(Span::styled(format!("{}", i + 1), t::dim()));
            if on || names {
                let style = if on { t::strong() } else { t::soft() };
                spans.push(Span::styled(format!(" {}", tab.label().to_lowercase()), style));
            }
        }
        spans
    };
    let hub = s.hub.trim_start_matches("http://").trim_start_matches("https://").to_string();
    let link = |hub: &str| match s.live.linked {
        true => vec![Span::styled(format!("{hub} "), t::dim())],
        false => vec![
            Span::styled(format!("{} ", t::wheel(now_ms)), t::works()),
            Span::styled(format!("reconnecting {hub} "), t::soft()),
        ],
    };
    let wide = |left: &[Span], right: &[Span]| left.iter().chain(right).map(|s| s.width()).sum::<usize>() + 2 <= width;
    let none = if s.live.linked { Vec::new() } else { link("") };
    let (left, right) = [(true, link(&hub)), (true, none.clone()), (false, none)]
        .into_iter()
        .map(|(names, right)| (tabs(names), right))
        .find(|(l, r)| wide(l, r))
        .unwrap_or_else(|| (tabs(false), Vec::new()));
    f.render_widget(Paragraph::new(t::ends(left, right, width)), area);
}

/// The wheel while the hub is asked for something, else the last outcome while it is fresh; None leaves the line to
/// the keys.
fn status_line(s: &State, now_ms: i64) -> Option<Line<'static>> {
    if s.loading() {
        let what = if s.reloading_since.is_some() {
            "reloading…"
        } else if s.stats.loading {
            "asking for the numbers…"
        } else {
            "loading sessions…"
        };
        return Some(Line::from(vec![
            Span::styled(format!(" {} ", t::wheel(now_ms)), t::bright()),
            Span::styled(what, t::soft()),
        ]));
    }
    let (text, error) = s.fresh_status(now_ms)?;
    let (sign, style) = if error { ("×", t::bad()) } else { ("✓", t::bright()) };
    Some(Line::from(vec![
        Span::styled(format!(" {sign} "), style),
        Span::styled(text.to_string(), if error { t::bad() } else { t::text() }),
    ]))
}

/// A sheet's edge, over the page that lies veiled behind it.
fn block() -> Block<'static> {
    Block::bordered().border_type(BorderType::Rounded).border_style(t::edge()).style(t::page())
}

/// Why there are none to show: the hub has none, or they could not be read.
fn no_accounts(s: &State) -> &str {
    s.no_accounts.as_deref().unwrap_or("No accounts on the hub")
}

/// The accounts' use; with little room when each window resets goes first, then the days its token has.
fn accounts_line(s: &State, now_ms: i64, width: usize) -> Line<'static> {
    if s.live.accounts.is_empty() {
        return Line::from(format!(" {}", no_accounts(s))).ink(t::dim());
    }
    let line = |resets_too: bool, days_too: bool| {
        let mut spans = vec![Span::raw(" ")];
        for (i, a) in s.live.accounts.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("   "));
            }
            spans.push(Span::styled(a.name.clone(), t::soft()));
            // Each window's use, louder as it runs out, and after ↻ how long until it resets.
            for (label, pct, resets) in
                [(" 5h ", a.five_hour_pct, a.five_hour_resets_s), (" · 7d ", a.seven_day_pct, a.seven_day_resets_s)]
            {
                if a.usage_ms == 0 {
                    break;
                }
                spans.push(Span::styled(label, t::dim()));
                let style = if pct.is_some_and(|p| p >= 90.0) { t::bad() } else { t::text() };
                spans.push(Span::styled(pct.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "–".into()), style));
                if resets_too && let Some(ms) = resets.map(|r| r * 1000 - now_ms).filter(|ms| *ms > 0) {
                    spans.push(Span::styled(format!(" ↻{}", until(ms)), t::dim()));
                }
            }
            let days = (a.expires_ms - now_ms) / 86_400_000;
            if a.expires_ms > 0 && (days_too || days < 30) {
                spans.push(Span::styled(format!(" · {days}d left"), if days < 30 { t::bad() } else { t::dim() }));
            }
        }
        Line::from(spans)
    };
    let all = [(true, true), (false, true), (false, false)].map(|(r, d)| line(r, d));
    let [.., least] = &all;
    all.iter().find(|l| l.width() <= width).unwrap_or(least).clone()
}

/// The keys that work here, the ones that matter most first.
fn keys_of(s: &State) -> Vec<(&'static str, &'static str)> {
    const TABS: (&str, &str) = ("1-5", "tabs");
    const KEYS: (&str, &str) = ("?", "keys");
    match s.mode() {
        Mode::Normal => match s.tab {
            Tab::Agents if s.preview_focus => vec![
                ("↑↓", "scroll"),
                ("←", "back"),
                ("⏎", "open"),
                ("y", "copy the reply"),
                ("V", "in $EDITOR"),
                ("Home End", "its ends"),
                KEYS,
            ],
            Tab::Agents => {
                let mut keys = vec![("⏎", "open")];
                if matches!(s.rows().get(s.row), Some(Row::Waiting(..))) {
                    keys.extend([("a", "allow, answer"), ("d", "deny")]);
                    keys.extend([("p", "prompt"), ("n", "new"), ("→", "preview"), ("f", "filter")]);
                } else {
                    keys.extend([("p", "prompt"), ("n", "new"), ("a d", "answer, deny"), ("i", "interrupt")]);
                    keys.extend([("→", "preview"), ("f", "filter"), ("P", "project"), ("x", "end"), ("t", "account")]);
                }
                keys.extend([("v", "hide the preview"), TABS, ("q", "quit"), KEYS]);
                keys
            }
            Tab::History => vec![
                ("⏎", "open"),
                ("/", "search"),
                ("R", "resume"),
                ("f", "filter"),
                ("P", "project"),
                ("space", "mark"),
                ("m", "machine"),
                ("D", "delete"),
                ("r", "reload"),
                TABS,
                ("q", "quit"),
                KEYS,
            ],
            Tab::Machines => vec![
                ("⏎", "its health"),
                ("w", "keep awake"),
                ("a", "default account"),
                ("r", "reload"),
                TABS,
                ("q", "quit"),
                KEYS,
            ],
            Tab::Accounts => {
                vec![("e", "token expiry"), ("m", "default model"), ("r", "reload"), TABS, ("q", "quit"), KEYS]
            }
            Tab::Stats => vec![("g", "group by"), ("t", "period"), ("r", "reload"), TABS, ("q", "quit"), KEYS],
        },
        Mode::Input { .. } => vec![("⏎", "send"), ("ctrl-j", "new line"), ("esc", "leave it")],
        Mode::Model { modes: Some((_, true)), .. } => vec![("y", "switch it"), ("any other", "leave it")],
        Mode::Model { modes: Some(_), .. } => vec![("↑↓", "mode, model"), ("⏎", "switch"), ("esc", "leave it")],
        Mode::Model { .. } => vec![("↑↓", "model"), ("←→", "effort"), ("⏎", "switch"), ("esc", "leave it")],
        Mode::Account { .. } => {
            vec![("↑↓", "pick"), ("⏎", "move it there, from its next request"), ("esc", "leave it")]
        }
        Mode::Trust => match s.trust.as_ref().and_then(|v| Some((v, v.folder()?))) {
            None => vec![("esc", "back")],
            Some((v, _)) if v.program.is_some() => vec![("PgUp PgDn", "scroll"), ("r", "the next"), ("esc", "back")],
            Some((_, folder)) => {
                let mut keys = vec![("⏎", "decide"), ("1 2", "choose"), ("esc", "leave it"), ("PgUp PgDn", "scroll")];
                keys.extend((!folder.programs.is_empty()).then_some(("r", "read a program")));
                keys
            }
        },
        Mode::GoOn(_) => vec![("↑↓", "pick"), ("←→", "to how much"), ("⏎", "do it"), ("esc", "leave it")],
        Mode::Tasks { session, at, .. } => {
            let runs = s.tasks(session).get(*at).is_some_and(|t| t.running());
            let mut keys = vec![("⏎", "what it wrote"), ("↑↓", "pick")];
            keys.extend(runs.then_some(("s", "stop it")));
            keys.extend([("Y", "copy its command"), ("esc", "back")]);
            keys
        }
        Mode::Agents { .. } => vec![("↑↓", "pick"), ("⏎", "its conversation"), ("esc", "back")],
        Mode::Resume { .. } => vec![("⏎", "resume"), ("←→", "account"), ("esc", "leave it")],
        Mode::ConfirmDelete { .. } => vec![("y", "delete it"), ("any other", "keep it")],
        Mode::DefaultAccount { .. } | Mode::AccountModel { .. } => {
            vec![("↑↓", "pick"), ("⏎", "set"), ("esc", "leave it")]
        }
        Mode::Project { .. } => {
            vec![("⏎", "file it"), ("↑↓", "pick"), ("type", "to find or name one"), ("esc", "leave it")]
        }
        Mode::Filter { pick: Some(_), .. } => {
            vec![("⏎", "set it"), ("↑↓", "pick"), ("type", "to narrow"), ("ctrl-l", "clear"), ("esc", "back")]
        }
        Mode::Filter { .. } => {
            vec![("⏎", "its values"), ("↑↓", "field"), ("⌫", "any"), ("c", "clear all"), ("esc", "done")]
        }
        Mode::Shell { .. } if s.shell.as_ref().is_some_and(|p| p.typing) => {
            vec![("type", "to find"), ("⏎", "keep it"), ("esc", "all lines")]
        }
        Mode::Shell { session, task, .. } => {
            let tasks = s.tasks(session);
            let mut keys = vec![("esc", "the shells"), ("↑↓", "scroll"), ("/", "find"), ("y", "copy")];
            keys.extend((tasks.len() > 1).then_some(("[ ]", "the shell before, after")));
            keys.extend([("e", "whole command"), ("Y", "copy the command"), ("V", "in $EDITOR")]);
            // The last of them stays where there is little room.
            keys.extend(tasks.iter().any(|t| t.id == *task && t.running()).then_some(("s", "stop it")));
            keys
        }
        Mode::StopShell { .. } => vec![("y", "stop it"), ("any other", "let it run")],
        Mode::ConfirmKill { .. } => vec![("y", "end it"), ("any other", "keep it")],
        Mode::Answer { .. } => vec![
            ("⏎", "next, or send"),
            ("1-9", "picks"),
            ("space", "ticks"),
            ("↑↓", "move"),
            ("type", "on the last"),
            ("esc", "later"),
        ],
        Mode::New(_) => vec![("⏎", "start"), ("tab", "next field"), ("←→", "change"), ("esc", "leave it")],
        Mode::Help { .. } => vec![("↑↓", "scroll"), ("Home End", "its ends"), ("esc", "close")],
    }
}

/// A sheet over the page: its heading, what it holds, and the keys that work in it.
fn popup(f: &mut Frame, s: &State, word: Option<usize>, title: &str, lines: Vec<Line>, width: u16, height: u16) {
    let area = f.area();
    let w = width.min(area.width.saturating_sub(4));
    let h = (height + 2).min(area.height.saturating_sub(2));
    let rect = Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 3,
        width: w,
        height: h,
    };
    sheet(f, rect, word, title, &keys_of(s));
    let inner = Rect { x: rect.x + 2, y: rect.y + 2, width: w.saturating_sub(4), height: h.saturating_sub(3) };
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// A sheet's edges, empty: the heading in the upper one, the keys in the lower.
fn sheet(f: &mut Frame, rect: Rect, word: Option<usize>, title: &str, keys: &[(&str, &str)]) {
    f.render_widget(Clear, rect);
    let w = rect.width as usize;
    let foot = t::keys(keys, w.saturating_sub(4));
    f.render_widget(block().title_bottom(foot), rect);
    let head = match word {
        Some(word) => t::heading(word, Some(title), Span::raw(""), t::soft(), t::edge(), w.saturating_sub(3)),
        None => Line::from(vec![Span::styled("── ", t::edge()), Span::styled(format!("{title} "), t::strong())]),
    };
    f.render_widget(
        Paragraph::new(head),
        Rect { x: rect.x + 1, height: 1, width: rect.width.saturating_sub(2), ..rect },
    );
}
