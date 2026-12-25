//! Writing a conversation of Claude Code's at a place, line by line (ADR-0096, ADR-0099,
//! [[EXP-20261224-g67txn]]): the paths moved with the names claude makes of them, thinking and encoded
//! data as they were, the recorded prompt and environment left behind, the chain of parents whole, and
//! the lines under the id of the session they are written for.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Value, json};

use super::records::project_name;
use crate::{Place, Restore};

/// What the line that says where a fork goes on is wrapped in, by which it is known again.
const NOTICE: &str = "saarthi-fork";

/// The result of a call the fork was cut off from, in claude's own words for one it finds last in a transcript.
/// With a line after it claude leaves such a call out instead, and the model takes it for never made
/// ([[EXP-20261225-1brvhb]]).
const CUT: &str = "[Tool call interrupted: the session was forked before this call's result was recorded, so its \
    outcome is unknown. Check whether it took effect before relying on it or running it again.]";

/// What a fork's notice says, of a user line's text that is one.
pub(super) fn notice(said: &str) -> Option<&str> {
    said.strip_prefix(&format!("<{NOTICE}>\n"))?.strip_suffix(&format!("\n</{NOTICE}>"))
}

/// The paths to move: each `(from, to)` with both set and different. A directory's second
/// spelling through a symlink (macOS's `/private/var` and `/var`) is moved too.
fn moves(from_cwd: &str, to_cwd: &str, from_home: &str, to_home: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |from: &str, to: &str| {
        let (from, to) = (from.trim_end_matches('/'), to.trim_end_matches('/'));
        if !from.is_empty() && !to.is_empty() && from != to && !out.iter().any(|(f, _): &(String, String)| f == from) {
            out.push((from.to_string(), to.to_string()));
        }
    };
    add(from_cwd, to_cwd);
    // Not of one that stays: the short spelling stands inside the long one, which is not moved.
    if let Some(short) = from_cwd.strip_prefix("/private").filter(|_| from_cwd != to_cwd) {
        add(short, to_cwd);
    }
    add(from_home, to_home);
    out
}

/// Where the conversation's own directory `from` goes at `to`: there, or, when it was last in a
/// directory `last` below its own and `to` is that same directory (which clients offer first) or its
/// like in another checkout, whose top is `checkout`, to the one `to` is below. A `to` that only ends in
/// the same name is no such thing: `/w/pkg/pkg` forked into `~/pkg`.
fn goes_to<'a>(from: &str, last: &str, to: &'a str, checkout: &str) -> &'a str {
    let Ok(below) = Path::new(last).strip_prefix(from) else { return to };
    match Path::new(to).ancestors().nth(below.components().count()).and_then(Path::to_str) {
        Some(above) if to == last || (Path::new(to).ends_with(below) && above == checkout) => above,
        _ => to,
    }
}

/// The names claude makes of a directory under `projects/`, moved with it: the memory's
/// (`from_memory`, as the old lines name it, to that of `to_root`), the old transcript's, which
/// a compaction's summary sends the model to and whose lines the fork's own holds, and the
/// project's. `from` and `to` are each a directory and a session id.
fn name_moves(
    from_memory: Option<&str>,
    to_root: &Path,
    from: (&str, &str),
    to: (&str, &str),
) -> Vec<(String, String)> {
    let (old, new) = (project_name(from.0), project_name(to.0));
    // One that stays is listed too: it keeps the project's move off the memory's name, when
    // a fork goes from a repository's main directory to a worktree of it.
    let memory = from_memory.map(|m| {
        let root = project_name(&to_root.to_string_lossy());
        (format!("/projects/{m}/memory"), format!("/projects/{root}/memory"))
    });
    let transcript = (format!("/projects/{old}/{}.jsonl", from.1), format!("/projects/{new}/{}.jsonl", to.1));
    memory.into_iter().chain([transcript, (format!("/projects/{old}"), format!("/projects/{new}"))]).collect()
}

