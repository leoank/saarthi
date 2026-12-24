//! A session forked onto this node from another place (ADR-0087, ADR-0096,
//! [[EXP-20261224-g67txn]]): the hub's copy of its conversation with the old directory, the old
//! home and the names claude made of them moved to this node's, and the old project's memory
//! added to the project's memory here. Left as they were, the old paths make claude now and
//! then take the old directory for the session's own; the memory is not in the transcript, a
//! resume reads it from the project's memory directory.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use saarthi_proto::node::v1::MemoryFile;
use serde_json::Value;

use crate::sessions::project_name;

/// The most of a project's memory a fork carries.
pub const MEMORY_MAX: usize = 4 << 20;

/// The directory whose project holds the memory of a session in `cwd` ([[EXP-20261224-g67txn]]):
/// the repository's main directory, which its linked worktrees and subdirectories share, or
/// `cwd` itself outside one. What `git rev-parse` says, read from the files, as the node may
/// have no git: a worktree's `.git` file names its git directory, whose `commondir` names the
/// repository's; a submodule's has none, and it is a repository of its own.
pub fn memory_root(cwd: &Path) -> PathBuf {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let Some(top) = cwd.ancestors().find(|a| a.join(".git").exists()) else {
        return cwd;
    };
    let common = || {
        let link = std::fs::read_to_string(top.join(".git")).ok()?;
        let git_dir = top.join(link.strip_prefix("gitdir:")?.trim());
        let common = std::fs::read_to_string(git_dir.join("commondir")).ok()?;
        git_dir.join(common.trim()).canonicalize().ok()
    };
    match common() {
        Some(dir) if dir.ends_with(".git") => dir.parent().unwrap_or(&dir).to_path_buf(),
        Some(dir) => dir,
        None => top.to_path_buf(),
    }
}

/// Where claude, with its config in `claude_dir`, keeps the memory of a session in `cwd`.
pub fn memory_dir(claude_dir: &Path, cwd: &Path) -> PathBuf {
    let project = project_name(&memory_root(cwd).to_string_lossy());
    claude_dir.join("projects").join(project).join("memory")
}

/// The directory a conversation belongs to: the one claude made `project` of, the name of the
/// directory its transcript is in. A `cd` changes the session's directory and not that, so it is
/// looked for in the lines; the first of them when none has that name.
pub fn own_dir<T: AsRef<str>>(lines: impl IntoIterator<Item = T>, project: &str) -> Option<String> {
    let mut first = None;
    for line in lines {
        let line = line.as_ref();
        let cwd = || serde_json::from_str::<Value>(line).ok()?["cwd"].as_str().map(str::to_string);
        let Some(cwd) = line.contains("\"cwd\"").then(cwd).flatten() else { continue };
        if project.is_empty() || project_name(&cwd) == project {
            return Some(cwd);
        }
        first.get_or_insert(cwd);
    }
    first
}

/// Where the session's own directory `from` goes when it is forked into `to`: there, or, when the
/// session was last in a directory `now` below its own and `to` is that same directory (which
/// clients offer first) or its like in another checkout, to the one `to` is below. A `to` that only
/// ends in the same name is no such thing: `/w/pkg/pkg` forked into `~/pkg`.
pub fn goes_to<'a>(from: &str, now: &str, to: &'a Path) -> &'a Path {
    let Ok(below) = Path::new(now).strip_prefix(from) else { return to };
    let checkout = |dir: &Path| dir.join(".git").exists();
    match to.ancestors().nth(below.components().count()) {
        Some(above) if to == Path::new(now) || (to.ends_with(below) && checkout(above) && !checkout(to)) => above,
        _ => to,
    }
}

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
    // Not of one that stays: the short spelling stands inside the long one, which is not moved.
    if let Some(short) = from_cwd.strip_prefix("/private").filter(|_| from_cwd != to_cwd) {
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
/// `/`, the end, or a character a path does not go on with (a quote, a space, a full stop). In one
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
pub struct Relocation<'a> {
    moves: &'a [(String, String)],
    /// The lines left behind and the parent of each, which their children take.
    left: HashMap<String, Value>,
}

