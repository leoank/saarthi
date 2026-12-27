//! Which repository a directory is a checkout of, read from git's own files ([[EXP-20261227-nxk3yk]]): there may be no git, and
//! nothing of a repository's is run (ADR-0114). An address may have a password in it, so its name alone is told (ADR-0117).

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use saarthi_proto::event::v2::Checkout;
use saarthi_proto::repository;

/// More than any configuration of git's.
const MOST: u64 = 1 << 20;

/// The checkout that `dir` is in, by the path that it was named with.
pub fn checkout(dir: &Path) -> Option<Checkout> {
    let top = crate::fork::checkout(dir)?;
    let remote = config(top).and_then(|text| remote(&text)).and_then(|address| repository::name(&address));
    Some(Checkout { remote: remote.unwrap_or_default(), top: top.to_string_lossy().into_owned() })
}

/// The repository's own configuration, which its worktrees share.
fn config(top: &Path) -> Option<String> {
    let mut git = top.join(".git");
    if git.is_file() {
        git = top.join(text(&git)?.strip_prefix("gitdir:")?.trim());
        if let Some(common) = text(&git.join("commondir")) {
            git = git.join(common.trim());
        }
    }
    text(&git.join("config"))
}

/// A session in a sandbox may have put anything there: nothing but a file is read, and no more than so much.
fn text(path: &Path) -> Option<String> {
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
    let mut out = Vec::new();
    file.metadata().ok().filter(|m| m.is_file())?;
    file.take(MOST).read_to_end(&mut out).ok()?;
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// The address of `origin`, or of the only remote there is.
fn remote(config: &str) -> Option<String> {
    let (mut at, mut all): (Option<String>, Vec<(String, String)>) = Default::default();
    for line in config.lines().map(str::trim) {
        if let Some(head) = line.strip_prefix('[') {
            at = head.split_once(']').and_then(|(head, _)| {
                let (kind, name) = head.trim().split_once(char::is_whitespace)?;
                let name = name.trim().strip_prefix('"')?.strip_suffix('"')?;
                kind.eq_ignore_ascii_case("remote").then(|| name.replace("\\\"", "\"").replace("\\\\", "\\"))
            });
        } else if let (Some(name), Some((key, value))) = (&at, line.split_once('='))
            && key.trim().eq_ignore_ascii_case("url")
            // The first of several is where git fetches from.
            && !all.iter().any(|(n, _)| n == name)
        {
            let value = value.trim();
            let value = match value.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next().unwrap_or_default(),
                None => value.split([';', '#']).next().unwrap_or_default().trim(),
            };
            all.push((name.clone(), value.to_string()));
        }
    }
    let origin = all.iter().position(|(name, _)| name == "origin");
    let its = origin.or((all.len() == 1).then_some(0))?;
    Some(all.swap_remove(its).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://me:secret@github.com/some/app.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[branch \"main\"]\n\tremote = origin\n";

    #[test]
    fn a_directory_says_of_which_repository_it_is_and_no_password() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put = |path: &str, text: &str| {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        };
        put("app/.git/config", ORIGIN);
        put("app/deep/er/x", "");
        put("app/.git/worktrees/wt/commondir", "../..\n");
        put("wt/.git", &format!("gitdir: {}/app/.git/worktrees/wt\n", root.display()));
        put("bare/.bare/config", &ORIGIN.replace("some/app", "some/bare"));
        put("bare/.bare/worktrees/main/commondir", "../..\n");
        put("bare/main/.git", "gitdir: ../.bare/worktrees/main\n");
        put("super/.git/modules/mod/config", &ORIGIN.replace("some/app", "some/mod"));
        put("super/mod/.git", "gitdir: ../.git/modules/mod\n");
        put("local/.git/config", "[remote \"origin\"]\n\turl = /srv/git/app.git\n");
        put("none/.git/config", "[core]\n");
        put("outside/x", "");
        let of = |d: &str| checkout(&root.join(d)).map(|c| (c.remote, c.top));
        let at = |d: &str| root.join(d).to_string_lossy().into_owned();
        assert_eq!(of("app/deep/er"), Some(("github.com/some/app".into(), at("app"))));
        assert_eq!(of("wt"), Some(("github.com/some/app".into(), at("wt"))));
        assert_eq!(of("bare/main"), Some(("github.com/some/bare".into(), at("bare/main"))));
        assert_eq!(of("super/mod"), Some(("github.com/some/mod".into(), at("super/mod"))));
        for d in ["local", "none"] {
            assert_eq!(of(d), Some((String::new(), at(d))), "no repository that others have");
        }
        assert_eq!(of("outside"), None);
        // One that would keep whoever opens it waiting.
        let pipe = std::ffi::CString::new(at("pipe/.git/config")).unwrap();
        std::fs::create_dir_all(root.join("pipe/.git")).unwrap();
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        assert_eq!(of("pipe"), Some((String::new(), at("pipe"))));
    }

    #[test]
    fn the_remote_is_origin_or_the_only_one() {
        let one = |name: &str, url: &str| format!("[remote \"{name}\"]\n\turl = {url}\n");
        assert_eq!(remote(&one("upstream", "a:b")).as_deref(), Some("a:b"));
        assert_eq!(remote(&(one("upstream", "a:b") + &one("fork", "c:d"))), None);
        assert_eq!(remote(&(one("upstream", "a:b") + &one("origin", "c:d"))).as_deref(), Some("c:d"));
        assert_eq!(remote(&(one("origin", "a:b") + "\turl = c:d\n")).as_deref(), Some("a:b"));
        assert_eq!(remote(&one("origin", "\"a:b\" ; ours")).as_deref(), Some("a:b"));
        assert_eq!(remote("[remote \"origin\"]\n\tfetch = x\n[url \"a\"]\n\turl = b\n"), None);
    }
}
