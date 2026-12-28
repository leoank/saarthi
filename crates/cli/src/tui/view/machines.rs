//! The Machines and Accounts tabs.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use saarthi_core::NodeInfo;
use saarthi_core::format::{ago, short_path, until};
use saarthi_core::quotas::{QuotaInfo, QuotaPeriod, QuotaState, quota_numbers, quota_state, quota_who};
use saarthi_core::sharing::account_sharing;
use std::collections::HashMap;
use unicode_width::UnicodeWidthStr;

use crate::tui::state::State;
use crate::tui::theme::{self as t, Ink};

/// The machines the hub knows, with what the hub says of each now; their health and
/// keep-awake are still to come.
pub(super) fn machines(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let nodes = s.sorted_nodes();
    let up = nodes.iter().filter(|n| n.connected).count();
    let note = Span::styled(format!("{up} of {} up ", nodes.len()), t::soft());
    let width = area.width as usize;
    let head = t::heading(t::MACHINES, None, note, t::soft(), t::rule(), width);
    f.render_widget(Paragraph::new(head), Rect { height: 1, ..area });
    let area = Rect { y: area.y + 2, height: area.height.saturating_sub(2), ..area };
    let mut lines = Vec::new();
    let row = s.machine_row.min(nodes.len().saturating_sub(1));
    for (i, n) in nodes.iter().enumerate() {
        lines.extend(machine_card(s, n, now_ms).into_iter().map(|l| t::pick(i == row, l, width)));
        if i == row {
            lines.push(Line::from(""));
            lines.extend(health_lines(s, &n.id, now_ms));
        }
        lines.push(Line::from(""));
    }
    if s.live.nodes.is_empty() {
        lines.push(Line::from("   No machine has linked to the hub yet.").ink(t::dim()));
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
        return vec![Line::from("     ⏎ its health").ink(t::dim())];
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
            Span::styled(format!("     {name:<8} "), t::dim()),
            Span::styled(value, if percent && last >= 90.0 { t::bad() } else { t::text() }),
            Span::styled(format!("  {spark}"), t::works()),
        ]));
    }
    let on = latest.get("node.keep_awake_enabled") == Some(&1.0);
    let holding = latest.get("node.keep_awake") == Some(&1.0);
    out.push(Line::from(vec![
        Span::styled("     keep awake ", t::dim()),
        Span::styled(
            match (on, holding) {
                (true, true) => "on, holding it awake",
                (true, false) => "on, nothing working",
                _ => "off",
            },
            if on { t::works() } else { t::text() },
        ),
    ]));
    if let Some(at) = points.last().map(|p| p.time_ms) {
        out.push(Line::from(format!("     reported {} · the last hour", ago(at, now_ms))).ink(t::dim()));
    }
    out
}

fn machine_card(s: &State, n: &NodeInfo, now_ms: i64) -> Vec<Line<'static>> {
    // Off is a hollow ring, its name dimmed with it.
    let (dot, name) = match n.connected {
        true => (Span::styled(" ● ", t::bright()), t::strong()),
        false => (Span::styled(" ○ ", t::dim()), t::dim()),
    };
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
        Span::styled(n.name.clone(), name),
        Span::styled(format!("  {}", t::strokes(&n.name)), t::soft()),
        Span::styled(format!("   {}", facts.join(" · ")), t::soft()),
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
        lines.push(Line::from(format!("   {}", more.join(" · "))).ink(t::dim()));
    }
    if !n.spawn_roots.is_empty() {
        let roots: Vec<String> = n.spawn_roots.iter().map(|r| short_path(r)).collect();
        lines.push(Line::from(format!("   starts sessions under {}", roots.join(", "))).ink(t::dim()));
    }
    lines
}

/// The quotas on an account, by what they run over, the nearest to its end first. Each bar is full when its quota is.
fn quotas<'a>(all: impl Iterator<Item = &'a QuotaInfo>, now_ms: i64) -> Vec<Line<'static>> {
    let mut all: Vec<_> = all.collect();
    all.sort_by(|a, b| a.period.cmp(&b.period).then((b.used / b.most).total_cmp(&(a.used / a.most))));
    let wide = all.iter().map(|q| quota_who(q).width()).max().unwrap_or(0).min(24);
    let mut out = Vec::new();
    let mut of = None;
    for q in all {
        if of.replace(q.period) != Some(q.period) {
            let over = match q.period {
                QuotaPeriod::FiveHours => "5 hours",
                QuotaPeriod::SevenDays => "7 days",
                QuotaPeriod::Day => "tokens today",
                QuotaPeriod::Week => "tokens this week",
                QuotaPeriod::Month => "tokens this month",
            };
            out.push(Line::from(""));
            out.push(Line::from(format!("  quotas, {over}")).ink(t::dim()));
        }
        let (word, ink) = match quota_state(q) {
            QuotaState::Spent => ("× used up, refuses", t::bad()),
            QuotaState::SpentWarns => ("used up, only warns", t::asks()),
            QuotaState::Nearly => ("nearly used up", t::asks()),
            QuotaState::Quiet if q.only_warns => ("only warns", t::dim()),
            QuotaState::Quiet => ("", t::works()),
        };
        let full = ((q.used / q.most).min(1.0) * 24.0).round() as usize;
        let bar = if quota_state(q) == QuotaState::Quiet { t::works() } else { ink };
        let (who, says) = (quota_who(q), quota_numbers(q));
        let who = t::cut(&who, wide);
        let mut l = vec![
            Span::styled(format!("  {who}{}  ", " ".repeat(wide.saturating_sub(who.width()))), t::text()),
            Span::styled("━".repeat(full), bar),
            Span::styled("─".repeat(24 - full), t::rule()),
            Span::styled(format!("  {says:<24}"), t::soft()),
            Span::styled(format!(" {word:<20}"), ink),
        ];
        if let Some(ms) = Some(q.until_ms - now_ms).filter(|ms| *ms > 0) {
            l.push(Span::styled(format!("anew in {}", until(ms)), t::dim()));
        }
        out.push(Line::from(l));
    }
    out
}