/// The system prompt that claude recorded, its parts one below the other. It is sent as it stands at every resume,
/// whatever `--append-system-prompt` says then ([[EXP-20261225-5g9x6m]]).
pub(super) fn recorded_prompt(line: &str) -> Option<String> {
    if !line.contains("\"prompt_snapshot\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let parts = v["attachment"]["systemPrompt"].as_array().filter(|_| v["attachment"]["type"] == "prompt_snapshot")?;
    Some(parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))
}

/// The line without that prompt in the conversation: none for the prompt itself, and a line whose parent it was
/// chained to the one before. Every other stays as it was to the byte.
pub(super) fn unprompted(line: &str, left: &mut HashMap<String, Value>) -> Option<String> {
    let about = |v: &Value| {
        ["parentUuid", "logicalParentUuid"].iter().any(|k| v[k].as_str().is_some_and(|p| left.contains_key(p)))
    };
    let Ok(mut v) = serde_json::from_str::<Value>(line) else { return Some(line.to_string()) };
    let chained = about(&v);
    for key in ["parentUuid", "logicalParentUuid"] {
        if let Some(parent) = v[key].as_str().and_then(|p| left.get(p)) {
            v[key] = parent.clone();
        }
    }
    if let (Some("prompt_snapshot"), Some(uuid)) = (v["attachment"]["type"].as_str(), v["uuid"].as_str()) {
        left.insert(uuid.to_string(), v["parentUuid"].clone());
        return None;
    }
    Some(if chained { v.to_string() } else { line.to_string() })
}

/// The project whose memory a recorded system prompt names, as claude encodes it: what stands between
/// `/projects/` and `/memory` there.
pub(super) fn recorded_memory(line: &str) -> Option<String> {
    if !line.contains("\"prompt_snapshot\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    v["attachment"]["systemPrompt"].as_array()?.iter().filter_map(Value::as_str).find_map(|text| {
        text.split("/projects/").skip(1).find_map(|rest| {
            let (name, after) = rest.split_once('/')?;
            (after.starts_with("memory") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
                .then(|| name.to_string())
        })
    })
}

