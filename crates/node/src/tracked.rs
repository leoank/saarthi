//! Whether git has a file in its index (ADR-0114): read from that file itself, as git, asked in a repository, runs what the
//! repository's settings name.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

/// The most that is read of an index, some millions of files.
const MOST: u64 = 256 << 20;

/// The indexes that were read, each once, by the root of its checkout; `None` of one that is not understood.
pub struct Tracked {
    all: RefCell<HashMap<PathBuf, Option<Rc<Index>>>>,
    /// After it nothing more is read or asked, and what is not known by then is kept.
    until: Instant,
}

struct Index {
    /// Each name, first as a disk compares them that takes `A` for `a`.
    names: BTreeSet<(String, String)>,
    /// What the disk has by those of other signs than ASCII, which it may take for others; asked once, when it is wanted.
    odd: OnceCell<Option<HashSet<(u64, u64)>>>,
}

impl Tracked {
    pub fn new(until: Instant) -> Self {
        Self { all: RefCell::default(), until }
    }

    /// Whether `file` is one that git keeps; `None` where there is no git. What cannot be told is one that it does.
    pub fn is(&self, file: &Path) -> Option<bool> {
        // By its name, and by where links on the way lead to: either may be what is kept.
        let real = file.canonicalize().ok();
        let ways = [Some(file), real.as_deref().filter(|r| *r != file)];
        let told: Vec<bool> = ways.into_iter().flatten().filter_map(|f| self.by_its_checkout(f)).collect();
        (!told.is_empty()).then(|| told.contains(&true))
    }

    /// What git keeps in `dir`, which is by its real path; `None` where that is not known, or it keeps nothing yet.
    pub fn below(&self, dir: &Path) -> Option<Vec<PathBuf>> {
        let top = crate::fork::checkout(dir)?;
        let index = self.index(top).filter(|i| !i.names.is_empty())?;
        // Of other signs a disk may have another form than git, and then it is asked itself.
        let at = dir.strip_prefix(top).ok()?.to_str().filter(|at| at.is_ascii())?.to_uppercase();
        let at = if at.is_empty() { at } else { at + "/" };
        let from = index.names.range((at.clone(), String::new())..);
        Some(from.take_while(|(as_one, _)| as_one.starts_with(&at)).map(|(_, name)| top.join(name)).collect())
    }

    fn by_its_checkout(&self, file: &Path) -> Option<bool> {
        let top = crate::fork::checkout(file.parent()?)?;
        let has = || {
            let index = self.index(top)?;
            let path = file.strip_prefix(top).ok()?.to_str()?;
            // Itself, or what it goes through: a link, a submodule or a directory that is folded up.
            let parts = path.match_indices('/').map(|(i, _)| &path[..i]).chain([path]);
            let known = |p: &str| {
                let p = p.to_uppercase();
                index.names.range((p.clone(), String::new())..).next().is_some_and(|(as_one, _)| *as_one == p)
            };
            if parts.into_iter().any(known) {
                return Some(true);
            }
            // A name of other signs than these the disk may take for this one, so it is asked: whatever is the same there is.
            let id = |f: &Path| f.metadata().ok().map(|m| (m.dev(), m.ino()));
            let ask = || {
                let mut all = HashSet::new();
                for (_, name) in index.names.iter().filter(|(_, name)| !name.is_ascii()) {
                    if Instant::now() > self.until {
                        return None;
                    }
                    all.extend(id(&top.join(name)));
                }
                Some(all)
            };
            let odd = index.odd.get_or_init(ask).as_ref()?;
            Some(file.ancestors().take_while(|dir| *dir != top).filter_map(id).any(|id| odd.contains(&id)))
        };
        Some(has().unwrap_or(true))
    }

    fn index(&self, top: &Path) -> Option<Rc<Index>> {
        self.all.borrow_mut().entry(top.to_path_buf()).or_insert_with(|| read(top, self.until).map(Rc::new)).clone()
    }
}

fn read(top: &Path, until: Instant) -> Option<Index> {
    let git = top.join(".git");
    let dir = match std::fs::read_to_string(&git) {
        Ok(link) => top.join(link.strip_prefix("gitdir:")?.trim()),
        Err(_) => git,
    };
    let names = match std::fs::File::open(dir.join("index")) {
        // Nothing was ever put into it. Without its directory nobody knows.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && dir.is_dir() => Vec::new(),
        index => {
            let index = index.ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file()))?;
            let mut all = Vec::new();
            index.take(MOST).read_to_end(&mut all).ok()?;
            // With the hashes of the usual length, or of the other that a repository can have.
            names(&all, 20, until).or_else(|| names(&all, 32, until))?
        }
    };
    let names = names.into_iter().map(|name| (name.to_uppercase(), name)).collect();
    Some(Index { names, odd: OnceCell::new() })
}