/// Whose an account is and with whom it is shared, after its name.
fn both(whose: &str, with: &str) -> String {
    match (whose.is_empty(), with.is_empty()) {
        (true, true) => String::new(),
        (true, false) => format!("  {with}"),
        (false, true) => format!("  {whose}"),
        (false, false) => format!("  {whose}, {with}"),
    }
}

/// The Claude accounts with their usage, expiry and default model; `e` and `m` change them.
pub(super) fn accounts(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
    let width = area.width as usize;
    let note = Span::styled(format!("{} ", s.live.accounts.len()), t::soft());
    let head = t::heading(t::ACCOUNTS, None, note, t::soft(), t::rule(), width);
    let mut lines = vec![head, Line::from("")];
    if s.live.accounts.is_empty() {
        lines.push(Line::from(format!("   {}.", super::no_accounts(s))).ink(t::dim()));
    }
    let row = s.account_row.min(s.live.accounts.len().saturating_sub(1));
    for (i, a) in s.live.accounts.iter().enumerate() {
        let shared = account_sharing(a, &s.live.accounts, &s.live.quotas, &s.live.weeks);
        let days = (a.expires_ms - now_ms) / 86_400_000;
        let left = match a.expires_ms {
            0 => format!("   a key at {}", a.provider),
            _ => format!("   token expires in {days} d{}", if a.expiry_set { "" } else { " (estimated)" }),
        };
        let mut head = vec![
            Span::styled(format!(" {}", a.name), t::strong()),
            Span::styled(both(&shared.whose, &shared.with), t::soft()),
            Span::styled(left, if a.expires_ms > 0 && days < 30 { t::bad() } else { t::dim() }),
        ];
        if !a.default_model.is_empty() {
            head.push(Span::styled(format!(" · default model {}", a.default_model), t::dim()));
        }
        lines.push(t::pick(i == row, Line::from(head), width));
        if a.usage_ms > 0 {
            for (label, pct, resets) in
                [("5 hours", a.five_hour_pct, a.five_hour_resets_s), ("7 days ", a.seven_day_pct, a.seven_day_resets_s)]
            {
                let mut l = vec![Span::styled(format!("  {label}  "), t::soft())];
                match pct {
                    Some(p) => {
                        l.extend(t::bar(p, 24));
                        l.push(Span::styled(format!(" {p:>3.0}%"), if p >= 90.0 { t::bad() } else { t::strong() }));
                    }
                    None => l.push(Span::styled("–", t::dim())),
                }
                if let Some(ms) = resets.map(|r| r * 1000 - now_ms).filter(|ms| *ms > 0) {
                    l.push(Span::styled(format!("   anew in {}", until(ms)), t::dim()));
                }
                lines.push(Line::from(l));
            }
        }
        if let Some(part) = &shared.part {
            // One's own part, full at one's limit; what others have is a line under it.
            let mut l = vec![Span::styled("  yours    ", t::soft())];
            let full = (part.full * 24.0).round() as usize;
            let ink = match part.state {
                QuotaState::Quiet => t::works(),
                QuotaState::Nearly | QuotaState::SpentWarns => t::asks(),
                QuotaState::Spent => t::bad(),
            };
            l.push(Span::styled("━".repeat(full), ink));
            l.push(Span::styled("─".repeat(24 - full), t::rule()));
            l.push(Span::styled(format!("  {}", part.numbers), t::text()));
            if let Some(ms) = Some(part.quota.until_ms - now_ms).filter(|ms| *ms > 0) {
                l.push(Span::styled(format!("   anew in {}", until(ms)), t::dim()));
            }
            lines.push(Line::from(l));
        }
        if !shared.rest.is_empty() {
            lines.push(Line::from(format!("  {}", shared.rest)).ink(t::soft()));
        }
        let seen = match a.usage_ms {
            0 => "  no usage seen yet".into(),
            ms => format!("  usage as of {}", ago(ms, now_ms)),
        };
        lines.push(Line::from(seen).ink(t::dim()));
        lines.extend(shared.people.iter().map(|p| Line::from(format!("  {p}")).ink(t::soft())));
        // Those that the lines over it have already are not told twice.
        let told = |q: &&QuotaInfo| {
            q.account == a.name
                && shared.part.as_ref().is_none_or(|p| p.quota.id != q.id)
                && !(a.shared_with.contains(&q.person))
        };
        lines.extend(quotas(s.live.quotas.iter().filter(told), now_ms));
        lines.push(Line::from(""));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}