/// `text` with every path of `moves` replaced where it stands as a whole path: followed by
/// `/`, the end, or a character a path does not go on with (a quote, a space, a full stop). In one
/// pass, the longest path that stands at a place winning, so what was moved is not moved again.
fn rewrite(text: &str, moves: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    // Where each path stands next, looked for again only once passed.
    let find = |from: &str, at: usize| text[at..].find(from).map(|i| at + i);
    let mut next: Vec<Option<usize>> = moves.iter().map(|(from, _)| find(from, 0)).collect();
    while let Some((start, i)) = (0..moves.len())
        .filter_map(|i| next[i].map(|at| (at, i)))
        .min_by_key(|&(at, i)| (at, Reverse(moves[i].0.len())))
    {
        let (from, to) = &moves[i];
        let end = start + from.len();
        // A dot is of the path when it goes on after it; else it ends a sentence.
        let next_char = text[end..].trim_start_matches('.').chars().next();
        if next_char.is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_')) {
            out.push_str(&text[done..start]);
            out.push_str(to);
            done = end;
            for (j, (from, _)) in moves.iter().enumerate() {
                if next[j].is_some_and(|at| at < end) {
                    next[j] = find(from, end);
                }
            }
        } else {
            next[i] = find(from, end);
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Moves a conversation's lines to another place, one at a time and in their order
/// ([[EXP-20261224-g67txn]]).
struct Relocation {
    moves: Vec<(String, String)>,
    /// The lines left behind and the parent of each, which their children take.
    left: HashMap<String, Value>,
}

impl Relocation {
    fn new(moves: Vec<(String, String)>) -> Self {
        Self { moves, left: HashMap::new() }
    }

    /// The line as the new place has it: the paths moved in each of its strings, thinking and
    /// encoded data as they were. `None` for claude's record of the system prompt, which a
    /// resume would replay with the old project's memory directory, and of the environment,
    /// which names the old machine: claude writes both anew where they are missing.
    fn line(&mut self, line: &str) -> Option<String> {
        let Ok(mut v) = serde_json::from_str::<Value>(line) else {
            return Some(line.to_string());
        };
        let mut changed = false;
        for key in ["parentUuid", "logicalParentUuid"] {
            if let Some(parent) = v[key].as_str().and_then(|p| self.left.get(p)) {
                v[key] = parent.clone();
                changed = true;
            }
        }
        if let (Some("prompt_snapshot" | "environment"), Some(uuid)) =
            (v["attachment"]["type"].as_str(), v["uuid"].as_str())
        {
            self.left.insert(uuid.to_string(), v["parentUuid"].clone());
            return None;
        }
        // An earlier fork's notice names the places it was made between, which are where they were.
        changed |= match v["message"]["content"].as_str().and_then(notice) {
            Some(_) => move_strings(&mut v["cwd"], &self.moves),
            None => move_strings(&mut v, &self.moves),
        };
        Some(if changed { v.to_string() } else { line.to_string() })
    }
}

/// Moves the paths in every string of `v`; whether any was. Thinking is signed, and the API
/// refuses a conversation whose signature changed, so its blocks are left whole.
fn move_strings(v: &mut Value, moves: &[(String, String)]) -> bool {
    match v {
        Value::String(s) if moves.iter().any(|(from, _)| s.contains(from.as_str())) => {
            let moved = rewrite(s, moves);
            let changed = moved != *s;
            *s = moved;
            changed
        }
        Value::Array(all) => all.iter_mut().fold(false, |c, x| move_strings(x, moves) | c),
        Value::Object(o)
            if !matches!(o.get("type").and_then(Value::as_str), Some("thinking" | "redacted_thinking" | "base64")) =>
        {
            o.values_mut().fold(false, |c, x| move_strings(x, moves) | c)
        }
        _ => false,
    }
}

/// The chain a transcript is written with ([`Restore`]): subagents' lines and repeats left out, a
/// line whose parent is not there chained to the one before it, as claude follows each line's
/// `parentUuid` back from the last, and each under the session's id, as claude's own fork writes them.
#[derive(Default)]
struct Chain {
    /// The session written for; empty to leave each line's.
    session: String,
    /// The calls whose results have not come, each with the line that made it.
    open: Vec<(String, String)>,
    seen: HashSet<String>,
    last: Option<String>,
}

impl Chain {
    fn line(&mut self, raw: &str) -> Option<String> {
        let mut v: Value = serde_json::from_str(raw).ok()?;
        if v["isSidechain"].as_bool() == Some(true) {
            return None;
        }
        let uuid = v["uuid"].as_str()?.to_string();
        if !self.seen.insert(uuid.clone()) {
            return None;
        }
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            match (b["type"].as_str(), b["id"].as_str(), b["tool_use_id"].as_str()) {
                (Some("tool_use"), Some(call), _) => self.open.push((call.into(), uuid.clone())),
                (Some("tool_result"), _, Some(call)) => self.open.retain(|(open, _)| open != call),
                _ => {}
            }
        }
        let lost = v["parentUuid"].as_str().is_some_and(|p| !self.seen.contains(p));
        let before = self.last.replace(uuid);
        let copied = v["sessionId"].as_str().filter(|s| !self.session.is_empty() && *s != self.session);
        if !lost {
            let Some(old) = copied else { return Some(raw.to_string()) };
            // In the line's text, so that the rest of it stays as it was to the byte: what the API is sent
            // is made of it, and it drops thinking that comes after a change.
            let (from, to) = (session_field(old), session_field(&self.session));
            if raw.matches(&from).count() == 1 {
                return Some(raw.replacen(&from, &to, 1));
            }
        }
        if copied.is_some() {
            v["sessionId"] = self.session.clone().into();
        }
        if lost {
            v["parentUuid"] = before.map_or(Value::Null, Value::String);
        }
        Some(v.to_string())
    }
}

/// As claude writes it; inside a string the quotes would be escaped.
fn session_field(id: &str) -> String {
    format!(r#""sessionId":"{id}""#)
}

/// A restore at `to`, from one place after another.
pub(super) struct Restoring {
    to: Place,
    from: Place,
    chain: Chain,
    /// `None` while the records are where they were written, whose lines go as they are.
    moving: Option<Relocation>,
}

impl Restoring {
    pub(super) fn new(to: Place) -> Self {
        let chain = Chain { session: to.session.clone(), ..Default::default() };
        Self { from: to.clone(), to, chain, moving: None }
    }

    fn moves(&self, project: &str) -> Vec<(String, String)> {
        let (from, to) = (&self.from, &self.to);
        let mut all = moves(&from.cwd, goes_to(&from.cwd, &from.last, &to.cwd, &to.checkout), &from.home, &to.home);
        all.extend(name_moves(
            (!project.is_empty()).then_some(project),
            std::path::Path::new(if to.project.is_empty() { &to.cwd } else { &to.project }),
            (&from.cwd, &from.session),
            (&to.cwd, &to.session),
        ));
        if !from.config.is_empty() && !to.config.is_empty() && from.config != to.config {
            all.push((from.config.clone(), to.config.clone()));
        }
        all
    }
}

impl Restore for Restoring {
    fn from(&mut self, from: &Place) {
        self.from = from.clone();
        let place = |p: &Place| (p.machine.clone(), p.cwd.clone(), p.home.clone(), p.config.clone());
        self.moving =
            (place(from) != place(&self.to)).then(|| Relocation::new(self.moves(&project_name(&from.project))));
    }

    fn line(&mut self, raw: &str) -> Option<String> {
        if self.moving.is_none() {
            return self.chain.line(raw);
        }
        // Where no project was recorded, the prompt names it: from here on.
        if self.from.project.is_empty()
            && let Some(project) = recorded_memory(raw)
        {
            let all = self.moves(&project);
            self.from.project = project;
            self.moving.as_mut().expect("checked above").moves = all;
        }
        let moved = self.moving.as_mut().expect("checked above").line(raw)?;
        self.chain.line(&moved)
    }

    fn notice(&mut self, ids: &mut dyn FnMut() -> String, at: &str, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut say = |chain: &mut Chain, parent: Option<String>, meta: bool, content: Value| {
            let id = ids();
            let mut line = json!({"parentUuid": parent, "isSidechain": false, "type": "user",
                "message": {"role": "user", "content": content}, "uuid": id, "timestamp": at, "userType": "external",
                "cwd": self.to.cwd, "sessionId": self.to.session});
            if meta {
                line["isMeta"] = true.into();
            }
            chain.seen.insert(id.clone());
            chain.last = Some(id);
            out.push(line.to_string());
        };
        for (call, made) in std::mem::take(&mut self.chain.open) {
            let result = json!([{"type": "tool_result", "tool_use_id": call, "content": CUT, "is_error": true}]);
            // Each after its own call, as claude writes the results of several.
            say(&mut self.chain, Some(made), false, result);
        }
        // `isMeta` is what claude marks the words with that are for the model and no prompt of the person's.
        let last = self.chain.last.clone();
        say(&mut self.chain, last, true, format!("<{NOTICE}>\n{text}\n</{NOTICE}>").into());
        out
    }

    fn last(&self) -> Option<&str> {
        self.chain.last.as_deref()
    }

    fn text(&self, text: &str) -> String {
        self.moving.as_ref().map_or_else(|| text.to_string(), |m| rewrite(text, &m.moves))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_directory_and_home_move_as_whole_paths() {
        let m = moves("/Users/ank/workspace/app", "/home/ank/src/app", "/Users/ank", "/home/ank");
        let line = r#"{"cwd":"/Users/ank/workspace/app","file":"/Users/ank/workspace/app/src/x.rs","o":"/Users/ank/workspace/apple","h":"/Users/ank/.claude/x","d":"/Users/ankur"}"#;
        assert_eq!(
            rewrite(line, &m),
            r#"{"cwd":"/home/ank/src/app","file":"/home/ank/src/app/src/x.rs","o":"/home/ank/workspace/apple","h":"/home/ank/.claude/x","d":"/Users/ankur"}"#
        );
        // ends of sentences, and names that only begin like it
        assert_eq!(
            rewrite("I'm in /Users/ank/workspace/app. Home is /Users/ank... /Users/ank/workspace/app.", &m),
            "I'm in /home/ank/src/app. Home is /home/ank... /home/ank/src/app."
        );
        assert_eq!(
            rewrite("/Users/ank/workspace/app.git /Users/ank/workspace/app..bak", &m),
            "/home/ank/workspace/app.git /home/ank/workspace/app..bak"
        );
        // a temporary directory's two spellings
        let m = moves("/private/var/folders/x/a", "/tmp/b", "", "");
        assert_eq!(rewrite("/var/folders/x/a/f /private/var/folders/x/a", &m), "/tmp/b/f /tmp/b");
        assert!(moves("/w", "/w", "", "/home/x").is_empty());
        assert!(moves("/private/tmp/a", "/private/tmp/a", "", "").is_empty());
    }

    #[test]
    fn a_fork_into_the_directory_a_session_had_gone_to_moves_what_is_above_it() {
        assert_eq!(goes_to("/w/app", "/w/app", "/v/new", ""), "/v/new");
        assert_eq!(goes_to("/w/app", "", "/v/new", ""), "/v/new");
        assert_eq!(goes_to("/w/app", "/w/app/crates/node", "/v/new", "/v/new"), "/v/new");
        assert_eq!(goes_to("/w/app", "/w/app/crates/node", "/w/app/crates/node", ""), "/w/app");
        assert_eq!(goes_to("/w/app", "/w/app/crates/node", "/v/new/crates/node", "/v/new"), "/v/new");
        assert_eq!(goes_to("/w/app", "/elsewhere", "/elsewhere", ""), "/elsewhere");
        // Of the same name below: just a name, or a checkout of its own.
        assert_eq!(goes_to("/w/pkg", "/w/pkg/pkg", "/home/x/pkg", ""), "/home/x/pkg");
        assert_eq!(goes_to("/w/pkg", "/w/pkg/pkg", "/co/pkg", "/co/pkg"), "/co/pkg");
        assert_eq!(goes_to("/w/pkg", "/w/pkg/pkg", "/w/pkg/pkg", ""), "/w/pkg");
    }

    const SNAPSHOT: &str = r##"{"parentUuid":"e1","isSidechain":false,"attachment":{"type":"prompt_snapshot","systemPrompt":["\nYou are an agent.","# Memory\n\nYou have a persistent file-based memory at `/Users/ank/.claude/projects/-Users-ank-src-app--bare/memory/`. Write to it directly."],"contextRendering":"x","cutAtBoundary":false},"type":"attachment","uuid":"p1","cwd":"/Users/ank/src/app/main","sessionId":"old-id"}"##;

    /// The moves of a fork from a worktree on one machine to an ordinary clone's on another.
    fn elsewhere() -> Vec<(String, String)> {
        let memory = recorded_memory(SNAPSHOT);
        assert_eq!(recorded_memory(r#"{"type":"user","uuid":"u1"}"#), None);
        assert_eq!(memory.as_deref(), Some("-Users-ank-src-app--bare"));
        let mut m = moves("/Users/ank/src/app/main", "/home/ank/app-wt", "/Users/ank", "/home/ank");
        m.extend(name_moves(
            memory.as_deref(),
            Path::new("/home/ank/app"),
            ("/Users/ank/src/app/main", "old-id"),
            ("/home/ank/app-wt", "new-id"),
        ));
        m
    }

    #[test]
    fn the_names_claude_makes_of_a_directory_move_with_it() {
        let m = elsewhere();
        // A tool's path into the memory, and what a compaction's summary ends with.
        assert_eq!(
            rewrite("/Users/ank/.claude/projects/-Users-ank-src-app--bare/memory/a.md", &m),
            "/home/ank/.claude/projects/-home-ank-app/memory/a.md"
        );
        assert_eq!(
            rewrite(
                "read the full transcript at: /Users/ank/.claude/projects/-Users-ank-src-app-main/old-id.jsonl\n",
                &m
            ),
            "read the full transcript at: /home/ank/.claude/projects/-home-ank-app-wt/new-id.jsonl\n"
        );
        assert_eq!(
            rewrite("/Users/ank/.claude/projects/-Users-ank-src-app-main-2/x", &m),
            "/home/ank/.claude/projects/-Users-ank-src-app-main-2/x"
        );

        // From a repository's main directory to its worktree, the memory stays where it is
        // and the project's name, the same as the memory's, does not.
        let m = name_moves(Some("-w-app"), Path::new("/w/app"), ("/w/app", "old"), ("/w/app-wt", "new"));
        assert_eq!(
            rewrite("/c/projects/-w-app/memory/a.md /c/projects/-w-app/old/tasks", &m),
            "/c/projects/-w-app/memory/a.md /c/projects/-w-app-wt/old/tasks"
        );
    }

    #[test]
    fn a_line_moves_string_by_string_and_thinking_stays_whole() {
        let m = elsewhere();
        let mut to = Relocation::new(m.clone());
        let thinking = r#"{"parentUuid":"p1","message":{"role":"assistant","content":[{"type":"thinking","thinking":"I'm checking /Users/ank/src/app/main first.","signature":"CAQS/Users/ank/src/app/main=="}]},"type":"assistant","uuid":"a1"}"#;
        assert_eq!(to.line(thinking).as_deref(), Some(thinking), "not a byte of it");
        let call: Value = serde_json::from_str(
            &to.line(r#"{"parentUuid":"a1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cat /Users/ank/src/app/main/note.txt"}}]},"type":"assistant","uuid":"a2","cwd":"/Users/ank/src/app/main","sessionId":"old-id"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(call["message"]["content"][0]["input"]["command"], "cat /home/ank/app-wt/note.txt");
        assert_eq!((call["cwd"].as_str(), call["sessionId"].as_str()), (Some("/home/ank/app-wt"), Some("old-id")));
        let image = r#"{"type":"user","uuid":"u2","message":{"content":[{"type":"image","source":{"type":"base64","data":"/Users/ank/src"}}]}}"#;
        assert_eq!(to.line(image).as_deref(), Some(image));
    }

    #[test]
    fn the_old_prompt_and_environment_stay_behind_and_their_children_keep_the_chain() {
        let m = elsewhere();
        let environment = r#"{"parentUuid":"u1","attachment":{"type":"environment","snapshot":{"workingDirectory":"/Users/ank/src/app/main","platform":"darwin"}},"type":"attachment","uuid":"e1"}"#;
        let line = |uuid: &str, parent: &str| format!(r#"{{"parentUuid":"{parent}","type":"user","uuid":"{uuid}"}}"#);
        // u3 comes after a rewind to the prompt recorded before u2: not a child of u2.
        let lines = [line("u1", "u0"), environment.into(), SNAPSHOT.into(), line("u2", "p1"), line("u3", "p1")];
        let mut to = Relocation::new(m.clone());
        let kept: Vec<Value> =
            lines.iter().filter_map(|l| to.line(l)).map(|l| serde_json::from_str(&l).unwrap()).collect();
        let chain: Vec<_> =
            kept.iter().map(|v| (v["uuid"].as_str().unwrap(), v["parentUuid"].as_str().unwrap())).collect();
        assert_eq!(chain, [("u1", "u0"), ("u2", "u1"), ("u3", "u1")]);
    }

    fn place(machine: &str, session: &str, cwd: &str, home: &str, project: &str) -> Place {
        let s = str::to_string;
        let (machine, session, cwd) = (s(machine), s(session), s(cwd));
        Place { machine, session, cwd, home: s(home), project: s(project), ..Default::default() }
    }

    /// Pushed one at a time, with the project the recorded prompt names known beforehand and not: only
    /// what comes before the prompt's own line can keep the old name.
    #[test]
    fn a_conversation_is_written_at_another_place_line_by_line() {
        let to = place("b", "new", "/home/ank/app-wt", "/home/ank", "/home/ank/app");
        let from = |project| place("a", "old-id", "/Users/ank/src/app/main", "/Users/ank", project);
        let memory = "/Users/ank/.claude/projects/-Users-ank-src-app--bare/memory/a.md";
        let line = |uuid: &str, parent: &str| {
            format!(
                r#"{{"parentUuid":"{parent}","type":"user","uuid":"{uuid}","message":{{"content":"see {memory}"}}}}"#
            )
        };
        let lines = [line("u1", "gone"), SNAPSHOT.to_string(), line("u2", "p1"), line("u2", "p1")];
        for (project, first) in [("-Users-ank-src-app--bare", "-home-ank-app"), ("", "-Users-ank-src-app--bare")] {
            let mut restore = Restoring::new(to.clone());
            restore.from(&from(project));
            let out: Vec<Value> =
                lines.iter().filter_map(|l| restore.line(l)).map(|l| serde_json::from_str(&l).unwrap()).collect();
            let said = |v: &Value| v["message"]["content"].as_str().unwrap().to_string();
            assert_eq!(out.len(), 2, "the prompt stays behind and a line comes once");
            assert!(said(&out[0]).contains(first), "{}", said(&out[0]));
            assert_eq!(said(&out[1]), "see /home/ank/.claude/projects/-home-ank-app/memory/a.md");
            assert_eq!((out[0]["parentUuid"].clone(), out[1]["parentUuid"].as_str()), (Value::Null, Some("u1")));
            assert_eq!(restore.text("/Users/ank/src/app/main/x"), "/home/ank/app-wt/x");
        }
        // Where the session ran, not a byte is changed but the session's id.
        let mut same = Restoring::new(to.clone());
        same.from(&to);
        assert!(same.line(SNAPSHOT).unwrap().contains(r#""sessionId":"new""#));
        let l = r#"{"uuid":"z","parentUuid":"p1", "sessionId":"old-id","cwd":"/home/ank/app-wt","n":1.0}"#;
        assert_eq!(same.line(l).unwrap(), l.replace("old-id", "new"));
        let spaced = r#"{"uuid":"y","parentUuid":"z","sessionId": "old-id"}"#;
        assert_eq!(serde_json::from_str::<Value>(&same.line(spaced).unwrap()).unwrap()["sessionId"], "new");
        // The same directory under another config directory, as in a sandbox, is another place.
        let boxed = |config: &str| Place { config: config.into(), ..to.clone() };
        let mut inside = Restoring::new(boxed("/box/claude"));
        inside.from(&boxed("/home/ank/.claude"));
        assert_eq!(inside.line(SNAPSHOT), None);
        assert_eq!(inside.text("/home/ank/.claude/projects/-w/x /home/ank/y"), "/box/claude/projects/-w/x /home/ank/y");
    }

    /// Two authors and a fork of theirs: each one's paths go from its own place, the notice between them
    /// stays true, and the last says where it goes on.
    #[test]
    fn a_fork_of_a_fork_moves_each_stretch_from_its_author_s_place() {
        let (a, b) = (place("a", "one", "/a/app", "/a", ""), place("b", "two", "/b/app", "/b", ""));
        let line = |uuid: &str, parent: &str, said: &str| {
            format!(r#"{{"parentUuid":"{parent}","type":"user","uuid":"{uuid}","message":{{"content":"{said}"}}}}"#)
        };
        let mut second = Restoring::new(b.clone());
        second.from(&a);
        assert!(second.line(&line("u1", "", "in /a/app")).unwrap().contains("in /b/app"));
        let told = second.notice(&mut || "n1".into(), "2026-12-25T00:00:00Z", "from /a/app to /b/app").remove(0);
        let mut third = Restoring::new(place("c", "three", "/c/app", "/c", ""));
        third.from(&a);
        assert!(third.line(&line("u1", "", "in /a/app, not /b/app")).unwrap().contains("in /c/app, not /b/app"));
        third.from(&b);
        let kept: Value = serde_json::from_str(&third.line(&told).unwrap()).unwrap();
        assert_eq!(notice(kept["message"]["content"].as_str().unwrap()), Some("from /a/app to /b/app"));
        assert_eq!((kept["cwd"].as_str(), kept["sessionId"].as_str()), (Some("/c/app"), Some("three")));
        assert!(third.line(&line("u2", "n1", "in /b/app")).unwrap().contains("in /c/app"));
        let last = third.notice(&mut || "n2".into(), "2026-12-25T00:00:01Z", "on");
        let last: Value = serde_json::from_str(&last[0]).unwrap();
        assert_eq!((last["parentUuid"].as_str(), third.last()), (Some("u2"), Some("n2")));
    }

    /// Two calls at once, one of them answered when it was cut.
    #[test]
    fn a_call_the_fork_is_cut_off_from_gets_a_result_that_says_so() {
        let mut fork = Restoring::new(place("here", "new", "/w", "/h", ""));
        let block = |id: &str, parent: &str, kind: &str, block: Value| {
            json!({"type": kind, "uuid": id, "parentUuid": parent, "message": {"content": [block]}}).to_string()
        };
        let call = |id: &str| json!({"type": "tool_use", "id": id, "name": "Bash", "input": {}});
        fork.line(&block("c1", "", "assistant", call("t1"))).unwrap();
        fork.line(&block("c2", "c1", "assistant", call("t2"))).unwrap();
        fork.line(&block("r2", "c2", "user", json!({"type": "tool_result", "tool_use_id": "t2"}))).unwrap();
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("n{n}")
        };
        let end = fork.notice(&mut ids, "2026-12-25T00:00:00Z", "on");
        let end: Vec<Value> = end.iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(end.len(), 2);
        let result = &end[0]["message"]["content"][0];
        assert_eq!((result["tool_use_id"].as_str(), end[0]["parentUuid"].as_str()), (Some("t1"), Some("c1")));
        assert!(result["content"].as_str().unwrap().contains("outcome is unknown") && end[0]["isMeta"].is_null());
        assert_eq!((end[1]["parentUuid"].as_str(), fork.last()), (Some("n1"), Some("n2")));
    }

    #[test]
    fn a_transcript_is_written_whole_from_the_hubs_lines() {
        let line = |v: Value| v.to_string();
        let lines = [
            line(serde_json::json!({"type": "user", "uuid": "a", "parentUuid": null})),
            // An attachment the hub never had sits between "a" and "b".
            line(serde_json::json!({"type": "assistant", "uuid": "b", "parentUuid": "gone"})),
            line(serde_json::json!({"type": "user", "uuid": "s", "parentUuid": "b", "isSidechain": true})),
            line(serde_json::json!({"type": "user", "uuid": "c", "parentUuid": "b"})),
            line(serde_json::json!({"type": "user", "uuid": "c", "parentUuid": "b"})),
            "not json".to_string(),
        ];
        let mut chain = Chain::default();
        let out: Vec<Value> =
            lines.iter().filter_map(|l| chain.line(l)).map(|l| serde_json::from_str(&l).unwrap()).collect();
        let chain: Vec<(&str, Option<&str>)> =
            out.iter().map(|v| (v["uuid"].as_str().unwrap(), v["parentUuid"].as_str())).collect();
        assert_eq!(chain, [("a", None), ("b", Some("a")), ("c", Some("b"))]);
        // A line whose parent is there is written as it was read.
        assert_eq!(Chain::default().line(&lines[0]).as_ref(), Some(&lines[0]));
    }
}
