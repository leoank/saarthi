//! Where in a folder a harness's own directories lie, whatever has made them (ADR-0114). A big repository has a hundred thousand
//! names, and a session waits for this as it starts: only names are read, by a few threads ([[EXP-20261227-b85b7e]]).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsStr;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use saarthi_harness::Lying;

/// More of them wait for each other ([[EXP-20261227-b85b7e]]).
const THREADS: usize = 4;

/// What one look at a folder may still take. A repository that nobody trusts is looked at too, so whatever it brings has an end.
pub struct Budget {
    /// Names of files, some ten times a big repository's.
    names: Cell<usize>,
    /// Files of which all is wanted, and how much they have in them, with the programs that they name.
    files: Cell<usize>,
    bytes: Cell<u64>,
    /// Places at which a word is looked for.
    tries: Cell<usize>,
    /// For what none of these has foreseen.
    pub until: Instant,
    over: Cell<bool>,
}

impl Budget {
    pub fn new() -> Self {
        Self {
            names: Cell::new(1_000_000),
            files: Cell::new(20_000),
            bytes: Cell::new(128 << 20),
            tries: Cell::new(300_000),
            until: Instant::now() + Duration::from_secs(10),
            over: Cell::new(false),
        }
    }

    /// Whether it went over, and with that not all was seen.
    pub fn over(&self) -> bool {
        self.over.get()
    }

    fn take(&self, enough: bool) -> Option<()> {
        self.over.set(self.over.get() || !enough || Instant::now() > self.until);
        (!self.over.get()).then_some(())
    }

    fn some<T: Copy + PartialOrd + std::ops::Sub<Output = T>>(&self, of: &Cell<T>, n: T) -> Option<()> {
        let enough = n <= of.get();
        if enough {
            of.set(of.get() - n);
        }
        self.take(enough)
    }

    pub fn bytes(&self, n: u64) -> Option<()> {
        self.some(&self.bytes, n)
    }

    pub fn tries(&self, n: usize) -> Option<()> {
        self.some(&self.tries, n)
    }
}

/// What is looked for: directories of which every file is wanted, and files, by their names.
pub struct Looked<'a> {
    pub names: Names<'a>,
    /// The person's home. A folder with that in it is not gone through.
    pub home: &'a Path,
    pub budget: &'a Budget,
    /// The directories that were gone through in this look, by what the disk knows them by.
    pub been: &'a RefCell<HashSet<(u64, u64)>>,
}

#[derive(Clone, Copy)]
pub struct Names<'a> {
    pub whole: &'a str,
    pub one: &'a str,
    /// The person's own such directory, which is no folder's.
    pub own: &'a Path,
    pub until: Instant,
}

struct Todo {
    dirs: Vec<PathBuf>,
    busy: usize,
    names: usize,
    hits: Vec<PathBuf>,
}

impl Names<'_> {
    /// The directories in `dir`, and what of it is looked for; with how many names there were.
    fn level(&self, dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, usize) {
        let (mut dirs, mut hits, mut names) = (Vec::new(), Vec::new(), 0);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            names += 1;
            if Instant::now() > self.until {
                break;
            }
            let (name, kind) = (entry.file_name(), entry.file_type());
            if self.wanted(dir, &name) {
                hits.push(entry.path());
            } else if kind.as_ref().is_ok_and(|k| k.is_dir()) {
                dirs.push(entry.path());
            } else if kind.is_ok_and(|k| k.is_symlink()) {
                // What it leads to in the folder is come to by itself. Of what is elsewhere only the first level is looked at.
                let to = entry.path();
                let both = [to.join(self.whole), to.join(self.one)];
                hits.extend(both.into_iter().filter(|f| f.exists() && !self.is_own(f)));
            }
        }
        (dirs, hits, names)
    }

    fn wanted(&self, dir: &Path, name: &OsStr) -> bool {
        let same = |wanted: &str| match name.to_str() {
            Some(name) if name.is_ascii() => name.eq_ignore_ascii_case(wanted),
            // A disk may take other letters for these. It is asked itself.
            _ => std::fs::canonicalize(dir.join(wanted)).is_ok_and(|f| f.file_name() == Some(name)),
        };
        (same(self.whole) || same(self.one)) && !self.is_own(&dir.join(name))
    }

    fn is_own(&self, path: &Path) -> bool {
        path == self.own || path.canonicalize().is_ok_and(|p| p == self.own)
    }
}

