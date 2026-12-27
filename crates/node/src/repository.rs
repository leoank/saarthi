//! Which repository a directory is a checkout of, read from git's own files ([[EXP-20261227-nxk3yk]]): there may be no git, and
//! nothing of a repository's is run (ADR-0114). An address may have a password in it, so its name alone is told (ADR-0117).

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use saarthi_proto::event::v2::Checkout;
use saarthi_proto::repository;
use tokio::sync::Semaphore;

/// More than any configuration of git's.
const MOST: u64 = 1 << 20;

/// How many directories are looked at at once.
static LOOKS: Semaphore = Semaphore::const_new(8);
/// One on a disk that does not answer gives its place back after so long, for those that do. Its thread it has until the disk
/// answers, and nobody can take that back,
const ANSWERS_IN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// so there are no more of them than this; whoever comes after waits, and holds none.
const MOST_THREADS: usize = 64;
static THREADS: Semaphore = Semaphore::const_new(MOST_THREADS);

/// [`checkout`], on a thread of its own: the runtime's would be waited for as the node ends.
pub async fn read(dir: PathBuf) -> Option<Checkout> {
    look(move || checkout(&dir)).await
}

async fn look<T: Send + 'static>(at: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    let thread = THREADS.acquire().await.ok()?;
    let place = LOOKS.acquire().await.ok()?;
    let (done, mut read) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("repository".into())
        .spawn(move || {
            let _thread = thread;
            let _ = done.send(at());
        })
        .ok()?;
    match tokio::time::timeout(ANSWERS_IN, &mut read).await {
        Ok(read) => read.ok()?,
        Err(_) => {
            drop(place);
            read.await.ok()?
        }
    }
}

/// The checkout that `dir` is in, by the path that it was named with.
pub fn checkout(dir: &Path) -> Option<Checkout> {
    let top = crate::fork::checkout(dir)?;
    let remote = config(top).and_then(|text| remote(&text)).and_then(|address| repository::name(&address));
    let top = Some(top.to_string_lossy().into_owned()).filter(|top| repository::is_dir(top))?;
    Some(Checkout { remote: remote.unwrap_or_default(), top })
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
pub(crate) mod testing {
    /// As if every place were taken by a directory that does not answer, until it is dropped.
    pub async fn nothing_answers() -> tokio::sync::SemaphorePermit<'static> {
        super::LOOKS.acquire_many(8).await.unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_disk_that_does_not_answer_keeps_no_other_waiting_and_has_so_many_threads_and_no_more() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        static RUN: AtomicUsize = AtomicUsize::new(0);
        let (go, answers) = std::sync::mpsc::channel::<()>();
        let answers = std::sync::Arc::new(std::sync::Mutex::new(answers));
        let hangs = |n: usize| {
            let answers = answers.clone();
            tokio::spawn(look(move || {
                RUN.fetch_add(1, SeqCst);
                let _ = answers.lock().unwrap().recv();
                Some(n)
            }))
        };
        let mut looks: Vec<_> = (0..8).map(hangs).collect();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let good = tokio::time::timeout(ANSWERS_IN * 5, look(|| Some(1))).await;
        assert_eq!(good.expect("eight that hang do not hold it up"), Some(1));
        looks.extend((8..100).map(hangs));
        let most = async {
            while RUN.load(SeqCst) < MOST_THREADS {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(ANSWERS_IN * 20, most).await.expect("each gives its place to the next");
        tokio::time::sleep(ANSWERS_IN * 2).await;
        assert_eq!(RUN.load(SeqCst), MOST_THREADS);
        drop(go); // and then it does
        for (n, look) in looks.into_iter().enumerate() {
            assert_eq!(look.await.unwrap(), Some(n));
        }
    }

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
