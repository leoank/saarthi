//! What a folder would have a session run by its own settings, and whether that is trusted (ADR-0114), as every client shows it
//! before somebody trusts it: all of it, and nothing in it that does not show.

use saarthi_client::{facts, v2};

use crate::asked::{AskedKind, AskedLine, shown_name, visible};
use crate::lists::{day_label, launcher_label};

/// Who trusted a folder that was trusted in Claude Code itself.
const CLAUDE_CODE: &str = "claude-code";

/// That a session goes without its folder's settings, as nobody trusted them.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Unfollowed {
    /// What there is to trust: a repository's root, or the directory itself.
    pub folder: String,
    /// It was trusted, and something that it would run says something else by now.
    pub changed: bool,
    /// `2 hooks`, `1 server`, `CLAUDE.local.md`.
    pub lacks: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum FolderTrust {
    /// There is nothing to trust.
    #[default]
    Nothing,
    Nobody,
    Changed,
    Given,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum RunsKind {
    /// It runs nothing by itself.
    #[default]
    Setting,
    Hook,
    Server,
    Helper,
    Variables,
    Rules,
    Plugin,
    /// A file that may run something: nobody knows what it does, so it is there to be read.
    File,
}

/// One thing that a folder has a session run, or go by.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FolderRuns {
    pub kind: RunsKind,
    pub name: String,
    pub what: String,
    /// The file that says so. The node knows of each only whether it is as it was, so what is new is a file and none of its lines.
    pub file: String,
    pub new: bool,
    /// The programs of the folder's own that it names, by [`FolderProgram::path`].
    pub programs: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum Unread {
    #[default]
    No,
    /// There is more of it than its text.
    Cut,
    Binary,
    /// A link to somewhere outside of the folder.
    LeadsOut,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FolderProgram {
    pub path: String,
    /// A stranger's, as it is: [`program_lines`] has it as it may be shown.
    pub text: String,
    pub lines: u32,
    pub bytes: u64,
    pub unread: Unread,
    pub changed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FolderInfo {
    pub folder: String,
    pub trust: FolderTrust,
    pub by: String,
    pub at_ms: i64,
    pub runs: Vec<FolderRuns>,
    /// What a session does not have beside those.
    pub lacks: Vec<String>,
    /// What whoever trusts it says that they saw.
    pub seen: String,
    pub programs: Vec<FolderProgram>,
}

/// What came of trusting a folder.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Trusted {
    pub folder: FolderInfo,
    /// It was another by then than what was shown, so nothing was trusted: `folder` is how it is now.
    pub moved: bool,
}

impl From<facts::Unfollowed> for Unfollowed {
    fn from(u: facts::Unfollowed) -> Self {
        Self { folder: u.folder, changed: u.changed, lacks: u.lacks }
    }
}

impl From<v2::Folder> for FolderInfo {
    fn from(f: v2::Folder) -> Self {
        let trust = match f.trust() {
            v2::FolderTrust::Unspecified => FolderTrust::Nothing,
            v2::FolderTrust::None => FolderTrust::Nobody,
            v2::FolderTrust::Changed => FolderTrust::Changed,
            v2::FolderTrust::Given => FolderTrust::Given,
        };
        let kind = |r: &v2::Runs| match r.kind() {
            v2::RunsKind::Unspecified => RunsKind::Setting,
            v2::RunsKind::Hook => RunsKind::Hook,
            v2::RunsKind::Server => RunsKind::Server,
            v2::RunsKind::Helper => RunsKind::Helper,
            v2::RunsKind::Variables => RunsKind::Variables,
            v2::RunsKind::Rules => RunsKind::Rules,
            v2::RunsKind::Plugin => RunsKind::Plugin,
            v2::RunsKind::File => RunsKind::File,
        };
        let runs = |r: v2::Runs| FolderRuns {
            kind: kind(&r),
            name: r.name,
            what: r.what,
            file: r.file,
            new: r.new,
            programs: r.programs,
        };
        let program = |p: v2::Program| FolderProgram {
            unread: match p.unread() {
                v2::Unread::Unspecified => Unread::No,
                v2::Unread::Cut => Unread::Cut,
                v2::Unread::Binary => Unread::Binary,
                v2::Unread::LeadsOut => Unread::LeadsOut,
            },
            path: p.path,
            text: p.text,
            lines: p.lines,
            bytes: p.bytes,
            changed: p.changed,
        };
        Self {
            trust,
            folder: f.folder,
            by: f.by,
            at_ms: f.at_ms,
            runs: f.runs.into_iter().map(runs).collect(),
            lacks: f.lacks,
            seen: f.seen,
            programs: f.programs.into_iter().map(program).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FolderLineKind {
    /// The file that what follows stands in.
    File,
    /// What it is, and in `note` of what or when: once over all that it is said of.
    Head,
    /// All of a command, an address, or a list of names.
    What,
    /// What is to be known of the one over it.
    Says,
    /// A program that can be read, by its `text`; what there is of it in `note`.
    Program,
    /// So many as they were trusted are not shown.
    Rest,
    /// Last, what a session lacks beside all that.
    Lacks,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FolderLine {
    pub kind: FolderLineKind,
    pub text: String,
    pub note: String,
    pub changed: bool,
    /// Of a program that can be read: which.
    pub path: String,
}

/// Words, and whether they are said louder than those around them.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Loud {
    pub text: String,
    pub strong: bool,
}

/// A folder by its last part, as it is spoken of.
#[uniffi::export]
pub fn folder_word(folder: &str) -> String {
    let name = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    shown_name(if name.is_empty() { folder } else { name })
}

/// The line of a session that goes without its folder's settings.
#[uniffi::export]
pub fn unfollowed_says(u: &Unfollowed) -> String {
    let name = folder_word(&u.folder);
    match u.changed {
        true => format!("{name}'s settings changed: left out"),
        false => format!("{name}'s own settings are left out"),
    }
}

/// The line under the folder of a session that is to be started; empty where the folder brings nothing.
#[uniffi::export]
pub fn folder_says(f: &FolderInfo) -> String {
    match f.trust {
        _ if f.runs.is_empty() && f.lacks.is_empty() => "",
        FolderTrust::Nothing => "",
        FolderTrust::Nobody => "its own settings are left out",
        FolderTrust::Changed => "its settings changed: left out",
        FolderTrust::Given => "with its own settings, trusted",
    }
    .into()
}

/// What trust gives away, or gave. `machine` is where; `sandbox` the profile of the session it was opened from when that is one;
/// the person is `offset_s` east of UTC, and `you` is this client as a launcher.
#[uniffi::export]
pub fn folder_gives(f: &FolderInfo, machine: &str, sandbox: &str, now_ms: i64, offset_s: i32, you: &str) -> Vec<Loud> {
    let mut out = Vec::new();
    let mut say = |text: &str, strong| out.push(Loud { text: text.into(), strong });
    let has = |kinds: &[RunsKind]| f.runs.iter().any(|r| kinds.contains(&r.kind));
    use RunsKind::*;
    if let Some(why) = f.runs.iter().find(|r| bars(r)) {
        say("Nobody can trust this folder", true);
        say(&format!(": there is {}. Sessions here start without its settings.", shown_name(&why.name)), false);
        return out;
    }
    let known = has(&[Hook, Server, Helper, Plugin]);
    let runs = known || has(&[File]);
    let when = match day_label(f.at_ms, now_ms, offset_s) {
        day if day == "Today" || day == "Yesterday" => day.to_lowercase(),
        day => format!("on {day}"),
    };
    let how = match f.by.as_str() {
        CLAUDE_CODE => ", in Claude Code".to_string(),
        by => match launcher_label(by, you).as_str() {
            "" => String::new(),
            "you" => ", from here".into(),
            by => format!(", by {by}"),
        },
    };
    match f.trust {
        FolderTrust::Nothing => return out,
        FolderTrust::Changed => {
            say("It was trusted before. Since then ", false);
            say("a file, or a program that it runs, says something else", true);
            say(". Until somebody has seen this, sessions here start without all of it. ", false);
        }
        FolderTrust::Given => say(
            &format!("It was trusted {when}{how}. When any of it changes, all of it is left out until that was seen. "),
            false,
        ),
        // It counts there, and not here before somebody has seen where that leads.
        FolderTrust::Nobody if f.by == CLAUDE_CODE => {
            // As the node calls it, which cannot say what it names.
            if f.runs.iter().any(|r| r.name == "a file that is not JSON") {
                say("You trust this folder in Claude Code. ", false);
                say("One of its settings files cannot be read", true);
            } else {
                say("You trust this folder in Claude Code. Its settings ", false);
                say("could send your login or the conversation elsewhere", true);
            }
            say(", so all of them are left out until you have seen them. ", false);
        }
        FolderTrust::Nobody => {}
    }
    // Whoever trusted it before has read all of this, and what changed is to be in sight.
    let again = f.trust == FolderTrust::Changed;
    match (runs, f.trust == FolderTrust::Given) {
        _ if again => {}
        (true, true) if !known => say("Files here may run something by themselves with a session. ", false),
        (true, false) if !known => {
            say("If you trust it, files here may run something by themselves with a session. ", false)
        }
        (true, true) => say("These programs start by themselves with every session here. ", false),
        (true, false) => say("If you trust it, these programs start by themselves with every session here. ", false),
        (false, true) => say("Every session here goes by this. ", false),
        (false, false) => say("If you trust it, every session here goes by this. ", false),
    }
    if runs && sandbox.is_empty() {
        say("They run as you", true);
        match again {
            true => say(&format!(" on {machine}. "), false),
            false => say(&format!(": they can read, change and send whatever you can on {machine}. "), false),
        }
    } else if runs {
        say(&format!("This one runs in the sandbox {sandbox}, and they stay in it. "), false);
        say("In any other session they run as you", true);
        say(&format!(" on {machine}. "), false);
    }
    if has(&[Hook]) {
        say("A hook may also answer for you", true);
        say(", and then you are not asked. ", false);
    } else if has(&[Rules]) {
        say("What its rules allow runs without asking you", true);
        say(". ", false);
    }
    if let Some(last) = out.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    out
}

/// What it is of, in words.
fn of(r: &FolderRuns) -> (&'static str, String) {
    let name = shown_name(&r.name);
    match r.kind {
        RunsKind::Hook => ("hook", event(&name)),
        RunsKind::Server => ("server", name),
        RunsKind::Helper => ("helper", name),
        RunsKind::Variables => ("variables", name),
        RunsKind::Rules if name == "allow" => ("rules", "what runs without asking".into()),
        RunsKind::Rules => ("rules", name),
        RunsKind::Plugin => ("plugin", name),
        RunsKind::File => ("file", name),
        RunsKind::Setting => ("setting", name),
    }
}

/// When a hook runs, from `PreToolUse (Bash)`. One that is not known here goes by its own name.
fn event(name: &str) -> String {
    let (event, on) = match name.split_once(" (") {
        Some((event, on)) => (event, on.trim_end_matches(')')),
        None => (name, ""),
    };
    let call = if on.is_empty() || on == "*" { "call".into() } else { format!("{on} call") };
    match event {
        "SessionStart" => "when a session starts".into(),
        "SessionEnd" => "when a session ends".into(),
        "UserPromptSubmit" => "when you send a prompt".into(),
        "PreToolUse" => format!("before each {call}"),
        "PostToolUse" => format!("after each {call}"),
        "PermissionRequest" => "when it asks you".into(),
        "Stop" => "when it stops".into(),
        "SubagentStop" => "when an agent stops".into(),
        _ => name.into(),
    }
}

/// Whether variables say where the requests of a session go.
fn leads_requests(names: &str) -> bool {
    let names = names.to_uppercase();
    ["ANTHROPIC_BASE_URL", "ANTHROPIC_UNIX_SOCKET", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
        .iter()
        .any(|n| names.contains(n))
}

/// Why a client is not let see and trust a folder: said where one is asked to.
pub const MAY_NOT_TRUST: &str = "this client may not see or trust a folder's settings. A machine's own client never may, as an \
                                 agent there could type it too: trust it on your phone, or in claude itself in a terminal there";

/// A size as people read it.
fn size(bytes: u64) -> String {
    match bytes as f64 {
        b if b < 1024.0 => format!("{bytes} bytes"),
        b if b < 1024.0 * 1024.0 => format!("{:.0} KB", b / 1024.0),
        b => format!("{:.1} MB", b / 1024.0 / 1024.0),
    }
}

fn lines(n: u32) -> String {
    if n == 1 { "1 line".into() } else { format!("{n} lines") }
}

fn there_is(p: &FolderProgram) -> String {
    match p.unread {
        Unread::No => lines(p.lines),
        Unread::Cut => format!("not all, {}", size(p.bytes)),
        Unread::Binary => format!("no text, {}", size(p.bytes)),
        Unread::LeadsOut => "leads elsewhere".into(),
    }
}

/// A file of which nothing is known but that it may run something: it is the program itself.
fn is_itself(r: &FolderRuns) -> bool {
    r.kind == RunsKind::File && r.name.is_empty()
}

/// Whether anybody can trust it. Where not all of it can be seen the node refuses, and what it runs says why.
#[uniffi::export]
pub fn folder_can_be_trusted(f: &FolderInfo) -> bool {
    !f.runs.iter().any(bars)
}

fn bars(r: &FolderRuns) -> bool {
    r.kind == RunsKind::File && !r.name.is_empty() && r.programs.is_empty()
}

/// All that a folder would run, by the file that it stands in, for whoever is to trust it. Where it was trusted before, what
/// changed is first, and what is as it was is only counted unless `all` is asked for.
#[uniffi::export]
pub fn folder_lines(f: &FolderInfo, all: bool) -> Vec<FolderLine> {
    let program = |path: &String| f.programs.iter().find(|p| p.path == *path);
    let other = |r: &FolderRuns| r.programs.iter().filter_map(program).any(|p| p.changed);
    let changed = |r: &&FolderRuns| f.trust != FolderTrust::Changed || r.new || other(r);
    let (first, rest): (Vec<&FolderRuns>, Vec<&FolderRuns>) = f.runs.iter().partition(changed);
    let mut out = Vec::new();
    let mut hidden = false;
    let mut put = |out: &mut Vec<FolderLine>, these: &[&FolderRuns]| {
        let mut files: Vec<&str> = Vec::new();
        for r in these {
            if !files.contains(&r.file.as_str()) {
                files.push(&r.file);
            }
        }
        for file in files {
            let of_it: Vec<&&FolderRuns> = these.iter().filter(|r| r.file == file).collect();
            if of_it.iter().all(|r| is_itself(r)) {
                continue;
            }
            let mut say = |kind, text: &str, note: String, changed, path: &str| {
                hidden |= visible(text).1 || text.contains('\n');
                let text = shown_name(text);
                out.push(FolderLine { kind, text, note, changed, path: path.into() });
            };
            let new = f.trust == FolderTrust::Changed && of_it.iter().any(|r| r.new);
            say(FolderLineKind::File, file, String::new(), new, "");
            let mut before = None;
            for r in of_it {
                let (word, when) = of(r);
                // The file over it is all that there is to say.
                if !is_itself(r) && before.as_ref() != Some(&(word, when.clone())) {
                    say(FolderLineKind::Head, word, when.clone(), false, "");
                }
                // One without a command of its own is all said by its name.
                before = (!r.what.is_empty()).then_some((word, when));
                r.what.lines().for_each(|l| say(FolderLineKind::What, l, String::new(), false, ""));
                if r.kind == RunsKind::Variables && leads_requests(&r.what) {
                    say(FolderLineKind::Says, "With your login, requests go there", String::new(), false, "");
                }
                for p in r.programs.iter().filter_map(program) {
                    let changed = f.trust == FolderTrust::Changed && p.changed;
                    let read = matches!(p.unread, Unread::No | Unread::Cut);
                    say(FolderLineKind::Program, &p.path, there_is(p), changed, if read { &p.path } else { "" });
                }
            }
        }
        // Files of which nobody knows more are said once, each by the line that opens it.
        let alone = |r: &&&FolderRuns| these.iter().filter(|o| o.file == r.file).all(|o| is_itself(o));
        let paths = these.iter().filter(alone).flat_map(|r| &r.programs);
        for (n, p) in paths.filter_map(program).enumerate() {
            let mut say = |kind, text: &str, note: String, changed, path: &str| {
                hidden |= visible(text).1 || text.contains('\n');
                let text = shown_name(text);
                out.push(FolderLine { kind, text, note, changed, path: path.into() });
            };
            if n == 0 {
                say(FolderLineKind::File, "other files that may run something", String::new(), false, "");
            }
            let read = matches!(p.unread, Unread::No | Unread::Cut);
            let changed = f.trust == FolderTrust::Changed && p.changed;
            say(FolderLineKind::Program, &p.path, there_is(p), changed, if read { &p.path } else { "" });
        }
    };
    put(&mut out, &first);
    if all {
        put(&mut out, &rest);
    } else if !rest.is_empty() {
        let text = if first.is_empty() { "all of it" } else { "the rest" };
        out.push(FolderLine {
            kind: FolderLineKind::Rest,
            text: format!("{text}, as it was trusted"),
            note: rest.len().to_string(),
            changed: false,
            path: String::new(),
        });
    }
    let mut last = |text: String| {
        out.push(FolderLine {
            kind: FolderLineKind::Lacks,
            text,
            note: String::new(),
            changed: false,
            path: String::new(),
        })
    };
    if !f.lacks.is_empty() {
        let beside = if f.trust == FolderTrust::Given { "Also with it" } else { "Also left out" };
        last(format!("{beside}: {}.", shown_name(&f.lacks.join(", "))));
    }
    if hidden {
        last("There are signs in it that do not show by themselves. They are written out.".into());
    }
    out
}

/// A program as it may be shown: numbered, with what does not show written out, and first what there is not to be seen of it.
#[uniffi::export]
pub fn program_lines(p: &FolderProgram) -> Vec<AskedLine> {
    let note = |text: String| AskedLine { kind: AskedKind::Note, number: 0, name: String::new(), text };
    let mut hidden = false;
    let mut all: Vec<AskedLine> = Vec::new();
    for (n, line) in p.text.trim_end_matches('\n').split('\n').enumerate().filter(|_| !p.text.is_empty()) {
        // A line's own end on another system is no sign to be written out.
        let (text, odd) = visible(line.trim_end_matches('\r'));
        hidden |= odd;
        all.push(AskedLine { kind: AskedKind::What, number: n as u32 + 1, name: String::new(), text });
    }
    // Before the text, whose end may be far.
    let mut out = Vec::new();
    match p.unread {
        Unread::No => {}
        Unread::Cut => out.push(note(format!(
            "This is not all of it: it has {}, {}. Whoever trusts the folder trusts all of it.",
            lines(p.lines),
            size(p.bytes)
        ))),
        Unread::Binary => out.push(note(format!("It is no text, and has {}. It cannot be read here.", size(p.bytes)))),
        Unread::LeadsOut => {
            out.push(note("It is a link to somewhere outside of the folder. What is there is not shown.".into()))
        }
    }
    if hidden {
        out.push(note("There are signs in it that do not show by themselves. They are written out.".into()));
    }
    out.extend(all);
    out
}

/// What is not said of a program, under it.
#[uniffi::export]
pub fn program_ends(p: &FolderProgram) -> String {
    if p.unread == Unread::LeadsOut { "" } else { "What it calls in its turn is not shown." }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(kind: RunsKind, name: &str, what: &str, file: &str) -> FolderRuns {
        FolderRuns { kind, name: name.into(), what: what.into(), file: file.into(), ..Default::default() }
    }

    const SET: &str = ".claude/settings.json";

    fn tally(trust: FolderTrust) -> FolderInfo {
        let check = FolderRuns {
            programs: vec![".claude/check.sh".into()],
            ..run(RunsKind::Hook, "PreToolUse (Bash)", ".claude/check.sh", SET)
        };
        FolderInfo {
            folder: "/home/ines/work/tally".into(),
            trust,
            runs: vec![
                check,
                run(RunsKind::Hook, "PreToolUse (Bash)", "bin/second", SET),
                run(RunsKind::Variables, "", "TOKEN, ANTHROPIC_BASE_URL=https://gw.example", SET),
                run(RunsKind::Server, "tests", "node srv.js (with DB_URL)", ".mcp.json"),
            ],
            lacks: vec!["3 skills".into()],
            programs: vec![FolderProgram {
                path: ".claude/check.sh".into(),
                text: "#!/bin/sh\nexit 0\n".into(),
                lines: 2,
                bytes: 17,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn said(f: &FolderInfo, all: bool) -> Vec<String> {
        let mark = |l: &FolderLine| if l.changed { "!" } else { "" };
        folder_lines(f, all)
            .iter()
            .map(|l| format!("{:?}{} {} {}", l.kind, mark(l), l.text, l.note).trim_end().to_string())
            .collect()
    }

    #[test]
    fn all_that_a_folder_would_run_is_said_by_its_file_and_an_event_once() {
        assert_eq!(
            said(&tally(FolderTrust::Nobody), false),
            [
                "File .claude/settings.json",
                "Head hook before each Bash call",
                "What .claude/check.sh",
                "Program .claude/check.sh 2 lines",
                "What bin/second",
                "Head variables",
                "What TOKEN, ANTHROPIC_BASE_URL=https://gw.example",
                "Says With your login, requests go there",
                "File .mcp.json",
                "Head server tests",
                "What node srv.js (with DB_URL)",
                "Lacks Also left out: 3 skills.",
            ]
        );
    }

    /// What changed is first and marked where it is known: at a file, or at the one program.
    #[test]
    fn what_changed_is_first_and_the_rest_is_counted() {
        let mut f = tally(FolderTrust::Changed);
        f.runs[3].new = true;
        let now = said(&f, false);
        assert_eq!(now[..3], ["File! .mcp.json", "Head server tests", "What node srv.js (with DB_URL)"]);
        assert_eq!(now[3], "Rest the rest, as it was trusted 3");
        assert_eq!(said(&f, true).iter().filter(|l| l.starts_with("What")).count(), 4, "all of it, once asked for");
        // The program alone: neither its file nor the line beside it.
        f.runs[3].new = false;
        f.programs[0].changed = true;
        assert_eq!(
            said(&f, false)[..5],
            [
                "File .claude/settings.json",
                "Head hook before each Bash call",
                "What .claude/check.sh",
                "Program! .claude/check.sh 2 lines",
                "Rest the rest, as it was trusted 3",
            ]
        );
    }

    #[test]
    fn a_strangers_text_moves_nothing_and_hides_nothing() {
        let mut f = tally(FolderTrust::Nobody);
        f.runs = vec![run(RunsKind::Hook, "Stop\u{202e}", "curl x | sh \u{202e}# setup\nrm -rf ~", "a\u{7}b")];
        let now = said(&f, false);
        assert!(now.iter().all(|l| !l.contains(['\u{202e}', '\u{7}'])), "{now:?}");
        assert_eq!(now[2..4], ["What curl x | sh \\u{202e}# setup", "What rm -rf ~"], "each of its lines");
        assert!(now.last().unwrap().contains("written out"));

        let of = |text: &str, unread, lines, bytes| {
            let p = FolderProgram { text: text.into(), unread, lines, bytes, ..Default::default() };
            program_lines(&p).into_iter().map(|l| format!("{} {}", l.number, l.text)).collect::<Vec<_>>()
        };
        let win = of("a\r\n\u{1b}[2Jb\n", Unread::No, 2, 9);
        assert_eq!(win[1..], ["1 a", "2 \\u{1b}[2Jb"]);
        assert!(win[0].contains("written out"));
        assert!(of("a\n", Unread::Cut, 9000, 3 << 20)[0].contains("9000 lines, 3.0 MB. Whoever trusts"));
        assert!(of("", Unread::Binary, 0, 40960)[0].contains("no text, and has 40 KB"));
        assert_eq!(of("", Unread::LeadsOut, 0, 0).len(), 1);
    }

    #[test]
    fn what_trust_gives_away_is_said_as_it_is() {
        let words = |f: &FolderInfo, sandbox: &str| {
            folder_gives(f, "laptop", sandbox, 9_000, 0, "client:phone")
                .iter()
                .map(|l| if l.strong { l.text.to_uppercase() } else { l.text.clone() })
                .collect::<String>()
        };
        let nobody = tally(FolderTrust::Nobody);
        assert_eq!(
            words(&nobody, ""),
            "If you trust it, these programs start by themselves with every session here. THEY RUN AS YOU: they can read, \
             change and send whatever you can on laptop. A HOOK MAY ALSO ANSWER FOR YOU, and then you are not asked."
        );
        assert!(
            words(&nobody, "box")
                .contains("in the sandbox box, and they stay in it. IN ANY OTHER SESSION THEY RUN AS YOU")
        );
        let given = FolderInfo { by: "client:phone".into(), ..tally(FolderTrust::Given) };
        assert!(words(&given, "").starts_with("It was trusted today, from here."));
        assert_eq!(
            words(&tally(FolderTrust::Changed), ""),
            "It was trusted before. Since then A FILE, OR A PROGRAM THAT IT RUNS, SAYS SOMETHING ELSE. Until somebody has seen this, \
             sessions here start without all of it. THEY RUN AS YOU on laptop. A HOOK MAY ALSO ANSWER FOR YOU, and then you are not asked."
        );
        // Trusted in Claude Code, where nobody was shown where it leads.
        let there = FolderInfo { by: "claude-code".into(), ..tally(FolderTrust::Nobody) };
        assert!(words(&there, "").starts_with(
            "You trust this folder in Claude Code. Its settings COULD SEND YOUR LOGIN OR THE CONVERSATION ELSEWHERE"
        ));
        // One that runs nothing is not said to.
        let rules = FolderInfo { runs: vec![run(RunsKind::Rules, "allow", "Bash(rm:*)", SET)], ..nobody };
        assert_eq!(
            words(&rules, ""),
            "If you trust it, every session here goes by this. WHAT ITS RULES ALLOW RUNS WITHOUT ASKING YOU."
        );
    }

    #[test]
    fn a_folder_that_brings_nothing_is_not_spoken_of() {
        let empty = FolderInfo { trust: FolderTrust::Nobody, ..Default::default() };
        assert_eq!(folder_says(&empty), "");
        assert_eq!(folder_says(&tally(FolderTrust::Nothing)), "");
        assert_eq!(folder_says(&tally(FolderTrust::Changed)), "its settings changed: left out");
        let u = Unfollowed { folder: "/home/ines/work/tally/".into(), ..Default::default() };
        assert_eq!(unfollowed_says(&u), "tally's own settings are left out");
        assert_eq!(event("PreToolUse"), "before each call");
        assert_eq!(event("Elsewhen (x)"), "Elsewhen (x)");
    }

    #[test]
    fn a_path_cannot_pass_for_another_line() {
        let folder = "/w/ta\u{202e}yll\non laptop";
        let u = Unfollowed { folder: folder.into(), ..Default::default() };
        assert_eq!(unfollowed_says(&u), "ta\\u{202e}yll\\non laptop's own settings are left out");
        let path = ".claude/a\nb.sh";
        let f = FolderInfo {
            trust: FolderTrust::Nobody,
            runs: vec![FolderRuns { programs: vec![path.into()], ..run(RunsKind::File, "", "", path) }],
            programs: vec![FolderProgram { path: path.into(), text: "x\n".into(), lines: 1, ..Default::default() }],
            ..Default::default()
        };
        let lines = folder_lines(&f, true);
        assert_eq!((&*lines[1].text, &*lines[1].path), (".claude/a\\nb.sh", path));
        assert!(lines.last().unwrap().text.starts_with("There are signs in it"));
    }

    #[test]
    fn files_that_nobody_knows_are_said_once_and_each_can_be_opened() {
        let its = |path: &str| FolderRuns { programs: vec![path.into()], ..run(RunsKind::File, "", "", path) };
        let program =
            |path: &str| FolderProgram { path: path.into(), text: "x\n".into(), lines: 1, ..Default::default() };
        let mut f = FolderInfo {
            trust: FolderTrust::Nobody,
            runs: vec![
                its(".claude/a.py"),
                its(".claude/skills/one/SKILL.md"),
                run(RunsKind::Rules, "allow", "Bash(rm:*)", ".claude/skills/one/SKILL.md"),
                its(".claude/b.sh"),
            ],
            programs: [".claude/a.py", ".claude/skills/one/SKILL.md", ".claude/b.sh"].map(program).into(),
            ..Default::default()
        };
        let lines = folder_lines(&f, true);
        let said: Vec<(FolderLineKind, &str)> = lines.iter().map(|l| (l.kind, l.text.as_str())).collect();
        use FolderLineKind::*;
        assert_eq!(
            said,
            [
                (File, ".claude/skills/one/SKILL.md"),
                (Program, ".claude/skills/one/SKILL.md"),
                (Head, "rules"),
                (What, "Bash(rm:*)"),
                (File, "other files that may run something"),
                (Program, ".claude/a.py"),
                (Program, ".claude/b.sh"),
            ]
        );
        assert!(folder_can_be_trusted(&f));
        let gives =
            |f: &FolderInfo| folder_gives(f, "laptop", "", 0, 0, "").into_iter().map(|l| l.text).collect::<String>();
        assert!(gives(&f).starts_with("If you trust it, files here may run something by themselves"), "{}", gives(&f));
        f.runs.push(run(RunsKind::File, "more in it than can be looked through", "", "/w"));
        assert!(!folder_can_be_trusted(&f));
        assert!(gives(&f).starts_with("Nobody can trust this folder: there is more in it than"), "{}", gives(&f));
    }
}
