//! The memory of a project, which a fork carries to another place (ADR-0087, ADR-0096,
//! [[EXP-20261224-g67txn]]): it is not in the transcript, a resume reads it from the project's memory
//! directory. The conversation itself is the harness's to move ([`saarthi_harness::Restore`]).

use std::path::{Path, PathBuf};

use saarthi_harness::Records;
use saarthi_proto::node::v2::MemoryFile;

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

/// Adds `files` to the memory directory `dir`, their text as `moved` gives it: a file already there is
/// kept, but for the index `MEMORY.md`, which gains the lines it lacks. Names that would leave
/// the directory are skipped. Returns how many files were written or added to.
pub fn add_memory(dir: &Path, files: &[MemoryFile], moved: impl Fn(&str) -> String) -> std::io::Result<usize> {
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
        let content = moved(&String::from_utf8_lossy(&f.content));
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

    #[test]
    fn a_memory_that_is_the_same_gains_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("MEMORY.md"), "- see /w/app/notes\n").unwrap();
        let files = read_memory(dir.path());
        assert_eq!(add_memory(dir.path(), &files, |t| t.replace("/w/app", "/w/app-wt")).unwrap(), 0);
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
        let mut evil = files.clone();
        evil.push(MemoryFile { name: "../escape.md".into(), content: b"x".to_vec() });
        assert_eq!(
            add_memory(dst.path(), &evil, |t| t.replace("/Users/ank/workspace/app", "/home/ank/app")).unwrap(),
            3
        );
        let read = |n: &str| std::fs::read_to_string(dst.path().join(n)).unwrap();
        assert_eq!(read("codeword.md"), "BEACON\n", "kept");
        assert_eq!(read("MEMORY.md"), "- [Codeword](codeword.md)\n- [Own](own.md)\n- [Paths](paths.md)\n");
        assert_eq!(read("paths.md"), "see /home/ank/app/notes\n");
        assert_eq!(read("deep/one.md"), "one\n");
        assert!(!dst.path().parent().unwrap().join("escape.md").exists());
    }
}
