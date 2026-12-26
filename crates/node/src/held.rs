//! A session of Claude Code under this machine's own login, kept from sending that login where a repository says. Started without
//! a terminal Claude Code asks nobody whether the directory is trusted, and an address or a proxy in the project's settings
//! had the credential ([[EXP-20261226-pd5shb]]). The login shell starts `saarthi-node hold <file> -- claude …`, which sees all that
//! the person set for their own programs, repeats that in the file that `--settings` names, which goes before the project's, and
//! becomes claude. The file is this user's alone, as such an address may have a password in it.
//!
//! It closes that way and no other: on the host a hook of the project's runs as the person, and can read the login itself.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use saarthi_harness::claude::held;

/// Becomes `command`, whose settings are in `file`, or says why not.
pub fn start(file: &Path, command: &[String]) -> io::Error {
    let Some((program, args)) = command.split_first() else {
        return io::Error::new(io::ErrorKind::InvalidInput, "nothing to start");
    };
    let var = |name: &str| std::env::var(name).ok();
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = PathBuf::from(var("HOME").unwrap_or_default());
    // Where Claude Code keeps what it knows, and the person's settings.
    let (state, config) = match var("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => (Path::new(&dir).join(".claude.json"), PathBuf::from(dir)),
        None => (home.join(".claude.json"), home.join(".claude")),
    };
    let read = |file: PathBuf| std::fs::read_to_string(file).unwrap_or_default();
    // A project that its person trusts may name the way, as one of a team that has a gateway of its own does.
    if !held::is_trusted(&read(state), &places(&cwd)) {
        let person = read(config.join("settings.json"));
        // Written over and not anew, so that it stays this user's alone.
        let kept = std::fs::read_to_string(file)
            .and_then(|ours| std::fs::write(file, held::keeps_its_way(&ours, &person, &var)));
        if let Err(e) = kept {
            return io::Error::new(e.kind(), format!("{}: {e}", file.display()));
        }
    }
    Command::new(program).args(args).exec()
}

/// The directories whose trust is `cwd`'s, as Claude Code has it: its own, its repository's, and of a worktree that of the
/// repository, when that one knows of the worktree.
fn places(cwd: &Path) -> Vec<PathBuf> {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let root = crate::fork::memory_root(&cwd);
    let trees = || std::fs::read_dir(root.join(".git/worktrees")).into_iter().flatten().flatten();
    let known = || {
        trees().filter_map(|t| std::fs::read_to_string(t.path().join("gitdir")).ok()).any(|git| {
            let tree = Path::new(git.trim()).parent().and_then(|t| t.canonicalize().ok());
            tree.is_some_and(|t| cwd.starts_with(t))
        })
    };
    let counts = cwd.starts_with(&root) || known();
    std::iter::once(cwd.clone()).chain(counts.then(|| root.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_has_the_trust_of_a_repository_that_knows_it() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        let (good, tree, forged) = (dir.join("good"), dir.join("tree"), dir.join("forged"));
        for d in [good.join(".git/worktrees/tree"), tree.join("sub"), forged.join("fake"), good.join("sub")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let put = |file: PathBuf, text: String| std::fs::write(file, text).unwrap();
        let its = good.join(".git/worktrees/tree");
        put(its.join("commondir"), "../..\n".into());
        put(its.join("gitdir"), format!("{}/.git\n", tree.display()));
        put(tree.join(".git"), format!("gitdir: {}\n", its.display()));
        // As an archive can bring it.
        put(forged.join("fake/commondir"), format!("{}/.git\n", good.display()));
        put(forged.join(".git"), "gitdir: ./fake\n".into());
        assert_eq!(places(&good.join("sub")), [good.join("sub"), good.clone()]);
        assert_eq!(places(&tree.join("sub")), [tree.join("sub"), good]);
        assert_eq!(places(&forged), [forged]);
    }
}
