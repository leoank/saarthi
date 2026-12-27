//! A call that waits for a person, as every client shows it before it is allowed: all of it, line by line, and nothing in it
//! that does not show.

use saarthi_client::v2;
use serde_json::Value;

use crate::{PendingInfo, ToolKind};

/// One input of a call, by the harness's name for it.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct CallInput {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AskedKind {
    /// What it is about: a line of a command, or of a file that is written, with its number where there are several.
    What,
    /// The file it is about.
    Path,
    /// The change that it would make.
    Added,
    Removed,
    /// Another input, by `name`.
    Input,
    /// What is to be known of it besides.
    Note,
    /// The agent's own words of it.
    About,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AskedLine {
    pub kind: AskedKind,
    /// Of a line of several, else 0. One that is only wrapped where it is drawn has none, and so is no line of its own.
    pub number: u32,
    pub name: String,
    pub text: String,
}

/// All of what is to be allowed, as lines.
#[uniffi::export]
pub fn asked(p: &PendingInfo) -> Vec<AskedLine> {
    let mut hidden = false;
    let mut out = Vec::new();
    let mut say = |kind, number, name: &str, text: &str| {
        let (name, a) = visible(name);
        let (text, b) = visible(text);
        hidden |= a || b;
        out.push(AskedLine { kind, number, name, text });
    };
    if p.change.is_some() || matches!(p.kind, ToolKind::Read) && !p.summary.is_empty() {
        say(AskedKind::Path, 0, "", &p.summary);
    } else {
        // What follows the last line of a command is nothing that runs.
        let lines: Vec<&str> = p.summary.trim_end_matches(['\n', ' ']).split('\n').collect();
        for (n, line) in lines.iter().enumerate().filter(|_| !p.summary.is_empty()) {
            say(AskedKind::What, if lines.len() > 1 { n as u32 + 1 } else { 0 }, "", line);
        }
    }
    let (mut short, mut long): (Vec<_>, Vec<_>) = p.inputs.iter().partition(|i| i.value.len() < 80);
    if p.change.is_none() {
        short.append(&mut long);
    }
    for i in short {
        let (name, value) = in_words(p.kind, i);
        say(AskedKind::Input, 0, name, &value);
    }
    if let Some(change) = &p.change {
        if p.kind == ToolKind::Write {
            say(AskedKind::Note, 0, "", "The whole file. What stood in it before, if there is one, is gone.");
        }
        for (n, line) in change.lines().enumerate() {
            let (kind, text) = match line.strip_prefix("- ") {
                Some(text) => (AskedKind::Removed, text),
                // Of a whole file every line is new, and that is said.
                None if p.kind == ToolKind::Write => (AskedKind::What, line.strip_prefix("+ ").unwrap_or(line)),
                None => (AskedKind::Added, line.strip_prefix("+ ").unwrap_or(line)),
            };
            say(kind, n as u32 + 1, "", text);
        }
    }
    for i in long {
        let (name, value) = in_words(p.kind, i);
        say(AskedKind::Input, 0, name, &value);
    }
    if !p.about.trim().is_empty() {
        say(AskedKind::About, 0, "", p.about.trim());
    }
    if hidden {
        let text = "There are signs in it that do not show by themselves. They are written out.".into();
        out.push(AskedLine { kind: AskedKind::Note, number: 0, name: String::new(), text });
    }
    out
}

/// The call when one line is all of it: what may be allowed where there is no room for more. The agent's own words of it are
/// no part of what runs.
#[uniffi::export]
pub fn asked_in_a_line(p: &PendingInfo) -> Option<String> {
    let mut lines = asked(p).into_iter().filter(|l| l.kind != AskedKind::About);
    let only = lines.next().filter(|l| l.kind == AskedKind::What || l.kind == AskedKind::Path);
    if p.question || p.sandbox_off || lines.next().is_some() {
        return None;
    }
    Some(format!("{}  {}", visible(&p.tool_name).0, only?.text))
}

/// An input in words where they are known; else as it is.
fn in_words(kind: ToolKind, i: &CallInput) -> (&str, String) {
    let minutes = || i.value.parse::<i64>().ok().filter(|ms| *ms >= 1000);
    match (kind, i.name.as_str(), i.value.as_str()) {
        (ToolKind::Shell, "run_in_background", "true") => ("runs", "in the background".into()),
        (ToolKind::Shell, "timeout", _) if minutes().is_some() => {
            ("for", format!("{} at most", crate::format::span(minutes().unwrap_or_default())))
        }
        (ToolKind::Edit, "replace_all", "true") => ("where", "every place in the file that has this".into()),
        _ => (&i.name, i.value.clone()),
    }
}

