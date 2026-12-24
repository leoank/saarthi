//! Writing a conversation of Claude Code's at a place, line by line (ADR-0096, ADR-0099,
//! [[EXP-20261224-g67txn]]): the paths moved with the names claude makes of them, thinking and encoded
//! data as they were, the recorded prompt and environment left behind, and the chain of parents whole.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::Value;

use super::records::project_name;
use crate::{Place, Restore};

/// The paths to move: each `(from, to)` with both set and different. A directory's second
/// spelling through a symlink (macOS's `/private/var` and `/var`) is moved too.
pub fn moves(from_cwd: &str, to_cwd: &str, from_home: &str, to_home: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |from: &str, to: &str| {
        let (from, to) = (from.trim_end_matches('/'), to.trim_end_matches('/'));
        if !from.is_empty() && !to.is_empty() && from != to && !out.iter().any(|(f, _): &(String, String)| f == from) {
            out.push((from.to_string(), to.to_string()));
        }
    };
    add(from_cwd, to_cwd);
    if let Some(short) = from_cwd.strip_prefix("/private") {
        add(short, to_cwd);
    }
    add(from_home, to_home);
    out
}

/// The names claude makes of a directory under `projects/`, moved with it: the memory's
/// (`from_memory`, as the old lines name it, to that of `to_root`), the old transcript's, which
/// a compaction's summary sends the model to and whose lines the fork's own holds, and the
/// project's. `from` and `to` are each a directory and a session id.
pub fn name_moves(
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

/// The project whose memory a conversation's recorded system prompt names, as claude encodes
/// it: what stands between `/projects/` and `/memory` there.
pub fn recorded_memory(lines: &[String]) -> Option<String> {
    lines.iter().filter(|l| l.contains("\"prompt_snapshot\"")).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        v["attachment"]["systemPrompt"].as_array()?.iter().filter_map(Value::as_str).find_map(|text| {
            text.split("/projects/").skip(1).find_map(|rest| {
                let (name, after) = rest.split_once('/')?;
                (after.starts_with("memory") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
                    .then(|| name.to_string())
            })
        })
    })
}

/// `text` with every path of `moves` replaced where it stands as a whole path: followed by
/// `/`, the end, or a character a path does not go on with (a quote, a space, a colon). In one
/// pass, the longest path that stands at a place winning, so what was moved is not moved again.
pub fn rewrite(text: &str, moves: &[(String, String)]) -> String {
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
        if text[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.')) {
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
pub struct Relocation<'a> {
    moves: Cow<'a, [(String, String)]>,
    /// The lines left behind and the parent of each, which their children take.
    left: HashMap<String, Value>,
}

impl<'a> Relocation<'a> {
    pub fn new(moves: &'a [(String, String)]) -> Self {
        Self { moves: moves.into(), left: HashMap::new() }
    }

    /// The line as the new place has it: the paths moved in each of its strings, thinking and
    /// encoded data as they were. `None` for claude's record of the system prompt, which a
    /// resume would replay with the old project's memory directory, and of the environment,
    /// which names the old machine: claude writes both anew where they are missing.
    pub fn line(&mut self, line: &str) -> Option<String> {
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
        changed |= move_strings(&mut v, &self.moves);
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

/// The chain a transcript is written with ([`Restore`]): subagents' lines and repeats left out, and a
/// line whose parent is not there chained to the one before it, as claude follows each line's
/// `parentUuid` back from the last.
#[derive(Default)]
pub struct Chain {
    seen: HashSet<String>,
    last: Option<String>,
}

impl Chain {
    pub fn line(&mut self, raw: &str) -> Option<String> {
        let mut v: Value = serde_json::from_str(raw).ok()?;
        if v["isSidechain"].as_bool() == Some(true) {
            return None;
        }
        let uuid = v["uuid"].as_str()?.to_string();
        if !self.seen.insert(uuid.clone()) {
            return None;
        }
        let lost = v["parentUuid"].as_str().is_some_and(|p| !self.seen.contains(p));
        let before = self.last.replace(uuid);
        if !lost {
            return Some(raw.to_string());
        }
        v["parentUuid"] = before.map_or(Value::Null, Value::String);
        Some(v.to_string())
    }
}

/// A restore at `to`, from one place after another.
pub(super) struct Restoring {
    to: Place,
    from: Place,
    chain: Chain,
    /// `None` while the records are where they were written, whose lines go as they are.
    moving: Option<Relocation<'static>>,
}

impl Restoring {
    pub(super) fn new(to: Place) -> Self {
        Self { from: to.clone(), to, chain: Chain::default(), moving: None }
    }

    fn moves(&self, project: &str) -> Vec<(String, String)> {
        let (from, to) = (&self.from, &self.to);
        let mut all = moves(&from.cwd, &to.cwd, &from.home, &to.home);
        all.extend(name_moves(
            (!project.is_empty()).then_some(project),
            std::path::Path::new(if to.project.is_empty() { &to.cwd } else { &to.project }),
            (&from.cwd, &from.session),
            (&to.cwd, &to.session),
        ));
        all
    }
}

impl Restore for Restoring {
    fn from(&mut self, from: &Place) {
        self.from = from.clone();
        let place = |p: &Place| (p.machine.clone(), p.cwd.clone(), p.home.clone());
        self.moving = (place(from) != place(&self.to))
            .then(|| Relocation { moves: self.moves(&project_name(&from.project)).into(), left: HashMap::new() });
    }

    fn line(&mut self, raw: &str) -> Option<String> {
        if self.moving.is_none() {
            return self.chain.line(raw);
        }
        // Where no project was recorded, the prompt names it: from here on.
        if self.from.project.is_empty()
            && let Some(project) = recorded_memory(&[raw.to_string()])
        {
            let all = self.moves(&project);
            self.from.project = project;
            self.moving.as_mut().expect("checked above").moves = all.into();
        }
        let moved = self.moving.as_mut().expect("checked above").line(raw)?;
        self.chain.line(&moved)
    }
}
