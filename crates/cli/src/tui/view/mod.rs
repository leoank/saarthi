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

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use super::state::{Mode, State, Tab};
use agents::agents;
use history::history;
use machines::{accounts, machines};
use overlay::overlay;
use stats::stats;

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

/// A drawn line's text, without its styles.
pub fn line_text(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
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