/// Whether a text is one line in which everything shows.
#[uniffi::export]
pub fn shows_whole(text: &str) -> bool {
    !text.contains(['\n', '\t']) && !visible(text).1
}

/// A text of somebody else's as one may decide by it: what does not show is written out.
#[uniffi::export]
pub fn shown_text(text: &str) -> String {
    visible(text).0
}

/// A name that somebody else gave, a title or a path, as a part of a line: the end of a line is written out too, by which it could
/// pass for the next one.
#[uniffi::export]
pub fn shown_name(text: &str) -> String {
    visible(text).0.replace('\n', "\\n")
}

/// A text with whatever does not show, or moves what stands beside it, written out; and whether there was any.
pub fn visible(text: &str) -> (String, bool) {
    let mut any = false;
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    for (n, &c) in chars.iter().enumerate() {
        let hidden = match c {
            '\n' => false,
            '\t' => {
                out.push_str("    ");
                continue;
            }
            // Joiners belong to the letters of many scripts, and to none of a command.
            '\u{200c}' | '\u{200d}' => {
                let ascii = |c: Option<&char>| c.is_none_or(char::is_ascii);
                ascii(n.checked_sub(1).and_then(|n| chars.get(n))) || ascii(chars.get(n + 1))
            }
            '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' => true,
            '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' => true,
            '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}' => true,
            c => c.is_control(),
        };
        any |= hidden;
        if hidden { out.extend(c.escape_unicode()) } else { out.push(c) }
    }
    (out, any)
}

