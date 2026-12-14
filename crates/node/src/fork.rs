//! A session forked onto this node from another place (ADR-0087, [[EXP-20261214-rkr5d2]]):
//! the hub's copy of its conversation with the old directory, and the old home, moved to this
//! node's in every line, and the old project's memory added to the project's memory here.
//! Left as they were, the old paths make claude now and then take the old directory for the
//! session's own, and read its memory there; the memory is not in the transcript, a resume
//! reads it from the project's memory directory.

use std::path::Path;

use saarthi_proto::node::v1::MemoryFile;

/// The most of a project's memory a fork carries.
pub const MEMORY_MAX: usize = 4 << 20;

/// The paths to move, longest first so a directory under the home moves as a whole: each
/// `(from, to)` with both set and different. A directory's second spelling through a symlink
/// (macOS's `/private/var` and `/var`) is moved too.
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
    out.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
    out
}

/// `text` with every path of `moves` replaced where it stands as a whole path: followed by
/// `/`, the end, or a character a path does not go on with (a quote, a space, a colon).
pub fn rewrite(text: &str, moves: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (from, to) in moves {
        let mut done = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(at) = rest.find(from.as_str()) {
            let after = &rest[at + from.len()..];
            let whole = after.chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.'));
            done.push_str(&rest[..at]);
            done.push_str(if whole { to } else { from });
            rest = after;
        }
        done.push_str(rest);
        out = done;
    }
    out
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
                let lacking: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty() && !here.lines().any(|h| h == *l)).collect();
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
        // a temporary directory's two spellings
        let m = moves("/private/var/folders/x/a", "/tmp/b", "", "");
        assert_eq!(rewrite("/var/folders/x/a/f /private/var/folders/x/a", &m), "/tmp/b/f /tmp/b");
        assert!(moves("/w", "/w", "", "/home/x").is_empty());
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
        assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["MEMORY.md", "codeword.md", "deep/one.md", "paths.md"]);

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
