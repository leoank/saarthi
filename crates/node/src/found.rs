//! Where in a folder a harness's own directories lie, whatever has made them (ADR-0114). A big repository has a hundred thousand
//! names, and a session waits for this as it starts: only names are read, by a few threads ([[EXP-20261227-b85b7e]]).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

/// The most names that are looked through, some ten times a big repository's.
const NAMES: usize = 1_000_000;

/// The most files that the directories looked for may have in them.
const FILES: usize = 20_000;

/// And how much in all, as all of it is read.
const BYTES: u64 = 256 << 20;

/// More of them wait for each other ([[EXP-20261227-b85b7e]]).
const THREADS: usize = 4;

/// What is looked for: directories of which every file is wanted, and files, by their names.
pub struct Looked<'a> {
    pub whole: &'a str,
    pub one: &'a str,
    /// The person's own such directory, which is no folder's, and their home. A folder with that in it is not gone through.
    pub own: &'a Path,
    pub home: &'a Path,
}

struct Todo {
    dirs: Vec<PathBuf>,
    busy: usize,
    names: usize,
    hits: Vec<PathBuf>,
}

impl Looked<'_> {
    /// All of it in `dir`, and with `below` in what lies under it. `None` when there is too much.
    pub fn found(&self, dir: &Path, below: bool) -> Option<Vec<PathBuf>> {
        let hits = match below {
            true if self.home.starts_with(dir) => return None,
            true => self.walk(dir)?,
            false => self.level(dir).1,
        };
        let (mut all, mut bytes) = (Vec::new(), 0);
        for hit in hits {
            if hit.is_dir() {
                self.all(&hit, &mut Vec::new(), &mut all, &mut bytes)?;
            } else {
                all.push(hit);
            }
        }
        all.sort();
        all.dedup();
        (all.len() <= FILES).then_some(all)
    }

    /// The directories in `dir`, and what of it is looked for; with how many names there were.
    fn level(&self, dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, usize) {
        let (mut dirs, mut hits, mut names) = (Vec::new(), Vec::new(), 0);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            names += 1;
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

    fn walk(&self, top: &Path) -> Option<Vec<PathBuf>> {
        let todo = Mutex::new(Todo { dirs: vec![top.to_path_buf()], busy: 0, names: 0, hits: Vec::new() });
        let more = Condvar::new();
        let work = || {
            let mut t = todo.lock().expect("not poisoned");
            loop {
                while t.dirs.is_empty() && t.busy > 0 {
                    t = more.wait(t).expect("not poisoned");
                }
                if t.dirs.is_empty() || t.names > NAMES {
                    return more.notify_all();
                }
                let some = t.dirs.len().div_ceil(THREADS).min(64);
                let at = t.dirs.len() - some;
                let mine = t.dirs.split_off(at);
                t.busy += 1;
                drop(t);
                let found: Vec<_> = mine.iter().map(|dir| self.level(dir)).collect();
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
        (t.names <= NAMES).then_some(t.hits)
    }

    /// Every file in a directory that is wanted, by each way that leads to it: a new link to what was there may have it run.
    /// `within` are the directories that it is in.
    fn all(&self, dir: &Path, within: &mut Vec<PathBuf>, all: &mut Vec<PathBuf>, bytes: &mut u64) -> Option<()> {
        let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        if self.home.starts_with(&real) || within.len() > 64 {
            return None;
        }
        if within.contains(&real) || self.is_own(dir) {
            return Some(());
        }
        if is_tree(&real) {
            all.extend(self.found(dir, true)?);
            return Some(());
        }
        within.push(real);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let kind = std::fs::metadata(&path).map(|m| (m.is_dir(), m.is_file().then_some(m.len())));
            match kind {
                Ok((true, _)) => self.all(&path, within, all, bytes)?,
                Ok((_, Some(len))) => {
                    all.push(path);
                    *bytes += len;
                }
                // A pipe, or a link to nothing yet: that will be news once it is a file.
                _ => {}
            }
            if all.len() > FILES || *bytes > BYTES {
                return None;
            }
        }
        within.pop();
        Some(())
    }
}

/// Whether it is a checkout that Claude Code made in `.claude/worktrees`, of a repository that knows of it: a folder of its own, of
/// which only what is wanted is.
fn is_tree(dir: &Path) -> bool {
    let there = dir.parent().is_some_and(|d| d.ends_with(".claude/worktrees"));
    there && dir.join(".git").is_file() && crate::fork::trees(dir).iter().any(|t| t == dir)
}