/// What a request says of its call. A hub of before revision 3 says it by the harness's input alone: then each is shown by its
/// raw name, but for the one that it is about.
pub(crate) fn call_of(call: Option<v2::Call>, input: &Value, about: Option<String>) -> v2::Call {
    if let Some(mut call) = call {
        // By the names that `in_words` knows, so that there is one way to say them, and none is left out.
        let how = [
            (call.background, "run_in_background", "true".to_string()),
            (call.timeout_ms > 0, "timeout", call.timeout_ms.to_string()),
            (call.everywhere, "replace_all", "true".to_string()),
        ];
        let how = how.into_iter().filter(|(is, ..)| *is);
        call.others.extend(how.map(|(_, name, value)| v2::Input { name: name.into(), value }));
        return call;
    }
    let what = about.unwrap_or_default();
    let mut said = false;
    let mut others = Vec::new();
    for (name, value) in input.as_object().into_iter().flatten() {
        if !said && !what.is_empty() && value.as_str() == Some(&what) {
            said = true;
            continue;
        }
        let value = value.as_str().map_or_else(|| value.to_string(), str::to_string);
        others.push(v2::Input { name: name.clone(), value });
    }
    // The one name that is known, as it has to be seen before all else.
    let sandbox_off = input["dangerouslyDisableSandbox"] == true;
    v2::Call { what, others, sandbox_off, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AskedKind::*;

    fn bash(command: &str) -> PendingInfo {
        PendingInfo { tool_name: "Bash".into(), kind: ToolKind::Shell, summary: command.into(), ..Default::default() }
    }

    fn lines(p: &PendingInfo) -> Vec<(AskedKind, u32, String)> {
        let said = |l: AskedLine| if l.name.is_empty() { l.text } else { format!("{}: {}", l.name, l.text) };
        asked(p).into_iter().map(|l| (l.kind, l.number, said(l))).collect()
    }

    fn inputs(of: &[(&str, &str)]) -> Vec<CallInput> {
        of.iter().map(|(n, v)| CallInput { name: n.to_string(), value: v.to_string() }).collect()
    }

    #[test]
    fn a_call_is_shown_with_all_that_it_is_given() {
        assert_eq!(lines(&bash("ls -la")), [(What, 0, "ls -la".into())]);
        let p = PendingInfo {
            inputs: inputs(&[("run_in_background", "true"), ("timeout", "600000"), ("shell", "zsh")]),
            about: "Look around".into(),
            ..bash("git status\n\nrm -rf ~/work\n")
        };
        let words = lines(&p);
        assert_eq!(
            words[..3],
            [(What, 1, "git status".into()), (What, 2, "".into()), (What, 3, "rm -rf ~/work".into())]
        );
        let rest: Vec<&str> = words[3..].iter().map(|l| l.2.as_str()).collect();
        assert_eq!(rest, ["runs: in the background", "for: 10m at most", "shell: zsh", "Look around"]);
        // A server's own `timeout` is no word of ours.
        let mcp = PendingInfo {
            tool_name: "mcp__x__y".into(),
            inputs: inputs(&[("timeout", "600000"), ("body", &"long ".repeat(40)), ("to", "crew")]),
            ..Default::default()
        };
        let words = lines(&mcp);
        assert_eq!((words[0].2.as_str(), words[1].2.as_str(), words[2].0), ("timeout: 600000", "to: crew", Input));
    }

    #[test]
    fn a_change_is_its_lines_under_its_file() {
        let p = PendingInfo {
            tool_name: "Edit".into(),
            kind: ToolKind::Edit,
            summary: "/w/a.rs".into(),
            change: Some("- old\n+ new\n+ ".into()),
            inputs: inputs(&[("replace_all", "true")]),
            ..Default::default()
        };
        let words = lines(&p);
        assert_eq!(words[0], (Path, 0, "/w/a.rs".into()));
        assert_eq!(words[1].2, "where: every place in the file that has this");
        assert_eq!(words[2..], [(Removed, 1, "old".into()), (Added, 2, "new".into()), (Added, 3, "".into())]);
        let file = PendingInfo { kind: ToolKind::Write, inputs: Vec::new(), ..p };
        assert!(lines(&file)[1].2.starts_with("The whole file"));
        let file = PendingInfo { change: Some("+ new\n+ ".into()), ..file };
        assert_eq!(lines(&file)[2..], [(What, 1, "new".into()), (What, 2, "".into())]);
        assert_eq!(asked_in_a_line(&file), None);
    }

    #[test]
    fn what_does_not_show_is_written_out() {
        let words = lines(&bash("make\u{1b}[2K\rls \u{202e}hs"));
        assert_eq!(words[0].2, "make\\u{1b}[2K\\u{d}ls \\u{202e}hs");
        assert_eq!(words[1].0, Note);
        // Hindi keeps its joiners, and a command has none.
        assert_eq!(visible("क्\u{200d}ष"), ("क्\u{200d}ष".into(), false));
        assert_eq!(visible("r\u{200d}m"), ("r\\u{200d}m".into(), true));
    }

    #[test]
    fn a_name_stays_in_its_line_and_what_was_shown_once_stays_so() {
        let name = "a/b\n/w on laptop, trusted\x1b[2J\u{202e}";
        assert_eq!(shown_name(name), "a/b\\n/w on laptop, trusted\\u{1b}[2J\\u{202e}");
        assert_eq!(shown_name(&shown_name(name)), shown_name(name));
        assert_eq!(shown_name("क्\u{200d}ष, 👩\u{200d}💻"), "क्\u{200d}ष, 👩\u{200d}💻");
        assert_eq!(shown_text("one\ntwo\u{2066}"), "one\ntwo\\u{2066}");
        assert!(shows_whole("ls -la") && !shows_whole("ls\nrm x") && !shows_whole("ls \u{202e}x"));
    }

    #[test]
    fn one_line_is_all_of_a_call_only_when_nothing_else_is_there() {
        assert_eq!(asked_in_a_line(&bash("ls")).as_deref(), Some("Bash  ls"));
        let told = PendingInfo { about: "Look".into(), ..bash("ls") };
        assert_eq!(asked_in_a_line(&told).as_deref(), Some("Bash  ls"));
        for more in [
            bash("ls\nrm x"),
            bash("ls\u{202e}"),
            PendingInfo { sandbox_off: true, ..bash("ls") },
            PendingInfo { inputs: inputs(&[("timeout", "1")]), ..bash("ls") },
            PendingInfo { tool_name: "mcp__a__b".into(), ..Default::default() },
        ] {
            assert_eq!(asked_in_a_line(&more), None, "{more:?}");
        }
    }

    #[test]
    fn of_an_older_hub_all_inputs_are_shown_by_their_names() {
        let input = serde_json::json!({"command": "ls", "dangerouslyDisableSandbox": true, "timeout": 5});
        // What the hub says of how it runs is shown as well.
        let said = v2::Call { background: true, timeout_ms: 600_000, everywhere: true, ..Default::default() };
        let c = call_of(Some(said), &input, None);
        let said: Vec<_> = c.others.iter().map(|i| (i.name.as_str(), i.value.as_str())).collect();
        assert_eq!(said, [("run_in_background", "true"), ("timeout", "600000"), ("replace_all", "true")]);
        let c = call_of(None, &input, Some("ls".into()));
        assert_eq!((c.what.as_str(), c.sandbox_off, c.others.len()), ("ls", true, 2));
        let c = call_of(None, &serde_json::json!({"file_path": "/a", "content": "x"}), Some("/a".into()));
        assert_eq!((c.others[0].name.as_str(), c.others[0].value.as_str()), ("content", "x"));
    }
}
