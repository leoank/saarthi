//! What the hub answers, as lines for a person.

use anyhow::{Result, bail};
use saarthi_core::format::{amount, date, span};
use saarthi_proto::control::v1::*;

/// `work  expires 2027-11-11 (set)  model opus  5h 4%  7d 36%  (2 min ago)`
pub(super) fn account_line(t: &ClaudeToken, now_ms: i64) -> String {
    let set = if t.expiry_set { " (set)" } else { "" };
    let mut line = format!("{}  expires {}{set}", t.name, date(t.expires_ms));
    if !t.default_model.is_empty() {
        line += &format!("  model {}", t.default_model);
    }
    if t.usage_ms > 0 {
        let pct = |p: Option<f64>| p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "-".into());
        let age = (now_ms - t.usage_ms).max(0) / 60_000;
        line += &format!("  5h {}  7d {}  ({age} min ago)", pct(t.five_hour_pct), pct(t.seven_day_pct));
    }
    line
}

pub(super) fn report(r: CommandResponse) -> Result<()> {
    if !r.ok {
        bail!("the node refused: {}", r.error);
    }
    if r.note.is_empty() {
        println!("ok");
    } else {
        println!("ok: {}", r.note);
    }
    Ok(())
}

/// The policies in force: the bootstrap set's source, then each stored one.
pub(super) fn print_policies(r: &ListPoliciesResponse, full: bool) {
    println!("bootstrap  {}", r.bootstrap_source);
    if full {
        println!("{}", r.bootstrap.trim_end());
    }
    for p in &r.stored {
        println!("{}  set {} by {}", p.id, date(p.updated_ms), p.updated_by);
        if full {
            println!("{}", p.text.trim_end());
        }
    }
}

/// One refusal: when (UTC), who, what on what, and why unless it is the usual.
pub(super) fn refusal_line(f: &Refusal) -> String {
    let when = jiff::Timestamp::from_millisecond(f.time_ms)
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| f.time_ms.to_string());
    let why = if f.reason == "refused by the policies" { String::new() } else { format!("  ({})", f.reason) };
    format!("{when}  {}  {} on {}{why}", f.principal, f.action, f.resource)
}

/// A label rule on one line: its id, directory and labels.
pub(super) fn rule_line(r: &LabelRule) -> String {
    let labels: std::collections::BTreeMap<_, _> = r.labels.iter().collect();
    let labels: Vec<String> = labels.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{}  {}  {}", r.id, r.cwd_prefix, labels.join(" "))
}

/// Each share of a split by output, the largest first: `mrclmb 80% · bodygram 20%`.
pub fn shares(splits: &[StatsSplit], total_output: u64) -> String {
    splits
        .iter()
        .take(3)
        .map(|s| {
            let out = s.tokens.as_ref().map(|t| t.output).unwrap_or(0);
            let pct = (out * 100).checked_div(total_output).unwrap_or(0);
            format!("{} {pct}%", if s.key.is_empty() { "?" } else { s.key.trim_start_matches("claude-") })
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The statistics as a table, a group a line and the total under them.
pub fn stats_table(r: &StatsResponse, since: &str) -> String {
    let mut out = format!("by {}, since {since}\n", r.group_by);
    let head = format!(
        "{:<28} {:>5} {:>6} {:>9} {:>10} {:>7} {:>7} {:>7}  {}\n",
        "", "sess", "turns", "active", "turn p50/90", "output", "in", "cached", "accounts · models"
    );
    out.push_str(&head);
    let line = |g: &StatsGroup, name: &str| {
        let t = g.tokens.unwrap_or_default();
        let mut name = name.to_string();
        if name.chars().count() > 28 {
            name =
                format!("…{}", name.chars().rev().take(27).collect::<Vec<_>>().into_iter().rev().collect::<String>());
        }
        format!(
            "{:<28} {:>5} {:>6} {:>9} {:>10} {:>7} {:>7} {:>7}  {} · {}\n",
            name,
            g.sessions,
            g.turns,
            span(g.active_ms),
            format!("{}/{}", span(g.turn_ms_p50), span(g.turn_ms_p90)),
            amount(t.output),
            amount(t.input + t.cache_write),
            amount(t.cache_read),
            shares(&g.by_account, t.output),
            shares(&g.by_model, t.output),
        )
    };
    for g in &r.groups {
        out.push_str(&line(g, if g.key.is_empty() { "(none)" } else { &g.key }));
    }
    if let Some(t) = &r.total {
        out.push_str(&line(t, "total"));
    }
    out
}

/// A launch profile by its name, with what its sandbox has of the network when that is not all of it.
pub fn profile_word(p: &saarthi_proto::event::v1::LaunchProfile) -> String {
    let has = match p.network.as_str() {
        "none" => "no network",
        "allowlist" if p.audit => return format!("{} (a list of hosts, not held to it yet)", p.name),
        "allowlist" => "a list of hosts",
        _ => return p.name.clone(),
    };
    let nix = if p.nix { ", but what the Nix daemon fetches" } else { "" };
    format!("{} ({has}{nix})", p.name)
}