/// The names in an index; `None` of one that is not understood from its first byte to its last.
fn names(index: &[u8], hash: usize, until: Instant) -> Option<Vec<String>> {
    let number = |at: usize| Some(u32::from_be_bytes(index.get(at..at + 4)?.try_into().ok()?));
    let end = index.len().checked_sub(hash)?;
    let version = number(4)?;
    if index.get(..4)? != b"DIRC" || !(2..=4).contains(&version) {
        return None;
    }
    let (mut at, mut found, mut name, mut most) = (12, Vec::new(), Vec::new(), MOST as usize);
    for _ in 0..number(8)? {
        let start = at;
        if Instant::now() > until {
            return None;
        }
        let flags = at + 40 + hash;
        let longer = version > 2 && index.get(flags)? & 0x40 != 0;
        at = flags + if longer { 4 } else { 2 };
        if version == 4 {
            let mut drop = 0usize;
            loop {
                let byte = *index.get(at)?;
                at += 1;
                drop = drop.checked_mul(128)? + usize::from(byte & 127);
                if byte & 128 == 0 {
                    break;
                }
                drop += 1;
            }
            name.truncate(name.len().checked_sub(drop)?);
        } else {
            name.clear();
        }
        let length = index.get(at..end)?.iter().position(|b| *b == 0)?;
        name.extend_from_slice(&index[at..at + length]);
        at += length + 1;
        if version < 4 {
            // Up to eight bytes of nothing, so that the next begins on eight.
            at = start + (at - 1 - start + 8) / 8 * 8;
        }
        // An index can be made to say one long name in few bytes, a million times.
        most = most.checked_sub(name.len())?;
        found.push(String::from_utf8_lossy(&name).trim_end_matches('/').to_string());
    }
    while at < end {
        // The rest of it is in another file.
        if index.get(at..at + 4)? == b"link" {
            return None;
        }
        at = at.checked_add(8)?.checked_add(number(at + 4)? as usize)?;
    }
    (at == end).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(file: &Path) -> Option<bool> {
        Tracked::new(Instant::now() + std::time::Duration::from_secs(10)).is(file)
    }

    fn git(dir: &Path, args: &[&str]) {
        let mut git = std::process::Command::new("git");
        git.env_remove("GIT_DIR")
            .env("HOME", "/nowhere")
            .env("XDG_CONFIG_HOME", "/nowhere")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        git.args(["-c", "user.name=n", "-c", "user.email=e@x", "-c", "protocol.file.allow=always"]).args(args);
        let done = git.current_dir(dir).output().unwrap();
        assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
    }

    const FILE: &str = ".claude/settings.local.json";

    fn made(args: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().canonicalize().unwrap().join("repo");
        std::fs::create_dir_all(repo.join(".claude")).unwrap();
        for file in [FILE, ".claude/settings.json", "a", "b/c/a-longer-name-than-the-others.txt", "z"] {
            std::fs::create_dir_all(repo.join(file).parent().unwrap()).unwrap();
            std::fs::write(repo.join(file), "{}").unwrap();
        }
        assert_eq!(is(&repo.join(FILE)), None, "there is no git");
        git(&repo, &[&["init", "-q"], args].concat());
        (dir, repo)
    }

    #[test]
    fn a_file_is_kept_when_the_index_has_it_in_whatever_form() {
        for (format, version) in [("sha1", "2"), ("sha1", "3"), ("sha1", "4"), ("sha256", "2"), ("sha256", "4")] {
            let (_dir, repo) = made(&["--object-format", format]);
            let file = repo.join(FILE);
            assert_eq!(is(&file), Some(false), "nothing was put into it yet");
            git(&repo, &["add", "a", "b", "z", ".claude/settings.json"]);
            git(&repo, &["update-index", "--index-version", version]);
            assert_eq!(is(&file), Some(false), "{format} {version}");
            git(&repo, &["add", "-f", FILE]);
            assert_eq!((is(&file), is(&repo.join("b/nobody"))), (Some(true), Some(false)), "{format} {version}");
            // With the longer flags, and with what git writes behind the names.
            git(&repo, &["rm", "-q", "--cached", FILE]);
            git(&repo, &["add", "-N", FILE]);
            assert_eq!(is(&file), Some(true));
            git(&repo, &["commit", "-qm", "x", "--", "a", "z"]);
            git(&repo, &["status"]);
            assert_eq!(is(&file), Some(true));
            let index = std::fs::read(repo.join(".git/index")).unwrap();
            for cut in [0, 3, 11, 40, index.len() - 1] {
                std::fs::write(repo.join(".git/index"), &index[..cut]).unwrap();
                assert_eq!(is(&repo.join("b/nobody")), Some(true), "{format} {version} cut at {cut}");
            }
        }
    }

    #[test]
    fn a_way_round_the_name_is_found() {
        let (dir, repo) = made(&[]);
        let file = repo.join(FILE);
        // By another spelling, which a Mac's disk takes for the same.
        git(&repo, &["add", "a"]);
        git(
            &repo,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "100644,e69de29bb2d1d6434b8b29ae775ad8c2e48c5391,.Claude/Settings.local.json",
            ],
        );
        assert_eq!(is(&file), Some(true));
        // The directory is a link that is kept, and what it leads to is, too.
        git(&repo, &["rm", "-qrf", "--cached", "."]);
        git(&repo, &["add", "a"]);
        assert_eq!(is(&file), Some(false));
        std::fs::rename(repo.join(".claude"), repo.join("conf")).unwrap();
        std::os::unix::fs::symlink("conf", repo.join(".claude")).unwrap();
        assert_eq!(is(&file), Some(false), "neither of them is kept");
        git(&repo, &["add", "-f", "conf/settings.local.json"]);
        assert_eq!(is(&file), Some(true));
        git(&repo, &["rm", "-q", "--cached", "conf/settings.local.json"]);
        git(&repo, &["add", ".claude"]);
        assert_eq!(is(&file), Some(true));
        // An index in two parts says that it is one.
        git(&repo, &["rm", "-q", "--cached", ".claude"]);
        git(&repo, &["update-index", "--split-index"]);
        assert_eq!(is(&file), Some(true));
        // A worktree has an index of its own.
        git(&repo, &["update-index", "--no-split-index"]);
        git(&repo, &["commit", "-qm", "x"]);
        let tree = dir.path().canonicalize().unwrap().join("tree");
        git(&repo, &["worktree", "add", "-q", &tree.to_string_lossy()]);
        std::fs::create_dir_all(tree.join(".claude")).unwrap();
        std::fs::write(tree.join(FILE), "{}").unwrap();
        assert_eq!(is(&tree.join(FILE)), Some(false));
        git(&tree, &["add", "-f", FILE]);
        assert_eq!((is(&tree.join(FILE)), is(&file)), (Some(true), Some(false)));
        std::fs::write(tree.join(".git"), "gitdir: /nowhere\n").unwrap();
        assert_eq!(is(&tree.join(FILE)), Some(true));
    }

    /// A Mac writes one name in two ways and takes each for the other; git keeps whichever it was given.
    #[test]
    fn another_form_of_the_same_signs_is_the_same_file() {
        let (_dir, repo) = made(&[]);
        let (one, other) = ("caf\u{e9}", "cafe\u{301}");
        std::fs::create_dir_all(repo.join(one).join(".claude")).unwrap();
        std::fs::write(repo.join(one).join(FILE), "{}").unwrap();
        let kept = format!("100644,e69de29bb2d1d6434b8b29ae775ad8c2e48c5391,{other}/{FILE}");
        git(&repo, &["update-index", "--add", "--cacheinfo", &kept]);
        // Where the disk has them as two there is nothing by the other name.
        assert_eq!(is(&repo.join(one).join(FILE)), Some(repo.join(other).exists()));
        git(&repo, &["add", "-f", one]);
        assert_eq!(is(&repo.join(one).join(FILE)), Some(true));
    }

    /// Git runs what `core.fsmonitor` names, whoever asks it something.
    #[test]
    fn nothing_of_the_repositorys_is_run() {
        let (_dir, repo) = made(&[]);
        git(&repo, &["add", "a"]);
        git(&repo, &["config", "core.fsmonitor", "touch ran; false"]);
        assert_eq!(is(&repo.join(FILE)), Some(false));
        assert!(!repo.join("ran").exists());
    }
}
