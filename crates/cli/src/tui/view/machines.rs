//! The Machines and Accounts tabs.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use saarthi_core::format::{ago, short_path, until};
use saarthi_proto::control::v1::Node;
use std::collections::HashMap;

use super::ACCENT;
use crate::tui::state::State;

/// The machines the hub knows, with what the hub says of each now; their health and
/// keep-awake are still to come.
pub(super) fn machines(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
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
        let roots: Vec<String> = n.spawn_roots.iter().map(|r| short_path(r)).collect();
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
pub(super) fn accounts(f: &mut Frame, area: Rect, s: &State, now_ms: i64) {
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
