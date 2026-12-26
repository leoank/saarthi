//! `saarthi why`: what a sandboxed session on this machine reached, and by which entry of its profile's list, or why not. Read
//! from what the node writes down, so the hub need not be there.

use std::path::Path;

use anyhow::{Result, bail};
use saarthi_node::egress::{self, Line, Told, What};

/// The session whose id begins with `session`, or the last one.
pub fn print(state: &Path, session: &str) -> Result<()> {
    let files = egress::all(&egress::dir(state));
    let all: Vec<Told> = files.iter().filter_map(|f| serde_json::from_slice(&std::fs::read(f).ok()?).ok()).collect();
    let mut found = all.iter().filter(|t| t.session.starts_with(session));
    let Some(told) = found.next() else {
        let of = if session.is_empty() { String::new() } else { format!(" beginning with {session}") };
        bail!(
            "no session{of} is written down in {}: those are that ran here in a sandbox with network = \"allowlist\"",
            egress::dir(state).display()
        );
    };
    print!("{}", text(told));
    let more = found.filter(|t| t.session != told.session).count();
    if more > 0 {
        println!("\n{more} more: saarthi why <session>");
    }
    Ok(())
}

fn text(t: &Told) -> String {
    let audit = if t.audit { "  audit: nothing is refused yet" } else { "" };
    let mut out = format!("{}  {}  {}{audit}\n", t.session, t.profile, t.cwd);
    let mut lines: Vec<&Line> = t.lines.iter().collect();
    // What a person looks for first.
    lines.sort_by_key(|l| (l.what == What::Allowed, std::cmp::Reverse(l.times)));
    let wide = lines.iter().map(|l| l.to.len()).max().unwrap_or(0).min(50);
    for l in lines {
        let what = match l.what {
            What::Allowed => "allowed",
            What::Refused => "refused",
            What::Would => "would refuse",
            What::Failed => "failed",
        };
        let by = if l.what == What::Allowed { "by " } else { "" };
        out += &format!("{what:12}  {:wide$}  {:>4}x  {by}{}\n", l.to, l.times, l.why);
    }
    if t.more > 0 {
        out += &format!("and {} connections to other hosts\n", t.more);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_was_refused_first_and_by_what_the_rest_went() {
        let line = |to: &str, what, why: &str, times| Line {
            to: to.into(),
            what,
            why: why.into(),
            times,
            first_ms: 0,
            last_ms: 0,
        };
        let t = Told {
            session: "s_1".into(),
            profile: "box".into(),
            cwd: "/w".into(),
            audit: false,
            lines: vec![
                line("github.com:443", What::Allowed, "github: github.com:443", 12),
                line("evil.example:443", What::Refused, "it is not on this profile's list", 3),
            ],
            more: 2,
        };
        let is = "s_1  box  /w\n\
                  refused       evil.example:443     3x  it is not on this profile's list\n\
                  allowed       github.com:443      12x  by github: github.com:443\n\
                  and 2 connections to other hosts\n";
        assert_eq!(text(&t), is);
    }
}