impl<'a> Relocation<'a> {
    pub fn new(moves: &'a [(String, String)]) -> Self {
        Self { moves, left: HashMap::new() }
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
        changed |= move_strings(&mut v, self.moves);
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

/// A project's memory directory for files a fork carries: regular files, directly in it or
/// one level down, at most [`MEMORY_MAX`] in all.
pub fn read_memory(dir: &Path) -> Vec<MemoryFile> {
    let mut out = Vec::new();
    let mut total = 0;
    let mut visit = |path: &Path, name: String| {
        let Ok(meta) = std::fs::symlink_metadata(path) else { return };
        if !meta.is_file() || total + meta.len() as usize > MEMORY_MAX {
            return;
        }
        if let Ok(content) = std::fs::read(path) {
            total += content.len();
            out.push(MemoryFile { name, content });
        }
    };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            let Ok(inner) = std::fs::read_dir(&path) else { continue };
            let mut inner: Vec<_> = inner.flatten().collect();
            inner.sort_by_key(|e| e.file_name());
            for i in inner {
                visit(&i.path(), format!("{name}/{}", i.file_name().to_string_lossy()));
            }
        } else {
            visit(&path, name);
        }
    }
    out
}

/// Adds `files` to the memory directory `dir`, their paths moved: a file already there is
/// kept, but for the index `MEMORY.md`, which gains the lines it lacks. Names that would leave
/// the directory are skipped. Returns how many files were written or added to.
pub fn add_memory(dir: &Path, files: &[MemoryFile], moves: &[(String, String)]) -> std::io::Result<usize> {
    // The same memory, as between two worktrees of a repository: its index would gain its own
    // lines again, their paths moved.
    if files.iter().all(|f| std::fs::read(dir.join(&f.name)).is_ok_and(|here| here == f.content)) {
        return Ok(0);
    }
    let mut written = 0;
    for f in files {
        let parts: Vec<&str> = f.name.split('/').collect();
        if parts.is_empty() || parts.len() > 2 || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
            continue;
        }
        let path = dir.join(&f.name);
        let content = rewrite(&String::from_utf8_lossy(&f.content), moves);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::read_to_string(&path) {
            Err(_) => {
                std::fs::write(&path, content)?;
                written += 1;
            }
            Ok(here) if f.name == "MEMORY.md" => {
                let lacking: Vec<&str> =
                    content.lines().filter(|l| !l.trim().is_empty() && !here.lines().any(|h| h == *l)).collect();
                if !lacking.is_empty() {
                    let mut merged = here.clone();
                    if !merged.is_empty() && !merged.ends_with('\n') {
                        merged.push('\n');
                    }
                    for l in lacking {
                        merged.push_str(l);
                        merged.push('\n');
                    }
                    std::fs::write(&path, merged)?;
                    written += 1;
                }
            }
            Ok(_) => {}
        }
    }
    Ok(written)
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
    fn a_conversation_belongs_where_its_transcript_is() {
        let line = |cwd: &str| format!(r#"{{"type":"user","cwd":"{cwd}"}}"#);
        let lines = [r#"{"type":"mode"}"#.to_string(), line("/w/app"), line("/w/app/src"), line("/w/app-wt")];
        assert_eq!(own_dir(&lines, "-w-app").as_deref(), Some("/w/app"));
        // claude took the session to a worktree, and its transcript with it
        assert_eq!(own_dir(&lines, "-w-app-wt").as_deref(), Some("/w/app-wt"));
        // an older hub names none; a name claude shortened is no directory's
        assert_eq!(own_dir(&lines, "").as_deref(), Some("/w/app"));
        assert_eq!(own_dir(&lines, "-w-ap-x1y2").as_deref(), Some("/w/app"));
        assert_eq!(own_dir(&lines[..1], "-w-app"), None);

        let to = |from: &str, now: &str, to: &str| goes_to(from, now, Path::new(to)).to_string_lossy().into_owned();
        assert_eq!(to("/w/app", "/w/app", "/v/new"), "/v/new");
        assert_eq!(to("/w/app", "/w/app/crates/node", "/v/new"), "/v/new");
        assert_eq!(to("/w/app", "/w/app/crates/node", "/w/app/crates/node"), "/w/app");
        assert_eq!(to("/w/app", "/elsewhere", "/elsewhere"), "/elsewhere");

        // Of the same name below: another checkout's, or just a name.
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p).to_string_lossy().into_owned();
        std::fs::create_dir_all(at("co/.git")).unwrap();
        std::fs::create_dir_all(at("co/pkg")).unwrap();
        std::fs::create_dir_all(at("home/pkg")).unwrap();
        assert_eq!(to("/w/pkg", "/w/pkg/pkg", &at("co/pkg")), at("co"));
        assert_eq!(to("/w/pkg", "/w/pkg/pkg", &at("home/pkg")), at("home/pkg"));
        assert_eq!(to("/w/pkg", "/w/pkg/pkg", "/w/pkg/pkg"), "/w/pkg");
        std::fs::create_dir_all(at("co/pkg/.git")).unwrap();
        assert_eq!(to("/w/pkg", "/w/pkg/pkg", &at("co/pkg")), at("co/pkg"), "a checkout of its own");
    }

    /// The kinds of directory of [[RUN-20261224-ggvwh8]], as git lays them out, and the
    /// directory claude 2.1.354 kept the memory of a session in each under.
    #[test]
    fn the_memory_is_the_repository_s() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let worktree = |at: &str, git: &str| {
            let git_dir = format!("{git}/worktrees/{}", at.rsplit('/').next().unwrap());
            file(&format!("{at}/.git"), &format!("gitdir: {}\n", root.join(&git_dir).display()));
            file(&format!("{git_dir}/commondir"), "../..\n");
        };
        worktree("bare/main", "bare/.bare");
        worktree("named-wt", "named.git");
        file("plain/.git/HEAD", "ref: refs/heads/main\n");
        worktree("plain-wt", "plain/.git");
        file("super/.git/modules/mod/HEAD", "ref: refs/heads/main\n");
        file("super/mod/.git", "gitdir: ../.git/modules/mod\n");
        for d in ["named-wt/sub/deep", "plain/sub/deep", "none/inner"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::os::unix::fs::symlink(root.join("plain"), root.join("linked")).unwrap();
        for (cwd, memory) in [
            ("bare/main", "bare/.bare"),
            ("plain-wt", "plain"),
            ("plain/sub/deep", "plain"),
            ("none/inner", "none/inner"),
            ("named-wt/sub/deep", "named.git"),
            ("super/mod", "super/mod"),
            ("linked", "plain"),
        ] {
            assert_eq!(memory_root(&root.join(cwd)), root.join(memory), "{cwd}");
        }
        assert_eq!(memory_dir(Path::new("/c"), Path::new("/gone/a.b")), Path::new("/c/projects/-gone-a-b/memory"));
    }

    const SNAPSHOT: &str = r##"{"parentUuid":"e1","isSidechain":false,"attachment":{"type":"prompt_snapshot","systemPrompt":["\nYou are an agent.","# Memory\n\nYou have a persistent file-based memory at `/Users/ank/.claude/projects/-Users-ank-src-app--bare/memory/`. Write to it directly."],"contextRendering":"x","cutAtBoundary":false},"type":"attachment","uuid":"p1","cwd":"/Users/ank/src/app/main","sessionId":"old-id"}"##;

    /// The moves of a fork from a worktree on one machine to an ordinary clone's on another.
    fn elsewhere() -> Vec<(String, String)> {
        let memory = recorded_memory(&[r#"{"type":"user","uuid":"u1"}"#.into(), SNAPSHOT.into()]);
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
        let mut to = Relocation::new(&m);
        let thinking = r#"{"parentUuid":"p1","message":{"role":"assistant","content":[{"type":"thinking","thinking":"I'm checking /Users/ank/src/app/main first.","signature":"CAQS/Users/ank/src/app/main=="}]},"type":"assistant","uuid":"a1"}"#;
        assert_eq!(to.line(thinking).as_deref(), Some(thinking), "not a byte of it");
        let call: Value = serde_json::from_str(
            &to.line(r#"{"parentUuid":"a1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cat /Users/ank/src/app/main/note.txt"}}]},"type":"assistant","uuid":"a2","cwd":"/Users/ank/src/app/main","sessionId":"old-id"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(call["message"]["content"][0]["input"]["command"], "cat /home/ank/app-wt/note.txt");
        assert_eq!(
            (call["cwd"].as_str(), call["sessionId"].as_str()),
            (Some("/home/ank/app-wt"), Some("old-id")),
            "its lineage is read from the old id"
        );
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
        let mut to = Relocation::new(&m);
        let kept: Vec<Value> =
            lines.iter().filter_map(|l| to.line(l)).map(|l| serde_json::from_str(&l).unwrap()).collect();
        let chain: Vec<_> =
            kept.iter().map(|v| (v["uuid"].as_str().unwrap(), v["parentUuid"].as_str().unwrap())).collect();
        assert_eq!(chain, [("u1", "u0"), ("u2", "u1"), ("u3", "u1")]);
    }

    #[test]
    fn a_memory_that_is_the_same_gains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("MEMORY.md"), "- see /w/app/notes\n").unwrap();
        let files = read_memory(dir.path());
        assert_eq!(add_memory(dir.path(), &files, &moves("/w/app", "/w/app-wt", "", "")).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(dir.path().join("MEMORY.md")).unwrap(), "- see /w/app/notes\n");
    }

    #[test]
    fn memory_is_added_without_overwriting_and_the_index_gains_its_lines() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("MEMORY.md"), "- [Codeword](codeword.md)\n- [Paths](paths.md)\n").unwrap();
        std::fs::write(src.path().join("codeword.md"), "LANTERN\n").unwrap();
        std::fs::write(src.path().join("paths.md"), "see /Users/ank/workspace/app/notes\n").unwrap();
        std::fs::create_dir(src.path().join("deep")).unwrap();
        std::fs::write(src.path().join("deep/one.md"), "one\n").unwrap();
        let files = read_memory(src.path());
        assert_eq!(
            files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["MEMORY.md", "codeword.md", "deep/one.md", "paths.md"]
        );

        let dst = tempfile::tempdir().unwrap();
        std::fs::write(dst.path().join("MEMORY.md"), "- [Codeword](codeword.md)\n- [Own](own.md)\n").unwrap();
        std::fs::write(dst.path().join("codeword.md"), "BEACON\n").unwrap();
        let m = moves("/Users/ank/workspace/app", "/home/ank/app", "", "");
        let mut evil = files.clone();
        evil.push(MemoryFile { name: "../escape.md".into(), content: b"x".to_vec() });
        assert_eq!(add_memory(dst.path(), &evil, &m).unwrap(), 3);
        let read = |n: &str| std::fs::read_to_string(dst.path().join(n)).unwrap();
        assert_eq!(read("codeword.md"), "BEACON\n", "kept");
        assert_eq!(read("MEMORY.md"), "- [Codeword](codeword.md)\n- [Own](own.md)\n- [Paths](paths.md)\n");
        assert_eq!(read("paths.md"), "see /home/ank/app/notes\n");
        assert_eq!(read("deep/one.md"), "one\n");
        assert!(!dst.path().parent().unwrap().join("escape.md").exists());
    }
}
