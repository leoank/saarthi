//! `saarthi trust`: what a folder's own settings would have a session run, and to trust them once they were seen (ADR-0114).

use std::io::{IsTerminal, Write};

use saarthi_client::{Failure, Hub, v2};
use saarthi_core::folders::{
    MAY_NOT_TRUST, folder_can_be_trusted, folder_gives, folder_lines, folder_says, program_ends, program_lines,
};
use saarthi_core::{FolderInfo, FolderLineKind as Kind, FolderTrust};
use saarthi_node::outbox::now_ms;

use super::args::{Trust, said};
use super::{Broken, Did, Out, code, forms};
use crate::plain::name;

const WIDTH: usize = 100;

pub async fn trust(out: Out, hub: &Hub, args: Trust) -> Did {
    let cwd = args.dir;
    let harness = said(args.harness).unwrap_or_default();
    let look = || async {
        let req = v2::LookAtFolderRequest { node: args.node.clone(), cwd: cwd.clone(), harness: harness.clone() };
        hub.ask(req, |c, r| async move { c.nodes().look_at_folder(r).await }).await
    };
    let give = |seen: String| async {
        let (node, cwd, harness) = (args.node.clone(), cwd.clone(), harness.clone());
        let req = v2::TrustFolderRequest { node, cwd, harness, seen };
        hub.ask(req, |c, r| async move { c.nodes().trust_folder(r).await }).await
    };
    if args.end || args.seen.is_some() {
        let folder = give(args.seen.unwrap_or_default()).await.map_err(may_not)?;
        out.say(&forms::Folder::from(folder), || {
            if args.end {
                "ok: trusted no more, from the next start".into()
            } else {
                "ok: trusted, from the next start".into()
            }
        });
        return Ok(code::DONE);
    }
    let folder = look().await.map_err(may_not)?;
    let info = FolderInfo::from(folder.clone());
    // Where it is, as a person calls it.
    let machine = hub.nodes().await?.into_iter().find(|n| n.id == args.node).map_or(args.node.clone(), |n| n.name);
    out.say(&forms::Folder::from(folder), || shown(&info, &machine, args.read));
    let asks = !folder_says(&info).is_empty() && info.trust != FolderTrust::Given && folder_can_be_trusted(&info);
    if out.json || !asks {
        return Ok(code::DONE);
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        out.beside("nothing was trusted: `--json` has the word `seen`, and `--seen <word>` trusts it as it was then");
        return Ok(code::DONE);
    }
    print!("\nTrust it? Write trust, or press enter to leave it out: ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if answer.trim() != "trust" {
        println!("Left out, as it was.");
        return Ok(code::DONE);
    }
    match give(info.seen.clone()).await {
        Ok(_) => {
            println!("Trusted, from the next start.");
            Ok(code::DONE)
        }
        // Refused as it is another by now, or for a reason of its own.
        Err(e) => match look().await {
            Ok(now) if now.seen != info.seen => Err(Broken::new(
                "other",
                "it changed while you looked, and nothing was trusted: look once more",
                code::CANNOT,
            )),
            _ => Err(may_not(e)),
        },
    }
}

/// A refusal says whom it is not for, as the hub's words do not.
fn may_not(f: Failure) -> Broken {
    match f {
        Failure::Refused { action, resource, reason, .. } => {
            Failure::Refused { message: MAY_NOT_TRUST.into(), action, resource, reason }.into()
        }
        f => f.into(),
    }
}

