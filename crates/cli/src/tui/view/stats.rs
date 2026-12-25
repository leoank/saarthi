//! The Stats tab.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use saarthi_core::format::{amount, span};

use crate::tui::state::State;
use crate::tui::theme::{self as t, Ink};

/// Usage and time by project, account, model, machine, directory or launcher (ADR-0088): a
/// table of the groups, and under it the one under the cursor in full.
pub(super) fn stats(f: &mut Frame, area: Rect, s: &State) {
    let st = &s.stats;
    let (by, (range, _)) = (crate::tui::state::STATS_BY[st.by], crate::tui::state::STATS_RANGE[st.range]);
    let width = area.width as usize;
    let note = Span::styled(if st.loading { "loading… " } else { "" }, t::soft());
    let title = format!("by {}, the last {range}", by.trim_start_matches("label:"));
    let mut lines = vec![t::heading(t::USAGE, Some(&title), note, t::soft(), t::rule(), width), Line::from("")];
    if let Some(e) = &st.error {
        lines.push(Line::from(format!("   {e}")).ink(t::bad()));
    }
    let Some(d) = &st.data else {
        f.render_widget(Paragraph::new(lines), area);
        return;
    };
    let row = st.row.min(d.groups.len().saturating_sub(1));
    // Each group's part of the output as a bar, where the window has the room for it.
    let bars = (width.saturating_sub(84)).min(40);
    let line = |g: &saarthi_core::StatsGroupInfo, name: &str| {
        let mut name = name.to_string();
        if name.chars().count() > 26 {
            name =
                format!("…{}", name.chars().rev().take(25).collect::<Vec<_>>().into_iter().rev().collect::<String>());
        }
        let rest = format!(
            " {:>5} {:>6} {:>9} {:>11} {:>7} {:>7}",
            g.sessions,
            g.turns,
            span(g.active_ms),
            format!("{}/{}", span(g.turn_ms_p50), span(g.turn_ms_p90)),
            amount(g.output),
            amount(g.input + g.cache_write),
        );
        (format!(" {name:<26}"), rest)
    };
    lines.push(
        Line::from(format!(
            "  {:<26} {:>5} {:>6} {:>9} {:>11} {:>7} {:>7}",
            "", "sess", "turns", "active", "turn p50/90", "output", "in"
        ))
        .ink(t::dim()),
    );
    let most = d.groups.iter().map(|g| g.output).max().unwrap_or(0).max(1);
    for (i, g) in d.groups.iter().enumerate() {
        let (name, rest) = line(g, if g.key.is_empty() { "(none)" } else { g.key.as_str() });
        let mut spans = vec![Span::styled(name, t::strong()), Span::styled(rest, t::text())];
        if bars >= 10 {
            let full = ((g.output * bars as u64).div_ceil(most)) as usize;
            spans.push(Span::styled(format!("   {}", "━".repeat(full)), t::works()));
        }
        lines.push(t::pick(i == row, Line::from(spans), width));
    }
    if d.groups.is_empty() {
        lines.push(Line::from("   Nothing used in this period.").ink(t::dim()));
    }
    let (name, rest) = line(&d.total, "total");
    lines.push(Line::from(format!(" {name}{rest}")).ink(t::soft()));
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
        let name = if g.key.is_empty() { "(none)" } else { g.key.as_str() };
        lines.push(Line::from(vec![
            Span::styled("── ", t::rule()),
            Span::styled(format!("{name} "), t::strong()),
            Span::styled("─".repeat(width.saturating_sub(name.chars().count() + 4)), t::rule()),
        ]));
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
            lines.extend(crate::tui::session::wrap(
                &[(format!("   {label:<10}  "), t::dim()), (text, t::text())],
                width,
                15,
            ));
        }
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}
