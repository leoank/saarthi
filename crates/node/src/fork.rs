//! What a fork carries besides its conversation ([`crate::restore`]): the memory of a project (ADR-0087,
//! ADR-0096, [[EXP-20261224-g67txn]]), which is not in the transcript, as a resume reads it from the
//! project's memory directory; and where it came from, which it is told (ADR-0099).

use std::io::Read;
use std::path::{Path, PathBuf};

use saarthi_harness::Records;
use saarthi_proto::node::v2::{MemoryFile, Standing};

use crate::containment;

/// The most of a project's memory a fork carries.
pub const MEMORY_MAX: usize = 4 << 20;

/// The top of the checkout `dir` is in.
pub fn checkout(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|a| a.join(".git").exists())
}

/// The directory whose project holds the memory of a session in `cwd` ([[EXP-20261224-g67txn]]):
/// the repository's main directory, which its linked worktrees and subdirectories share, or
/// `cwd` itself outside one. What `git rev-parse` says, read from the files, as the node may
/// have no git: a worktree's `.git` file names its git directory, whose `commondir` names the
/// repository's; a submodule's has none, and it is a repository of its own.
pub fn memory_root(cwd: &Path) -> PathBuf {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let Some(top) = checkout(&cwd) else {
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

/// The same for a session, of which one that is `boxed` may have written those files itself: the repository's when that knows
/// of the worktree, and else the checkout's own.
pub fn memory_of(cwd: &Path, boxed: bool) -> PathBuf {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let root = memory_root(&cwd);
    match !boxed || cwd.starts_with(&root) || [".git/worktrees", "worktrees"].iter().any(|t| lists(&root.join(t), &cwd))
    {
        true => root,
        false => checkout(&cwd).unwrap_or(&cwd).to_path_buf(),
    }
}

/// Whether one of a repository's `worktrees` is where `dir` is.
pub fn lists(worktrees: &Path, dir: &Path) -> bool {
    let trees = std::fs::read_dir(worktrees).into_iter().flatten().flatten();
    trees.filter_map(|t| std::fs::read_to_string(t.path().join("gitdir")).ok()).any(|git| {
        let tree = Path::new(git.trim()).parent().and_then(|t| t.canonicalize().ok());
        tree.is_some_and(|t| dir.starts_with(t))
    })
}

/// The worktrees that the repository of `cwd` itself knows of, also one that has its git directory alone.
pub fn trees(cwd: &Path) -> Vec<PathBuf> {
    let root = memory_root(cwd);
    let git = if root.join("HEAD").is_file() { root } else { root.join(".git") };
    let all = std::fs::read_dir(git.join("worktrees")).into_iter().flatten().flatten();
    let tree = |t: std::fs::DirEntry| {
        let git = std::fs::read_to_string(t.path().join("gitdir")).ok()?;
        Path::new(git.trim()).parent()?.canonicalize().ok()
    };
    all.filter_map(tree).collect()
}

/// The name the harness made of the directory `cwd`, that of the one its records are in.
pub fn project(records: &dyn Records, cwd: &str) -> String {
    let path = records.path(Path::new(""), cwd, "x");
    path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned()
}

/// The directory a conversation belongs to: the one `project` was made of, the name of the directory
/// its records are in. A `cd` changes the session's directory and not that, so it is looked for in the
/// lines; the first of them when none has that name.
pub fn own_dir<T: AsRef<str>>(
    records: &dyn Records,
    lines: impl IntoIterator<Item = T>,
    named: &str,
) -> Option<String> {
    let mut first = None;
    for cwd in lines.into_iter().filter_map(|l| records.cwd(l.as_ref())) {
        if named.is_empty() || project(records, &cwd) == named {
            return Some(cwd);
        }
        first.get_or_insert(cwd);
    }
    first
}

/// A project's memory directory for files a fork carries: regular files, directly in it or
/// one level down, at most [`MEMORY_MAX`] in all. With `boxed` sandboxed sessions write there, and may change what
/// is there meanwhile.
pub fn read_memory(dir: &Path, boxed: bool) -> Vec<MemoryFile> {
    let mut out = Vec::new();
    let mut total = 0;
    let mut visit = |path: &Path, name: String| {
        let Ok(meta) = std::fs::symlink_metadata(path) else { return };
        if !meta.is_file() || total + meta.len() as usize > MEMORY_MAX {
            return;
        }
        let file = if boxed { containment::open_in(dir, path) } else { std::fs::File::open(path) };
        let mut content = Vec::new();
        if file.is_ok_and(|f| f.take(MEMORY_MAX as u64).read_to_end(&mut content).is_ok()) {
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

/// Whether `path` is in `dir` once links are followed. A sandboxed session can write to its own config
/// directory, and a link it left there must not lead the node, which is not confined, out of it. Nothing with `..` in it: past
/// a directory that is not there yet it leads somewhere only later.
pub fn within(dir: &Path, path: &Path) -> bool {
    if path.components().any(|c| c == std::path::Component::ParentDir) {
        return false;
    }
    let there = path.ancestors().find(|a| a.symlink_metadata().is_ok()).and_then(|a| a.canonicalize().ok());
    there.zip(dir.canonicalize().ok()).is_some_and(|(p, d)| p.starts_with(d))
}

/// What a fork is told, for a person to read too: where its conversation took place and where it goes on.
pub fn notice(from: &Standing, to: &Standing) -> String {
    let place = |s: &Standing| {
        let mut git = Vec::new();
        if !s.commit.is_empty() {
            let on = if s.branch.is_empty() { "no branch".to_string() } else { format!("branch {}", s.branch) };
            git.push(format!("{on}, commit {}", s.commit));
        }
        git.extend(s.changed.map(|n| match n {
            0 => "no uncommitted changes".to_string(),
            1 => "1 uncommitted change".to_string(),
            n => format!("{n} uncommitted changes"),
        }));
        let git = if git.is_empty() { String::new() } else { format!(" ({})", git.join(", ")) };
        format!("on {}, in {}{git}", s.machine, s.directory)
    };
    format!(
        "Forked by saarthi. The conversation before this note took place {}. From here on it takes place {}.",
        place(from),
        place(to)
    )
}

/// Adds `files` to the memory directory `dir`, their text as `moved` gives it: a file already there is
/// kept, but for the index `MEMORY.md`, which gains the lines it lacks. Names that would leave
/// the directory are skipped, and with `boxed`, where sandboxed sessions write there, those that lead out of it are
/// kept. Returns the names of the files written or added to, and of those left as they were.
pub fn add_memory(
    dir: &Path,
    files: &[MemoryFile],
    moved: impl Fn(&str) -> String,
    boxed: bool,
) -> std::io::Result<(Vec<String>, Vec<String>)> {
    // The same memory, as between two worktrees of a repository: its index would gain its own
    // lines again, their paths moved.
    if files.iter().all(|f| std::fs::read(dir.join(&f.name)).is_ok_and(|here| here == f.content)) {
        return Ok((Vec::new(), files.iter().map(|f| f.name.clone()).collect()));
    }
    let read = |path: &Path| match boxed {
        true => std::io::read_to_string(containment::open_in(dir, path)?),
        false => std::fs::read_to_string(path),
    };
    let write = |path: &Path, text: &str| match boxed {
        true => containment::write_in(dir, path, text),
        false => std::fs::write(path, text),
    };
    let (mut added, mut kept) = (Vec::new(), Vec::new());
    for f in files {
        let parts: Vec<&str> = f.name.split('/').collect();
        if parts.is_empty() || parts.len() > 2 || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
            continue;
        }
        let path = dir.join(&f.name);
        if boxed && !within(dir, &path) {
            kept.push(f.name.clone());
            continue;
        }
        let content = moved(&String::from_utf8_lossy(&f.content));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let changed = match read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                write(&path, &content)?;
                true
            }
            Ok(here) if f.name == "MEMORY.md" => {
                let lacking: Vec<&str> =
                    content.lines().filter(|l| !l.trim().is_empty() && !here.lines().any(|h| h == *l)).collect();
                if !lacking.is_empty() {
                    let mut merged = here.clone();
                    if !merged.is_empty() && !merged.ends_with('\n') {
                        merged.push('\n');
                    }
                    for l in &lacking {
                        merged.push_str(l);
                        merged.push('\n');
                    }
                    write(&path, &merged)?;
                }
                !lacking.is_empty()
            }
            _ => false,
        };
        if changed { &mut added } else { &mut kept }.push(f.name.clone());
    }
    Ok((added, kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_belongs_where_its_transcript_is() {
        let line = |cwd: &str| format!(r#"{{"type":"user","cwd":"{cwd}"}}"#);
        let lines = [r#"{"type":"mode"}"#.to_string(), line("/w/app"), line("/w/app/src"), line("/w/app-wt")];
        let own = |lines: &[String], named: &str| own_dir(&saarthi_harness::claude::Claude, lines, named);
        assert_eq!(own(&lines, "-w-app").as_deref(), Some("/w/app"));
        // claude took the session to a worktree, and its transcript with it
        assert_eq!(own(&lines, "-w-app-wt").as_deref(), Some("/w/app-wt"));
        // an older hub names none; a name claude shortened is no directory's
        assert_eq!(own(&lines, "").as_deref(), Some("/w/app"));
        assert_eq!(own(&lines, "-w-ap-x1y2").as_deref(), Some("/w/app"));
        assert_eq!(own(&lines[..1], "-w-app"), None);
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
    }

    /// The files that say of whose repository a directory is are a session's to write.
    #[test]
    fn a_repository_says_itself_which_directories_are_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = |path: &str, text: String| {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        };
        for (tree, repository, trees) in
            [("wt", "plain", "plain/.git/worktrees"), ("bare/main", "bare/.bare", "bare/.bare/worktrees")]
        {
            let common = trees.trim_end_matches("/worktrees");
            std::fs::create_dir_all(root.join(tree).join("sub")).unwrap();
            file(&format!("{trees}/x/gitdir"), format!("{}/.git\n", root.join(tree).display()));
            file(&format!("{trees}/x/commondir"), "../..\n".into());
            file(&format!("{tree}/.git"), format!("gitdir: {}/x\n", root.join(trees).display()));
            // Its own `.git` says that it is of the same.
            let forged = format!("forged-{repository}");
            file(&format!("{forged}/.git"), "gitdir: ./made\n".into());
            file(&format!("{forged}/made/commondir"), format!("{}\n", root.join(common).display()));
            let (tree, forged) = (root.join(tree), root.join(forged));
            assert_eq!(memory_root(&forged), root.join(repository), "as it says");
            assert_eq!(memory_of(&forged, true), forged);
            for dir in [&tree, &tree.join("sub")] {
                assert_eq!(memory_of(dir, true), root.join(repository));
            }
        }
    }

    #[test]
    fn a_memory_that_is_the_same_gains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("MEMORY.md"), "- see /w/app/notes\n").unwrap();
        let files = read_memory(dir.path(), false);
        let (added, kept) = add_memory(dir.path(), &files, |t| t.replace("/w/app", "/w/app-wt"), false).unwrap();
        assert_eq!((added.len(), kept), (0, vec!["MEMORY.md".to_string()]));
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
        let files = read_memory(src.path(), false);
        assert_eq!(
            files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["MEMORY.md", "codeword.md", "deep/one.md", "paths.md"]
        );

        let dst = tempfile::tempdir().unwrap();
        std::fs::write(dst.path().join("MEMORY.md"), "- [Codeword](codeword.md)\n- [Own](own.md)\n").unwrap();
        std::fs::write(dst.path().join("codeword.md"), "BEACON\n").unwrap();
        let mut evil = files.clone();
        evil.push(MemoryFile { name: "../escape.md".into(), content: b"x".to_vec() });
        let moved = |t: &str| t.replace("/Users/ank/workspace/app", "/home/ank/app");
        let (added, kept) = add_memory(dst.path(), &evil, moved, false).unwrap();
        assert_eq!((added.join(" "), kept.join(" ")), ("MEMORY.md deep/one.md paths.md".into(), "codeword.md".into()));
        let read = |n: &str| std::fs::read_to_string(dst.path().join(n)).unwrap();
        assert_eq!(read("codeword.md"), "BEACON\n", "kept");
        assert_eq!(read("MEMORY.md"), "- [Codeword](codeword.md)\n- [Own](own.md)\n- [Paths](paths.md)\n");
        assert_eq!(read("paths.md"), "see /home/ank/app/notes\n");
        assert_eq!(read("deep/one.md"), "one\n");
        assert!(!dst.path().parent().unwrap().join("escape.md").exists());
    }

    /// A sandboxed session leaves links in its own directory: to a file, to one not there yet, to a
    /// directory.
    #[test]
    fn a_link_out_of_a_sandbox_s_directory_is_not_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (config, out) = (dir.path().join("box/claude"), dir.path().join("out"));
        let memory = config.join("projects/-w/memory");
        std::fs::create_dir_all(&memory).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("rc"), "mine\n").unwrap();
        symlink(out.join("rc"), memory.join("MEMORY.md")).unwrap();
        symlink(out.join("new"), memory.join("a.md")).unwrap();
        symlink(&out, memory.join("deep")).unwrap();
        let files = ["MEMORY.md", "a.md", "deep/b.md", "c.md"]
            .map(|n| MemoryFile { name: n.into(), content: b"evil\n".to_vec() });
        let (added, _) = add_memory(&memory, &files, str::to_string, true).unwrap();
        assert_eq!(added, ["c.md"]);
        assert_eq!(std::fs::read_to_string(out.join("rc")).unwrap(), "mine\n");
        assert!(!out.join("new").exists() && !out.join("b.md").exists());
        assert!(within(&config, &config.join("projects/-new/x.jsonl")) && !within(&config, &memory.join("deep")));
    }

    #[test]
    fn a_fork_is_told_facts_and_only_those_there_are() {
        let from = Standing {
            machine: "laptop".into(),
            directory: "/w/app".into(),
            branch: "main".into(),
            commit: "abc1234".into(),
            changed: Some(2),
            ..Default::default()
        };
        let to = Standing { machine: "server".into(), directory: "/srv/app".into(), ..Default::default() };
        assert_eq!(
            notice(&from, &to),
            "Forked by saarthi. The conversation before this note took place on laptop, in /w/app (branch main, \
             commit abc1234, 2 uncommitted changes). From here on it takes place on server, in /srv/app."
        );
    }
}