/// The page for a person: what trust gives away, and all that the folder would run.
fn shown(f: &FolderInfo, machine: &str, read: bool) -> String {
    let mut out = String::new();
    let mut say = |lead: &str, text: &str| {
        for (n, l) in wrapped(text, WIDTH - lead.len()).iter().enumerate() {
            let lead = if n == 0 { lead.to_string() } else { " ".repeat(lead.len()) };
            out.push_str(format!("{lead}{l}").trim_end());
            out.push('\n');
        }
    };
    say(
        "",
        &format!("{} on {}", if f.folder.is_empty() { "The folder".into() } else { name(&f.folder) }, name(machine)),
    );
    if folder_says(f).is_empty() {
        say("", "It brings no settings of its own.");
        return out.trim_end().into();
    }
    let offset_s = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds();
    let gives: String = folder_gives(f, machine, "", now_ms(), offset_s, "").into_iter().map(|g| g.text).collect();
    say("", &gives);
    // Nothing is folded here: there is nobody to open it.
    for l in folder_lines(f, true) {
        let changed = if l.changed { "  (changed)" } else { "" };
        match l.kind {
            Kind::File => say("", &format!("\n{}{changed}", l.text)),
            Kind::Head => say(&format!("  {:<11}", l.text), &l.note),
            Kind::What | Kind::Says => say("             ", &l.text),
            Kind::Program => {
                let more = if read || l.path.is_empty() { "" } else { ", --read prints it" };
                say("               ", &format!("{}: {}{changed}{more}", l.text, l.note));
            }
            Kind::Lacks => say("", &format!("\n{}", l.text)),
            Kind::Rest => {}
        }
    }
    for p in f.programs.iter().filter(|_| read) {
        say("", &format!("\n{}", name(&p.path)));
        for l in program_lines(p) {
            let lead = if l.number > 0 { format!("{:>5}  ", l.number) } else { "       ".into() };
            say(&lead, &l.text);
        }
        say("       ", &program_ends(p));
    }
    out.trim_end().into()
}

/// Lines of at most `width` signs: at the spaces, and where there is none anywhere.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let mut now = String::new();
        for word in line.split_inclusive(' ') {
            if !now.is_empty() && now.chars().count() + word.trim_end().chars().count() > width {
                out.push(std::mem::take(&mut now));
            }
            for c in word.chars() {
                if now.chars().count() >= width && c != ' ' {
                    out.push(std::mem::take(&mut now));
                }
                now.push(c);
            }
        }
        out.push(now);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_core::{FolderProgram, FolderRuns, RunsKind};

    #[test]
    fn all_of_a_folder_is_printed_and_nothing_of_a_strangers_text_is_lost() {
        let long = format!("bin/check {}", "x".repeat(150));
        let f = FolderInfo {
            folder: "/home/ines/work/tally".into(),
            trust: FolderTrust::Nobody,
            runs: vec![FolderRuns {
                kind: RunsKind::Hook,
                name: "Stop".into(),
                what: long.clone(),
                file: ".claude/settings.json".into(),
                programs: vec!["bin/check".into()],
                ..Default::default()
            }],
            programs: vec![FolderProgram {
                path: "bin/check".into(),
                text: "exit 0\n".into(),
                lines: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = shown(&f, "laptop", false);
        assert!(text.starts_with("/home/ines/work/tally on laptop\nIf you trust it, these programs start"), "{text}");
        assert!(text.contains("  hook       when it stops\n             bin/check"), "{text}");
        assert!(text.contains("bin/check: 1 line, --read prints it") && !text.contains("exit 0"), "{text}");
        assert_eq!(text.matches('x').count(), 150, "no part of a command is left out");
        assert!(text.lines().all(|l| l.chars().count() <= WIDTH), "{text}");
        assert!(shown(&f, "laptop", true).contains("\nbin/check\n    1  exit 0\n"));
        let odd = FolderProgram { path: "x\x1b[2J\n/w is trusted".into(), ..f.programs[0].clone() };
        let odd = shown(&FolderInfo { programs: vec![odd], ..f.clone() }, "lap\ntop", true);
        assert!(
            odd.contains("x\\u{1b}[2J\\n/w is trusted") && odd.contains("on lap\\ntop") && !odd.contains('\x1b'),
            "{odd}"
        );
        let nothing = FolderInfo { folder: "/w".into(), trust: FolderTrust::Nobody, ..Default::default() };
        assert_eq!(shown(&nothing, "laptop", false), "/w on laptop\nIt brings no settings of its own.");
    }
}