impl Looked<'_> {
    /// All of it in `dir`, and with `below` in what lies under it. `None` when there is too much.
    pub fn found(&self, dir: &Path, below: bool) -> Option<Lying> {
        let mut hits = match below {
            true if self.home.starts_with(dir) => return None,
            true => self.walk(dir)?,
            false => self.names.level(dir).1,
        };
        hits.sort();
        let mut found = Lying::default();
        let (dirs, files): (Vec<_>, Vec<_>) = hits.into_iter().partition(|hit| hit.is_dir());
        files.into_iter().try_for_each(|file| self.file(file, &mut found))?;
        self.all(dirs, &mut found)?;
        Some(found)
    }

    pub fn file(&self, file: PathBuf, found: &mut Lying) -> Option<()> {
        self.budget.some(&self.budget.files, 1)?;
        // How much is in it.
        self.budget.bytes(file.metadata().map_or(0, |m| m.len()))?;
        found.files.push(file);
        Some(())
    }

    fn walk(&self, top: &Path) -> Option<Vec<PathBuf>> {
        let looks = self.names;
        let (most, until) = (self.budget.names.get(), self.budget.until);
        let todo = Mutex::new(Todo { dirs: vec![top.to_path_buf()], busy: 0, names: 0, hits: Vec::new() });
        let more = Condvar::new();
        let work = || {
            let mut t = todo.lock().expect("not poisoned");
            loop {
                while t.dirs.is_empty() && t.busy > 0 {
                    t = more.wait(t).expect("not poisoned");
                }
                if t.dirs.is_empty() || t.names > most || Instant::now() > until {
                    return more.notify_all();
                }
                let some = t.dirs.len().div_ceil(THREADS).min(64);
                let at = t.dirs.len() - some;
                let mine = t.dirs.split_off(at);
                t.busy += 1;
                drop(t);
                let found: Vec<_> = mine.iter().map(|dir| looks.level(dir)).collect();
                t = todo.lock().expect("not poisoned");
                t.busy -= 1;
                for (mut dirs, mut hits, names) in found {
                    t.dirs.append(&mut dirs);
                    t.hits.append(&mut hits);
                    t.names += names;
                }
                more.notify_all();
            }
        };
        std::thread::scope(|s| (0..THREADS).for_each(|_| drop(s.spawn(work))));
        let t = todo.into_inner().expect("not poisoned");
        self.budget.some(&self.budget.names, t.names)?;
        Some(t.hits)
    }

    /// Every file in these directories, each gone through once, by its own name if it has one here and else by a link's. A link to
    /// one that was gone through is told as that: it may have run what was there without it.
    pub fn all(&self, mut dirs: Vec<PathBuf>, found: &mut Lying) -> Option<()> {
        dirs.reverse();
        let mut links = BTreeSet::new();
        loop {
            let Some(dir) = dirs.pop() else {
                match links.pop_first() {
                    Some(link) => dirs.push(link),
                    None => return Some(()),
                }
                continue;
            };
            let (Ok(real), Ok(is)) = (dir.canonicalize(), dir.metadata()) else { continue };
            if self.home.starts_with(&real) {
                return self.budget.take(false);
            }
            if self.names.is_own(&dir) {
                continue;
            }
            if !self.been.borrow_mut().insert((is.dev(), is.ino())) {
                if dir.is_symlink() {
                    self.budget.some(&self.budget.files, 1)?;
                    found.links.push(dir);
                }
                continue;
            }
            if is_tree(&real) {
                let its = self.found(&dir, true)?;
                found.files.extend(its.files);
                found.links.extend(its.links);
                continue;
            }
            let mut its = Vec::new();
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                self.budget.some(&self.budget.names, 1)?;
                let path = entry.path();
                let Ok(is) = std::fs::metadata(&path) else { continue };
                match (is.is_dir(), entry.file_type().is_ok_and(|t| t.is_symlink())) {
                    (true, true) => drop(links.insert(path)),
                    (true, false) => its.push(path),
                    // Not a pipe, nor a link to nothing yet: that will be news once it is a file.
                    _ if is.is_file() => self.file(path, found)?,
                    _ => {}
                }
            }
            its.sort_by(|a, b| b.cmp(a));
            dirs.extend(its);
        }
    }
}

/// Whether it is a checkout that Claude Code made in `.claude/worktrees`, of a repository that knows of it: a folder of its own, of
/// which only what is wanted is.
fn is_tree(dir: &Path) -> bool {
    let there = dir.parent().is_some_and(|d| d.ends_with(".claude/worktrees"));
    there && dir.join(".git").is_file() && crate::fork::trees(dir).iter().any(|t| t == dir)
}
