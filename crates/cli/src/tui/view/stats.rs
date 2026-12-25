//! The Stats tab.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use saarthi_core::format::{amount, span};

use super::ACCENT;
use crate::tui::state::State;

/// Usage and time by project, account, model, machine, directory or launcher (ADR-0088): a
/// table of the groups, and under it the one under the cursor in full.
pub(super) fn stats(f: &mut Frame, area: Rect, s: &State) {
    let st = &s.stats;
    let (by, (range, _)) = (crate::tui::state::STATS_BY[st.by], crate::tui::state::STATS_RANGE[st.range]);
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
