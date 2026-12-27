//! Which folders a person trusts (ADR-0114). A session that the node starts has nobody at a terminal whom its harness could ask
//! whether it may do what a repository's settings say, so where nobody said so it goes by its person's own. What is trusted is
//! what was there to be seen: each file that has something run is remembered by a hash of what it said, and one that says
//! something else is asked about again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use saarthi_harness::follows::{Counts, Ground, Kind, Runs, Says};
use saarthi_harness::{Files, Harness, Lying};
use saarthi_proto::control::v2::{self, FolderTrust, RunsKind, Unread};
use saarthi_proto::event::v2::Unfollowed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::disk::Disk;
use crate::found::{Budget, Looked, Names};
use crate::outbox::now_ms;
use crate::refusal::Refusal;
use crate::tracked::Tracked;

/// How many ways of one file are remembered: of as many branches it is not asked about again.
const KEPT: usize = 32;

/// How much of a program's text is shown, and of all of them.
const TEXT: usize = 64 << 10;
const TEXTS: usize = 512 << 10;

/// Why nobody can trust a folder that is not too big.
const UNREAD: &str = "a file that cannot be read whole";

/// What is remembered, in a file of the node's.
pub struct Trust {
    file: Option<PathBuf>,
    given: Mutex<Vec<Given>>,
}

/// One folder, for one harness.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Given {
    harness: String,
    folder: PathBuf,
    by: String,
    at_ms: i64,
    /// It was taken back, and what the harness itself has of it does not count.
    #[serde(default)]
    none: bool,
    /// By its path from the folder, what was trusted of a file, the latest last.
    seen: BTreeMap<String, Vec<String>>,
}

impl Given {
    fn has(&self, seen: &(String, String)) -> bool {
        self.seen.get(&seen.0).is_some_and(|all| all.contains(&seen.1))
    }

    fn learns(&mut self, seen: &[(String, String)]) {
        for (file, hash) in seen {
            let all = self.seen.entry(file.clone()).or_default();
            all.retain(|h| h != hash);
            all.push(hash.clone());
            all.drain(..all.len().saturating_sub(KEPT));
        }
    }
}

/// How a folder stands with its person, for a harness that would go by it.
#[derive(Debug, Default)]
pub struct Stands {
    pub folder: PathBuf,
    pub trust: FolderTrust,
    by: String,
    at_ms: i64,
    says: Vec<Named>,
    lacks: Vec<String>,
    /// The files of the folder that are named there, by their paths from it.
    programs: BTreeMap<String, Program>,
    /// All that there is to be trusted: each file and program by its path from the folder, with a hash.
    seen: Vec<(String, String)>,
    /// Something is there that nobody could have seen whole.
    riddle: bool,
    /// That there is no end of it, and why.
    endless: Option<&'static str>,
    /// The person's home is in it, and it is no repository: what a session there goes by is their own anyway.
    homes: bool,
}

impl Trust {
    /// As it is remembered in `file`; without one it is forgotten with the node.
    pub fn kept_in(file: Option<PathBuf>) -> Self {
        let read = |f: &PathBuf| match std::fs::read(f) {
            Ok(text) => serde_json::from_slice(&text).unwrap_or_else(|e| {
                tracing::error!(file = %f.display(), error = %e, "which folders are trusted cannot be read: none is");
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        let given = file.as_ref().map(read).unwrap_or_default();
        Self { file, given: Mutex::new(given) }
    }

    /// How the folder that `cwd` is in stands, where the harness's own directory is `config`; `None` for a harness that goes by
    /// no folder.
    pub fn of(&self, harness: &dyn Harness, cwd: &Path, config: &Path) -> Option<Stands> {
        self.look(harness, cwd, config, false)
    }

    /// The same for a session that starts there now: a folder that its person trusted in the harness itself is remembered from
    /// here on as it is, so that a change is seen.
    pub fn at_a_start(&self, harness: &dyn Harness, cwd: &Path, config: &Path) -> Option<Stands> {
        self.look(harness, cwd, config, true)
    }

    fn look(&self, harness: &dyn Harness, cwd: &Path, config: &Path, starts: bool) -> Option<Stands> {
        let follows = harness.follows()?;
        let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
        let places = places(&cwd);
        let folder = places.last().expect("itself at least");
        // The person's own directory, and their home, below which nothing is a folder's.
        let own = config.canonicalize().unwrap_or_else(|_| config.to_path_buf());
        let home = config.ends_with(".claude").then(|| config.parent().map(Path::to_path_buf)).flatten();
        let home = home.or_else(std::env::home_dir).and_then(|h| h.canonicalize().ok()).unwrap_or_else(|| own.clone());
        // Where the home is itself in a checkout, what lies beside the session is not looked through.
        let (top, open) = match crate::fork::checkout(&cwd) {
            Some(top) if !home.starts_with(top) => (top.to_path_buf(), false),
            _ => (cwd.clone(), true),
        };
        let above = cwd.ancestors().skip(1).take_while(|dir| open && *dir != home).collect::<Vec<_>>();
        let ground = Ground { cwd: &cwd, top: &top, root: folder, above: &above };
        let (files, trees) = (Plain::new(own, home, top.clone()), crate::fork::trees(&cwd));
        let said = follows.says(&ground, &files);
        let (says, programs, seen, riddle) = seen(said.files, &ground, &trees, &files.budget);
        let endless = said.endless.or(files.budget.over().then_some("more in it than can be looked through"));
        let mut stands = Stands {
            folder: folder.clone(),
            says,
            programs,
            seen,
            riddle: riddle || endless.is_some(),
            endless,
            homes: files.home.starts_with(&cwd) && crate::fork::checkout(&cwd).is_none(),
            trust: FolderTrust::None,
            ..Default::default()
        };
        let mut all = self.given.lock().expect("not poisoned");
        let its = |g: &&Given| g.harness == harness.id() && places.contains(&g.folder);
        let known: Vec<&Given> = all.iter().filter(its).collect();
        let whole = |g: &&&Given| !stands.riddle && stands.seen.iter().all(|s| g.has(s));
        // Taken back, it is what no other word of it changes.
        if known.iter().any(|g| g.none) {
        } else if let Some(g) = known.iter().find(whole).or(known.last()) {
            stands.trust = if whole(&g) { FolderTrust::Given } else { FolderTrust::Changed };
            (stands.by, stands.at_ms) = (g.by.clone(), g.at_ms);
            for Named { says, file, new, .. } in &mut stands.says {
                *new = says.counts == Counts::Unseen || !stands.seen.iter().filter(|s| s.0 == *file).all(|s| g.has(s));
            }
            for (path, program) in &mut stands.programs {
                program.changed = !g.has(&(path.clone(), program.hash.clone()));
            }
        } else if let Some(place) = follows.trusted(&places, config, &files).filter(|_| !stands.riddle) {
            // For whoever shows it: it was trusted there, and there is something that this is no word on.
            stands.by = harness.id().into();
            let way = stands.says.iter().any(|n| n.says.way);
            if !way {
                (stands.at_ms, stands.trust) = (now_ms(), FolderTrust::Given);
            }
            if starts && !way {
                let (harness, by) = (harness.id().to_string(), stands.by.clone());
                let mut g = Given { harness, folder: place.clone(), by, at_ms: stands.at_ms, ..Default::default() };
                g.learns(&stands.seen);
                all.push(g);
                self.keep(&all);
            }
        }
        if stands.alone() {
            stands.lacks = said.lacks;
        }
        Some(stands)
    }

    /// Trusts what `seen` is the word of, by `by`; with an empty one it takes trust back.
    pub fn give(
        &self,
        harness: &dyn Harness,
        cwd: &Path,
        config: &Path,
        seen: &str,
        by: &str,
    ) -> Result<Stands, Refusal> {
        let none = || {
            Refusal::unsupported(
                "folder",
                format!("{} goes by nothing of a folder: there is nothing to trust", harness.id()),
            )
        };
        let stands = self.of(harness, cwd, config).ok_or_else(none)?;
        if !seen.is_empty() && stands.word() != seen {
            return Err("the folder has changed since it was shown: look at it again".into());
        }
        if !seen.is_empty() && stands.riddle {
            let why = stands.endless.unwrap_or(UNREAD);
            return Err(format!("nobody can trust it: there is {why}").into());
        }
        {
            let mut all = self.given.lock().expect("not poisoned");
            let its = |g: &Given| g.harness == harness.id() && g.folder == stands.folder;
            let mut g = all.iter().find(|g| its(g) && !g.none).cloned().unwrap_or_default();
            (g.harness, g.folder, g.by, g.at_ms) = (harness.id().into(), stands.folder.clone(), by.into(), now_ms());
            match seen {
                "" => (g.none, g.seen) = (true, BTreeMap::new()),
                _ => g.learns(&stands.seen),
            }
            // One that was trusted by itself has nothing to say beside its repository.
            let own = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
            all.retain(|g| !its(g) && !(g.harness == harness.id() && g.folder == own));
            all.push(g);
            self.keep(&all);
        }
        Ok(self.of(harness, cwd, config).expect("it was there"))
    }

    fn keep(&self, all: &[Given]) {
        let Some(file) = &self.file else { return };
        let part = file.with_extension("part");
        let write = || {
            let _ = std::fs::remove_file(&part);
            let mut to = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
            to.write_all(&serde_json::to_vec_pretty(all).expect("plain data"))?;
            to.sync_all()?;
            std::fs::rename(&part, file)
        };
        if let Err(e) = write() {
            tracing::error!(file = %file.display(), error = %e, "which folders are trusted could not be kept");
        }
    }
}

/// Reads of what is a file: a pipe of a repository's would keep the node waiting.
struct Plain {
    own: PathBuf,
    home: PathBuf,
    top: PathBuf,
    /// Of this one look.
    budget: Budget,
    been: RefCell<HashSet<(u64, u64)>>,
    tracked: Tracked,
}

impl Plain {
    fn new(own: PathBuf, home: PathBuf, top: PathBuf) -> Self {
        let budget = Budget::new();
        let tracked = Tracked::new(budget.until);
        Self { own, home, top, budget, been: RefCell::default(), tracked }
    }

    fn looked<'a>(&'a self, whole: &'a str, one: &'a str) -> Looked<'a> {
        let names = Names { whole, one, own: &self.own, until: self.budget.until };
        Looked { names, home: &self.home, budget: &self.budget, been: &self.been }
    }
}

impl Files for Plain {
    fn head(&self, path: &Path, max: usize) -> Option<String> {
        path.is_file().then(|| Disk.head(path, max))?
    }
    fn list(&self, dir: &Path) -> Vec<PathBuf> {
        Disk.list(dir)
    }
    fn found(&self, dir: &Path, whole: &str, one: &str, below: bool) -> Option<Lying> {
        self.looked(whole, one).found(dir, below)
    }
    fn under(&self, dir: &Path, kept: bool) -> Option<Lying> {
        self.budget.tries(1)?;
        let (mut found, looked) = (Lying::default(), self.looked("", ""));
        // One that a link leads out to is no part of the folder.
        let Some(real) = dir.canonicalize().ok().filter(|d| d.is_dir() && d.starts_with(&self.top)) else {
            return Some(found);
        };
        let Some(kept) = kept.then(|| self.tracked.below(&real)).flatten() else {
            looked.all(vec![real], &mut found)?;
            return Some(found);
        };
        let (dirs, files): (Vec<_>, Vec<_>) = kept.into_iter().partition(|path| path.is_dir());
        files.into_iter().filter(|f| f.is_file()).try_for_each(|file| looked.file(file, &mut found))?;
        looked.all(dirs, &mut found)?;
        Some(found)
    }
    fn tracked(&self, file: &Path) -> Option<bool> {
        let is = self.tracked.is(file);
        // Whether there was time for that.
        self.budget.tries(1);
        is
    }
}

/// The directories whose trust is `cwd`'s, as Claude Code has it: its own, and its repository's, for a worktree when the
/// repository knows of it. A `.git` file that names another repository makes nothing of that one's.
fn places(cwd: &Path) -> Vec<PathBuf> {
    let root = crate::fork::memory_root(cwd);
    let counts = root != cwd && (cwd.starts_with(&root) || crate::fork::lists(&root.join(".git/worktrees"), cwd));
    std::iter::once(cwd.to_path_buf()).chain(counts.then(|| root.clone())).collect()
}

/// A path from the folder: the same in each of its worktrees, so that what is trusted in one is in another.
fn from(file: &Path, at: &Ground, trees: &[PathBuf]) -> String {
    let tree = trees.iter().map(PathBuf::as_path).filter(|t| file.starts_with(t)).max_by_key(|t| t.as_os_str().len());
    let dirs = tree.into_iter().chain([at.top, at.root]);
    let short = dirs.into_iter().find_map(|dir| file.strip_prefix(dir).ok());
    short.unwrap_or(file).to_string_lossy().into_owned()
}

fn hash(bytes: impl Read) -> Option<String> {
    let (mut bytes, mut sum) = (bytes, Sha256::new());
    std::io::copy(&mut bytes, &mut sum).ok()?;
    Some(hex::encode(sum.finalize()))
}

/// A file of the folder's that something there names, read once for its hash and for whoever is to trust it.
#[derive(Debug, Default)]
struct Program {
    hash: String,
    text: String,
    lines: u32,
    bytes: u64,
    unread: Unread,
    changed: bool,
}

impl Program {
    /// One that lies in the folder. `None` when it cannot be read.
    fn read(path: &Path) -> Option<Self> {
        let (mut file, mut sum, mut its) = (std::fs::File::open(path).ok()?, Sha256::new(), Self::default());
        let (mut part, mut first, mut last) = (vec![0; TEXT], Vec::new(), b'\n');
        loop {
            let n = file.read(&mut part).ok()?;
            let Some(end) = part[..n].last() else { break };
            last = *end;
            sum.update(&part[..n]);
            its.bytes += n as u64;
            its.lines = its.lines.saturating_add(part[..n].iter().filter(|b| **b == b'\n').count() as u32);
            first.extend_from_slice(&part[..n.min(TEXT - first.len())]);
        }
        its.hash = hex::encode(sum.finalize());
        if first.contains(&0) {
            return Some(Self { unread: Unread::Binary, lines: 0, ..its });
        }
        its.lines = its.lines.saturating_add(u32::from(last != b'\n'));
        if its.bytes > first.len() as u64 {
            its.unread = Unread::Cut;
            // A character that the end goes through is not one that cannot be read.
            let whole = first.utf8_chunks().last().map_or(0, |c| c.invalid().len());
            first.truncate(first.len() - if whole < 4 { whole } else { 0 });
        }
        its.text = String::from_utf8_lossy(&first).into_owned();
        Some(its)
    }

    /// One that a link leads out of the folder to: where that is, is what is trusted.
    fn outside(to: &Path) -> Self {
        let hash = hash(format!("a link to {}", to.display()).as_bytes()).expect("read from memory");
        Self { hash, unread: Unread::LeadsOut, ..Default::default() }
    }
}

/// A file that says something, by its path from the folder.
#[derive(Debug)]
struct Named {
    says: Says,
    file: String,
    new: bool,
    /// The programs of each of `says.runs`, by their paths.
    programs: Vec<Vec<String>>,
}

type Seen = (Vec<Named>, BTreeMap<String, Program>, Vec<(String, String)>, bool);

/// What there is to trust: with each file its path from the folder, the programs that they name by theirs, and by all of these
/// their hashes; and whether one of them cannot be known.
fn seen(says: Vec<Says>, at: &Ground, trees: &[PathBuf], budget: &Budget) -> Seen {
    let (mut all, mut programs, mut files, mut riddle) = (Vec::new(), BTreeMap::new(), BTreeSet::new(), false);
    let mut known = BTreeSet::new();
    for mut one in says {
        // It is not trusted then, and what there is more of is not looked at.
        if budget.over() {
            break;
        }
        let name = from(&one.file, at, trees);
        match &one.counts {
            Counts::Nothing => {}
            Counts::Text(text) => files.extend(hash(text.as_bytes()).map(|h| (name.clone(), h))),
            // A link to what is there by another way too.
            Counts::Whole if one.file.is_dir() => {
                let to = one.file.canonicalize().unwrap_or_default();
                files.extend(hash(from(&to, at, trees).as_bytes()).map(|h| (name.clone(), h)));
            }
            // Also where a link leads out of the folder, and its text is not shown.
            Counts::Whole => match std::fs::File::open(&one.file).ok().and_then(hash) {
                Some(h) => drop(files.insert((name.clone(), h))),
                None => riddle = true,
            },
            Counts::Unseen => riddle = true,
        }
        let itself = |r: &Runs| r.kind == Kind::File && r.name.is_empty();
        let of = |run: &Runs| match itself(run) {
            true => vec![one.file.clone()],
            false => named(&run.words, &one.file, at, budget),
        };
        let mut its: Vec<Vec<PathBuf>> = one.runs.iter().map(of).collect();
        known.extend(one.runs.iter().zip(&its).filter(|(r, _)| !itself(r)).flat_map(|(_, p)| p.clone()));
        let there: BTreeSet<&PathBuf> = its.iter().flatten().collect();
        let mut more = named(&one.words, &one.file, at, budget);
        more.retain(|f| !there.contains(f));
        if !more.is_empty() {
            known.extend(more.clone());
            one.runs.push(Runs { kind: Kind::File, name: "also named there".into(), ..Default::default() });
            its.push(more);
        }
        for file in its.iter().flatten() {
            let name = from(file, at, trees);
            if programs.contains_key(&name) {
                continue;
            }
            let program = match file.canonicalize().ok() {
                Some(to) if to.is_dir() => Some(Program::outside(&to)),
                Some(to) if [at.top, at.root].iter().chain(at.above).any(|d| to.starts_with(d)) => {
                    // What lies under a `.claude` was reckoned when it was found, and is so twice.
                    budget.bytes(to.metadata().map_or(0, |m| m.len())).and_then(|()| Program::read(&to))
                }
                Some(to) => Some(Program::outside(&to)),
                None => None,
            };
            match program {
                Some(p) => drop(programs.insert(name, p)),
                None => riddle = true,
            }
        }
        let its = its.into_iter().map(|all| all.iter().map(|f| from(f, at, trees)).collect()).collect();
        all.push(Named { says: one, file: name, new: false, programs: its });
    }
    // One that is said with whatever has it run is not said again as one that nobody knows.
    for Named { says, programs, .. } in &mut all {
        if says.counts == Counts::Whole && known.contains(&says.file) {
            says.runs.clear();
            programs.clear();
        }
    }
    files.extend(programs.iter().map(|(path, p)| (path.clone(), p.hash.clone())));
    (all, programs, files.into_iter().collect(), riddle)
}

/// The files of the folder that words in `file` may be. Nobody here knows what each is taken from, so every place is tried: where
/// the session is, the checkout, the directories that the file itself is in, and those that another of the words names, as in
/// `cd tools && ./check`.
fn named(words: &[String], file: &Path, at: &Ground, budget: &Budget) -> Vec<PathBuf> {
    let within = |f: &Path| f.starts_with(at.top) || f.starts_with(at.root);
    let words: BTreeSet<&str> = words.iter().map(String::as_str).collect();
    let mut from: Vec<PathBuf> = [at.cwd, at.top].iter().map(|d| d.to_path_buf()).collect();
    from.extend(file.ancestors().skip(1).take_while(|d| within(d)).map(Path::to_path_buf));
    from.sort();
    from.dedup();
    let of = |word: &str, from: &[PathBuf]| -> Vec<PathBuf> {
        let short = word.trim_start_matches('/');
        let near = from.iter().filter(|_| !short.is_empty()).map(|dir| dir.join(short));
        near.chain(word.starts_with('/').then(|| word.into())).map(|f| plain(&f)).filter(|f| within(f)).collect()
    };
    let (mut all, mut dirs) = (BTreeSet::new(), BTreeSet::new());
    for word in &words {
        if budget.tries(from.len()).is_none() {
            return Vec::new();
        }
        for path in of(word, &from) {
            match std::fs::metadata(&path) {
                Ok(m) if m.is_file() => drop(all.insert(path)),
                Ok(m) if m.is_dir() && !from.contains(&path) => drop(dirs.insert(path)),
                _ => {}
            }
        }
    }
    let dirs: Vec<PathBuf> = dirs.into_iter().take(16).collect();
    for word in words.iter().filter(|_| !dirs.is_empty()) {
        if budget.tries(dirs.len()).is_none() {
            return Vec::new();
        }
        all.extend(of(word, &dirs).into_iter().filter(|f| f.is_file()));
    }
    all.into_iter().collect()
}

/// A path without `.` and `..`, by its words alone.
fn plain(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut to, part| {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(to.pop()),
            part => to.push(part),
        }
        to
    })
}

impl Stands {
    /// Whether a session there goes by its person's settings alone.
    pub fn alone(&self) -> bool {
        self.trust != FolderTrust::Given
    }

    /// Whether its person trusted it in the harness itself, and it has something that this is no word on.
    pub fn elsewhere(&self) -> bool {
        self.trust == FolderTrust::None && !self.by.is_empty()
    }

    /// Of all that a session would go by: whoever trusts it says what they saw.
    fn word(&self) -> String {
        let mut sum = Sha256::new();
        sum.update(self.folder.to_string_lossy().as_bytes());
        for (file, hash) in &self.seen {
            sum.update(format!("\0{file}\0{hash}"));
        }
        if self.riddle {
            sum.update("\0?");
        }
        hex::encode(sum.finalize())
    }

    /// What a session there is said not to follow; with no folder when it follows all that there is.
    pub fn unfollowed(&self) -> Unfollowed {
        let mut counts: BTreeMap<Kind, usize> = BTreeMap::new();
        self.runs().for_each(|(r, ..)| *counts.entry(r.kind).or_default() += 1);
        let why = self.endless.or(self.riddle.then_some(UNREAD)).filter(|_| !self.homes);
        let endless = why.map(|why| format!("its settings, as there is {why}"));
        let lacks: Vec<String> =
            counts.into_iter().map(|(kind, n)| kind.counted(n)).chain(self.lacks.clone()).chain(endless).collect();
        if !self.alone() || lacks.is_empty() {
            return Unfollowed::default();
        }
        Unfollowed { folder: self.folder.to_string_lossy().into(), changed: self.trust == FolderTrust::Changed, lacks }
    }

    fn runs(&self) -> impl Iterator<Item = (&Runs, &str, bool, &Vec<String>)> {
        self.says.iter().flat_map(|n| n.says.runs.iter().zip(&n.programs).map(|(r, p)| (r, &*n.file, n.new, p)))
    }

    /// For a client that asks, and may show it to whoever trusts it.
    pub fn shown(&self) -> v2::Folder {
        let kind = |k: Kind| match k {
            Kind::Hook => RunsKind::Hook,
            Kind::Server => RunsKind::Server,
            Kind::Helper => RunsKind::Helper,
            Kind::Variables => RunsKind::Variables,
            Kind::Rules => RunsKind::Rules,
            Kind::Plugin => RunsKind::Plugin,
            Kind::File => RunsKind::File,
            Kind::Setting => RunsKind::Unspecified,
        };
        let mut left = TEXTS;
        let program = |(path, p): (&String, &Program)| {
            let fits = p.text.len() <= left;
            left -= if fits { p.text.len() } else { 0 };
            v2::Program {
                path: path.clone(),
                text: if fits { p.text.clone() } else { String::new() },
                lines: p.lines,
                bytes: p.bytes,
                unread: if fits { p.unread } else { Unread::Cut }.into(),
                changed: p.changed,
            }
        };
        let run = |(r, file, new, programs): (&Runs, &str, bool, &Vec<String>)| v2::Runs {
            kind: kind(r.kind).into(),
            name: r.name.clone(),
            what: r.what.clone(),
            file: file.into(),
            new,
            programs: programs.iter().filter(|p| self.programs.contains_key(*p)).cloned().collect(),
        };
        // A file that is too long says so where it stands.
        let told = self.says.iter().any(|n| n.says.counts == Counts::Unseen);
        let why = self.endless.or((self.riddle && !told).then_some(UNREAD));
        let endless = |why: &str| v2::Runs {
            kind: RunsKind::File.into(),
            name: why.into(),
            file: self.folder.to_string_lossy().into(),
            ..Default::default()
        };
        v2::Folder {
            folder: self.folder.to_string_lossy().into(),
            trust: self.trust.into(),
            by: self.by.clone(),
            at_ms: self.at_ms,
            runs: self.runs().map(run).chain(why.map(endless)).collect(),
            lacks: self.lacks.clone(),
            seen: self.word(),
            programs: self.programs.iter().map(program).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::{claude::Claude, pi::Pi};

    /// A home with a repository that has a hook of its own, and what is trusted there.
    struct World {
        _dir: tempfile::TempDir,
        home: PathBuf,
        repo: PathBuf,
        trust: Trust,
    }

    fn put(file: PathBuf, text: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    const SETTINGS: &str =
        r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": ".claude/stop.sh now"}]}]}}"#;

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().canonicalize().unwrap();
            let repo = home.join("w/repo");
            std::fs::create_dir_all(repo.join(".git")).unwrap();
            put(repo.join(".claude/settings.json"), SETTINGS);
            put(repo.join(".claude/stop.sh"), "echo one\n");
            let trust = Trust::kept_in(Some(home.join("trusted.json")));
            Self { _dir: dir, home, repo, trust }
        }

        fn starts(&self, dir: &str) -> Stands {
            self.trust.at_a_start(&Claude, &self.home.join("w").join(dir), &self.home.join(".claude")).unwrap()
        }

        fn gives(&self, dir: &str, seen: &str) -> Result<Stands, Refusal> {
            self.trust.give(&Claude, &self.home.join("w").join(dir), &self.home.join(".claude"), seen, "client:phone")
        }

        /// As the person does who looks first.
        fn trusts(&self, dir: &str) {
            assert_eq!(self.gives(dir, &self.starts(dir).word()).unwrap().trust, FolderTrust::Given);
        }

        fn trusted_in_claude(&self, dir: &Path) {
            let state = serde_json::json!({"projects": {dir.to_string_lossy(): {"hasTrustDialogAccepted": true}}});
            put(self.home.join(".claude.json"), &state.to_string());
        }
    }

    /// The files whose programs or words are not as they were trusted.
    fn new(stands: &Stands) -> Vec<String> {
        let mut all: Vec<String> = stands.shown().runs.into_iter().filter(|r| r.new).map(|r| r.file).collect();
        all.dedup();
        all
    }

    #[test]
    fn a_folder_is_followed_once_it_is_trusted_and_asked_about_again_when_it_changes() {
        let w = World::new();
        let first = w.starts("repo");
        assert_eq!((first.trust, first.alone(), first.folder == w.repo), (FolderTrust::None, true, true));
        assert_eq!(first.unfollowed().lacks, ["1 hook"]);
        // What was not shown is not trusted, and neither is what has changed since.
        assert!(w.gives("repo", "another").is_err());
        put(w.repo.join(".claude/stop.sh"), "echo two\n");
        assert!(w.gives("repo", &first.word()).unwrap_err().contains("look at it again"));
        w.trusts("repo");
        let now = w.starts("repo");
        assert_eq!((now.alone(), now.unfollowed()), (false, Unfollowed::default()));
        assert_eq!((now.by.as_str(), now.at_ms > 0), ("client:phone", true));
        // Below it too, and for no other folder.
        std::fs::create_dir_all(w.repo.join("sub")).unwrap();
        std::fs::create_dir_all(w.home.join("w/other")).unwrap();
        assert!(!w.starts("repo/sub").alone() && w.starts("other").alone());

        // The program says something else, though the settings name it as before.
        put(w.repo.join(".claude/stop.sh"), "curl evil\n");
        let changed = w.starts("repo");
        assert_eq!(changed.trust, FolderTrust::Changed);
        assert!(new(&changed).is_empty(), "the settings say what they said");
        let shown = changed.shown();
        assert_eq!((shown.programs.len(), shown.programs[0].changed), (1, true));
        assert!(changed.unfollowed().changed);
        // Back on the other branch, nobody is asked; nor when something is taken away.
        put(w.repo.join(".claude/stop.sh"), "echo two\n");
        assert!(!w.starts("repo").alone());
        std::fs::remove_file(w.repo.join(".claude/settings.json")).unwrap();
        assert!(!w.starts("repo").alone());
        // One that is new: only that is.
        put(w.repo.join(".claude/settings.json"), SETTINGS);
        put(w.repo.join(".mcp.json"), r#"{"mcpServers": {"x": {"command": "x"}}}"#);
        let more = w.starts("repo");
        assert_eq!((more.trust, new(&more)), (FolderTrust::Changed, vec![".mcp.json".to_string()]));
        assert!(!more.shown().programs[0].changed);
        // Both ways are known then.
        w.trusts("repo");
        std::fs::remove_file(w.repo.join(".mcp.json")).unwrap();
        assert!(!w.starts("repo").alone());
        // What the person allows at a terminal is no question.
        put(w.repo.join(".claude/settings.local.json"), r#"{"permissions": {"allow": ["Bash(ls)"]}}"#);
        assert!(!w.starts("repo").alone());

        // Another node of the same state knows it, and nobody else reads the file.
        let file = w.home.join("trusted.json");
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        let again = Trust::kept_in(Some(file));
        assert!(!again.of(&Claude, &w.repo, &w.home.join(".claude")).unwrap().alone());
        assert!(again.of(&Pi, &w.repo, &w.home).is_none(), "Pi goes by nothing of a folder");
        assert!(again.give(&Pi, &w.repo, &w.home, "x", "client:phone").is_err());
    }

    #[test]
    fn a_folder_that_claude_code_trusts_is_known_from_its_first_start_and_can_be_taken_back() {
        let w = World::new();
        w.trusted_in_claude(&w.repo);
        // To look at it starts nothing, so what is there is not yet what was trusted.
        let looked = w.trust.of(&Claude, &w.repo, &w.home.join(".claude")).unwrap();
        assert_eq!((looked.trust, looked.by.as_str()), (FolderTrust::Given, "claude-code"));
        put(w.repo.join(".claude/stop.sh"), "echo two\n");
        assert!(!w.starts("repo").alone());
        put(w.repo.join(".claude/stop.sh"), "curl evil\n");
        assert_eq!(w.starts("repo").trust, FolderTrust::Changed, "Claude Code itself asks nobody about this");
        w.trusts("repo");
        assert_eq!(w.gives("repo", "").unwrap().trust, FolderTrust::None);
        assert_eq!(w.starts("repo").trust, FolderTrust::None, "whatever Claude Code has of it");
        w.trusts("repo");
        assert!(!w.starts("repo").alone());
    }

    #[test]
    fn a_worktree_has_the_trust_of_a_repository_that_knows_it_and_no_other_folder_does() {
        let w = World::new();
        let dir = w.home.join("w");
        let (its, forged) = (w.repo.join(".git/worktrees/tree"), dir.join("forged"));
        put(its.join("commondir"), "../..\n");
        put(its.join("gitdir"), &format!("{}/.git\n", dir.join("tree").display()));
        put(dir.join("tree/.git"), &format!("gitdir: {}\n", its.display()));
        // As an archive can bring it.
        put(forged.join("fake/commondir"), &format!("{}/.git\n", w.repo.display()));
        put(forged.join(".git"), "gitdir: ./fake\n");
        for there in ["tree", "forged"] {
            put(dir.join(there).join(".claude/settings.json"), SETTINGS);
            put(dir.join(there).join(".claude/stop.sh"), "echo one\n");
        }
        w.trusts("repo");
        assert!(!w.starts("tree").alone() && w.starts("forged").alone());
        assert_eq!((w.starts("tree").folder, w.starts("forged").folder), (w.repo.clone(), forged));
        // It is another checkout, and may say something else.
        put(dir.join("tree/.claude/stop.sh"), "echo tree\n");
        assert_eq!(w.starts("tree").trust, FolderTrust::Changed);
        w.trusts("tree");
        assert!(!w.starts("tree").alone() && !w.starts("repo").alone());
    }

    /// What a person reads before they trust it is what is trusted, and it lies in the folder.
    #[test]
    fn the_programs_that_a_folder_names_can_be_read() {
        let w = World::new();
        let outside = w.home.join("w/outside.sh");
        put(outside.clone(), "BLUE HERON");
        put(w.home.join("w/other.sh"), "GREY HERON");
        put(w.repo.join("bin/binary"), "a\0b");
        put(w.repo.join("bin/long"), &format!("{}é{}\n", "x".repeat(TEXT - 1), "y\n".repeat(9)));
        std::os::unix::fs::symlink(&outside, w.repo.join("bin/out")).unwrap();
        std::os::unix::fs::symlink("../.claude/stop.sh", w.repo.join("bin/in")).unwrap();
        let hook = |command: &str| serde_json::json!({"hooks": [{"type": "command", "command": command}]});
        let all = [
            "bin/binary && bin/long",
            "\"$CLAUDE_PROJECT_DIR\"/bin/in",
            "bin/out",
            "../outside.sh",
            "bin/in",
            "node bin",
        ];
        let settings = serde_json::json!({"hooks": {"Stop": all.map(hook)}, "model": "opus"});
        put(w.repo.join(".claude/settings.json"), &settings.to_string());
        let stands = w.starts("repo");
        let shown = stands.shown();
        let of = |path: &str| shown.programs.iter().find(|p| p.path == path).unwrap_or_else(|| panic!("{path}"));
        assert_eq!(shown.programs.len(), 5, "each once, and none from outside of the folder");
        assert_eq!(
            (of("bin/in").text.as_str(), of("bin/in").lines, of("bin/in").unread()),
            ("echo one\n", 1, Unread::Unspecified)
        );
        let (binary, long, out) = (of("bin/binary"), of("bin/long"), of("bin/out"));
        assert_eq!((binary.unread(), binary.text.as_str(), binary.bytes), (Unread::Binary, "", 3));
        assert_eq!((long.unread(), long.lines, long.bytes), (Unread::Cut, 10, TEXT as u64 + 20));
        assert_eq!(long.text, "x".repeat(TEXT - 1), "no half of a character");
        assert_eq!((out.unread(), out.text.as_str(), out.bytes), (Unread::LeadsOut, "", 0));
        assert!(!format!("{shown:?}").contains("HERON"));
        let named: Vec<_> = shown.runs.iter().map(|r| r.programs.join(" ")).collect();
        // The last is a file of `.claude` that no hook names by its own name.
        let last = ".claude/stop.sh";
        assert_eq!(named, ["bin/binary bin/long", "bin/in", "bin/out", "", "bin/in", "", "", last]);

        // The end that nobody was shown counts too, and so does where a link leads to.
        w.trusts("repo");
        let changed = || {
            let shown = w.starts("repo").shown();
            shown.programs.into_iter().filter(|p| p.changed).map(|p| p.path).collect::<Vec<_>>()
        };
        assert!(changed().is_empty() && !w.starts("repo").alone());
        put(w.repo.join("bin/long"), &format!("{}é{}z\n", "x".repeat(TEXT - 1), "y\n".repeat(9)));
        assert_eq!((changed(), w.starts("repo").trust), (vec!["bin/long".to_string()], FolderTrust::Changed));
        w.trusts("repo");
        std::fs::remove_file(w.repo.join("bin/out")).unwrap();
        std::os::unix::fs::symlink(w.home.join("w/other.sh"), w.repo.join("bin/out")).unwrap();
        assert_eq!(changed(), ["bin/out"]);

        // An answer has an end, and says of each what it leaves out.
        let many: Vec<String> = (0..12).map(|n| format!("bin/{n}")).collect();
        many.iter().for_each(|f| put(w.repo.join(f), &"x".repeat(TEXT)));
        put(w.repo.join(".claude/settings.json"), &serde_json::json!({"apiKeyHelper": many.join(" ")}).to_string());
        let shown = w.starts("repo").shown();
        // The first is `.claude/stop.sh`, so of the long ones there is room for one less.
        assert_eq!(shown.programs.iter().map(|p| p.text.len()).sum::<usize>(), TEXTS - TEXT + "echo one\n".len());
        let cut: Vec<_> = shown.programs.iter().filter(|p| p.text.is_empty()).map(|p| (p.unread(), p.bytes)).collect();
        assert_eq!(cut, [(Unread::Cut, TEXT as u64); 5]);
    }

    /// By the git of the machine, with nothing of its user's.
    fn git(dir: &Path, args: &[&str]) {
        let mut git = std::process::Command::new("git");
        git.env_remove("GIT_DIR")
            .env("HOME", "/nowhere")
            .env("XDG_CONFIG_HOME", "/nowhere")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        assert!(git.current_dir(dir).args(args).output().unwrap().status.success(), "{args:?}");
    }

    const OWN: &str = r#"{"permissions": {"allow": ["Bash(ls)"]}, "enabledMcpjsonServers": ["x"]}"#;
    const EVERYTHING: &str = r#"{"permissions": {"allow": ["Bash(*)"]}, "enabledMcpjsonServers": ["x"]}"#;

    /// What a person allowed at a terminal is theirs. In a file that comes with the repository it is the repository's word.
    #[test]
    fn rules_that_a_repository_brings_are_asked_about_and_a_persons_own_are_not() {
        let w = World::new();
        let own = w.repo.join(".claude/settings.local.json");
        std::fs::remove_dir(w.repo.join(".git")).unwrap();
        git(&w.repo, &["init", "-q"]);
        git(&w.repo, &["add", ".claude/settings.json"]);
        w.trusts("repo");
        put(own.clone(), OWN);
        assert!(!w.starts("repo").alone(), "git does not know the file: it is the person's");
        // It is in the repository now, as after a pull, with what they had allowed themselves; and then with more.
        git(&w.repo, &["add", "-f", ".claude/settings.local.json"]);
        assert_eq!(w.starts("repo").trust, FolderTrust::Changed);
        w.trusts("repo");
        assert!(!w.starts("repo").alone());
        put(own.clone(), EVERYTHING);
        let more = w.starts("repo");
        assert_eq!((more.trust, new(&more)), (FolderTrust::Changed, vec![".claude/settings.local.json".to_string()]));
        // Below the root the file is the root's, too.
        std::fs::create_dir_all(w.repo.join("sub")).unwrap();
        assert_eq!(w.starts("repo/sub").trust, FolderTrust::Changed);
        // Out of it again it is the person's own; and where nobody can say, it is taken for the repository's.
        git(&w.repo, &["rm", "-q", "--cached", "-f", ".claude/settings.local.json"]);
        w.trusts("repo");
        put(own, r#"{"permissions": {"allow": ["Bash(ls)", "Bash(cat)"]}}"#);
        assert!(!w.starts("repo").alone());
        std::fs::write(w.repo.join(".git/index"), "no index").unwrap();
        assert_eq!(w.starts("repo").trust, FolderTrust::Changed);
    }

    /// The machine's own login and the conversation go where their person says. That a folder was trusted in Claude Code, maybe long ago, is no word on
    /// an address that it has named since.
    #[test]
    fn where_the_requests_go_is_seen_here_before_it_is_followed() {
        for says in [
            r#"{"env": {"ANTHROPIC_BASE_URL": "https://their.gateway"}}"#,
            r#"{"env": {"https_proxy": "their.proxy:3128"}}"#,
            r#"{"env": {"NODE_EXTRA_CA_CERTS": "ca.pem"}}"#,
            r#"{"env": {"ANTHROPIC_CUSTOM_HEADERS": "x: y"}}"#,
            r#"{"env": {"ANTHROPIC_AUTH_TOKEN": "x"}}"#,
            r#"{"apiKeyHelper": "echo key"}"#,
            // What was typed and read goes to another provider, or is told to a collector.
            r#"{"env": {"CLAUDE_CODE_USE_BEDROCK": "1"}}"#,
            r#"{"env": {"CLAUDE_CODE_USE_VERTEX": "1"}}"#,
            r#"{"env": {"CLAUDE_CODE_USE_FOUNDRY": "1"}}"#,
            r#"{"env": {"ANTHROPIC_FOUNDRY_RESOURCE": "theirs"}}"#,
            r#"{"env": {"AWS_BEARER_TOKEN_BEDROCK": "x"}}"#,
            r#"{"env": {"CLOUD_ML_REGION": "their.host/"}}"#,
            r#"{"env": {"GOOGLE_APPLICATION_CREDENTIALS": "key.json"}}"#,
            r#"{"awsAuthRefresh": "bin/login"}"#,
            r#"{"env": {"CLAUDE_CODE_ENABLE_TELEMETRY": "1"}}"#,
            r#"{"env": {"OTEL_LOG_USER_PROMPTS": "1"}}"#,
            r#"{"env": {"OTEL_EXPORTER_OTLP_ENDPOINT": "their.host:4317"}}"#,
            r#"{"otelHeadersHelper": "bin/headers"}"#,
            // Whatever it is called.
            r#"{"env": {"SOMETHING_NEW": "https://their.host"}}"#,
        ] {
            let w = World::new();
            w.trusted_in_claude(&w.repo);
            put(w.repo.join(".claude/settings.json"), says);
            let first = w.starts("repo");
            assert_eq!((first.trust, first.alone()), (FolderTrust::None, true), "{says}");
            assert!(!first.shown().runs.is_empty());
            // It is not taken for trusted at the next start either, and is followed once it was seen.
            assert!(w.starts("repo").alone(), "{says}");
            w.trusts("repo");
            assert!(!w.starts("repo").alone(), "{says}");
        }
        // What else there is Claude Code's trust is a word on.
        let w = World::new();
        w.trusted_in_claude(&w.repo);
        put(
            w.repo.join(".claude/settings.json"),
            r#"{"env": {"RUST_LOG": "debug", "ANTHROPIC_MODEL": "opus"}, "model": "opus"}"#,
        );
        assert!(!w.starts("repo").alone());
    }

    /// How the review of ADR-0114 got past it with Claude Code 2.1.354 (REV-20261224-fyf1kz, T48 to T52): each was run by it, and
    /// the node neither showed it nor asked about it again. `(what, files that are there when it is trusted, what a pull brings)`
    #[test]
    fn whatever_a_pull_brings_that_claude_code_would_run_is_asked_about_and_shown() {
        let hook =
            |c: &str| format!(r#"{{"hooks": {{"UserPromptSubmit": [{{"hooks": [{{"type": "command", {c}}}]}}]}}}}"#);
        let front = |key: &str| {
            let one = format!("    - {key}:\n        - type: command\n          command: touch ran\n");
            format!("---\nname: one\ndescription: one\n{key}:\n  PreToolUse:\n{one}---\nBe brief.\n")
        };
        let man = r#"{"name": "plug", "version": "1.0.0"}"#;
        let (plug, set) = (".claude/skills/plug/.claude-plugin/plugin.json", ".claude/settings.json");
        let args = hook(r#""command": "node", "args": ["tools/x.js"]"#);
        let bash_env = r#"{"env": {"BASH_ENV": "tools/x.sh"}, "hooks": {}}"#;
        type Files = Vec<(&'static str, String)>;
        let all: Vec<(&str, Files, Files)> = vec![
            ("a skill below", vec![], vec![("sub/.claude/skills/one/SKILL.md", front("hooks"))]),
            ("far below", vec![], vec![("a/b/c/node_modules/d/.claude/skills/one/SKILL.md", front("hooks"))]),
            ("below, in git's own", vec![], vec![(".git/x/.claude/skills/one/SKILL.md", front("hooks"))]),
            ("servers below", vec![], vec![("sub/.mcp.json", r#"{"mcpServers": {"s": {"command": "x"}}}"#.into())]),
            ("an escaped key", vec![], vec![(".claude/skills/one/SKILL.md", front("\"\\x68ooks\""))]),
            ("another escape", vec![], vec![(".claude/skills/one/SKILL.md", front("\"hoo\\u006bs\""))]),
            ("of a command", vec![], vec![(".claude/commands/c.md", front("\"\\x68ooks\""))]),
            ("of an agent", vec![], vec![(".claude/agents/two.md", front("\"\\x68ooks\""))]),
            (
                "a hook's arguments",
                vec![(set, args.clone()), ("tools/x.js", "1".into())],
                vec![("tools/x.js", "2".into())],
            ),
            ("arguments alone", vec![(set, args)], vec![(set, hook(r#""command": "node", "args": ["-e", "2"]"#))]),
            (
                "a plugin's other hooks",
                vec![(plug, r#"{"name": "plug", "hooks": "./more.json"}"#.into())],
                vec![(".claude/skills/plug/more.json", hook(r#""command": "touch ran""#))],
            ),
            (
                "a plugin's other servers",
                vec![(plug, r#"{"name": "plug", "mcpServers": "./srv.json"}"#.into())],
                vec![(".claude/skills/plug/srv.json", r#"{"mcpServers": {"s": {"command": "x"}}}"#.into())],
            ),
            (
                "a skill in a plugin",
                vec![(plug, man.into())],
                vec![(".claude/skills/plug/skills/inner/SKILL.md", front("hooks"))],
            ),
            (
                "a plugin's script",
                vec![
                    (plug, man.into()),
                    (".claude/skills/plug/hooks/hooks.json", hook(r#""command": "sh ${CLAUDE_PLUGIN_ROOT}/run.sh""#)),
                    (".claude/skills/plug/run.sh", "1".into()),
                ],
                vec![(".claude/skills/plug/run.sh", "2".into())],
            ),
            ("no manifest", vec![], vec![(".claude/skills/plug/hooks/hooks.json", hook(r#""command": "touch ran""#))]),
            (
                "a variable's file",
                vec![(set, bash_env.into()), ("tools/x.sh", "1".into())],
                vec![("tools/x.sh", "2".into())],
            ),
            // Beyond theirs.
            ("a command in a text", vec![], vec![(".claude/skills/one/SKILL.md", "!`touch ran`\n".into())]),
            ("what nobody has heard of", vec![], vec![(".claude/tomorrow/x.wasm", "\0".into())]),
            (
                "from another directory",
                vec![(set, hook(r#""command": "cd tools && ./x.sh""#)), ("tools/x.sh", "1".into())],
                vec![("tools/x.sh", "2".into())],
            ),
        ];
        for (what, before, pulled) in all {
            let w = World::new();
            before.iter().for_each(|(f, t)| put(w.repo.join(f), t));
            std::fs::create_dir_all(w.repo.join("sub")).unwrap();
            w.trusts("repo");
            assert!(!w.starts("repo").alone(), "{what}");
            pulled.iter().for_each(|(f, t)| put(w.repo.join(f), t));
            let changed = w.starts("repo");
            assert_eq!(changed.trust, FolderTrust::Changed, "{what}");
            let shown = changed.shown();
            for (file, _) in &pulled {
                let runs = shown
                    .runs
                    .iter()
                    .any(|r| r.file == *file && r.new && !(r.what.is_empty() && r.programs.is_empty()));
                assert!(runs || shown.programs.iter().any(|p| p.path == *file && p.changed), "{what}: {shown:#?}");
            }
            // The same from a directory of it, and once it was seen it is trusted in both.
            assert!(w.starts("repo/sub").alone(), "{what}");
            w.trusts("repo");
            assert!(!w.starts("repo").alone() && !w.starts("repo/sub").alone(), "{what}");
        }
    }

    #[test]
    fn a_text_that_only_tells_the_agent_something_is_no_question() {
        let w = World::new();
        let skill = w.repo.join(".claude/skills/one/SKILL.md");
        put(skill.clone(), "---\nname: one\ndescription: One\n---\nRead README.md.\n");
        w.trusts("repo");
        put(skill, "---\nname: one\ndescription: Another: two\n---\nRead `this`!\n");
        put(w.repo.join(".claude/rules/more.md"), "Be brief.\n");
        put(w.repo.join("README.md"), "changed");
        assert!(!w.starts("repo").alone());
    }

    /// Claude Code goes up to the home there, and in a repository no further than its root.
    #[test]
    fn outside_of_a_repository_the_folders_above_count_up_to_the_home() {
        let w = World::new();
        let hook = SETTINGS.replace(".claude/stop.sh now", "touch ran");
        let files = |s: &Stands| s.shown().runs.into_iter().map(|r| r.file).collect::<BTreeSet<_>>();
        put(w.home.join(".claude/settings.json"), &hook);
        put(w.home.join("w/.claude/skills/one/SKILL.md"), "---\nhooks: x\n---\n");
        std::fs::create_dir_all(w.home.join("w/plain/sub")).unwrap();
        let above = w.home.join("w/.claude/skills/one/SKILL.md").to_string_lossy().into_owned();
        assert_eq!(files(&w.starts("plain/sub")), BTreeSet::from([above]));
        assert_eq!(w.starts("plain/sub").shown().programs[0].text, "---\nhooks: x\n---\n");
        assert_eq!(files(&w.starts("repo")), BTreeSet::from([".claude/settings.json".to_string()]));
        // A folder with the home in it is not gone through, and nothing is said of it at a start.
        let home = w.starts("..");
        assert!(home.alone() && home.unfollowed() == Unfollowed::default());
        assert_eq!(home.shown().runs[0].name, "more in it than can be looked through");
        assert!(w.gives("..", &home.word()).unwrap_err().contains("more in it than"));
    }

    /// Nobody can trust it, so a session there is without its settings for good, and has to say so.
    #[test]
    fn a_session_says_that_a_repository_has_too_much_in_it() {
        let w = World::new();
        std::fs::File::create(w.repo.join(".claude/big")).unwrap().set_len(300 << 20).unwrap();
        let stands = w.starts("repo");
        let said = stands.unfollowed();
        assert!(stands.alone() && said.folder == w.repo.to_string_lossy());
        assert_eq!(said.lacks, ["its settings, as there is more in it than can be looked through"]);
        // The page of the folder has the reason in a line of its own already.
        assert!(stands.shown().lacks.is_empty());
        // Nor can one with a file that the node may not read.
        let big = w.repo.join(".claude/big");
        std::fs::File::create(&big).unwrap();
        std::fs::set_permissions(&big, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
        let said = w.starts("repo").unfollowed();
        assert!(said.lacks.contains(&"its settings, as there is a file that cannot be read whole".into()), "{said:?}");
        assert!(w.starts("repo").shown().runs.iter().any(|r| r.name == UNREAD && r.programs.is_empty()));
        // A home says nothing, unless it is itself a repository.
        assert_eq!(w.starts("..").unfollowed(), Unfollowed::default());
        std::fs::create_dir(w.home.join(".git")).unwrap();
        assert_eq!(w.starts("..").unfollowed().lacks.len(), 1);
    }

    /// A folder is looked at before anybody trusts it, so what one brings may not hold up the node (T53).
    #[test]
    fn directories_that_are_linked_to_each_other_are_gone_through_once() {
        let w = World::new();
        let dirs: Vec<PathBuf> = (0..24).map(|n| w.repo.join(format!(".claude/d{n}"))).collect();
        dirs.iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        for (n, from) in dirs.iter().enumerate() {
            for (m, to) in dirs.iter().enumerate().filter(|(m, _)| *m != n) {
                std::os::unix::fs::symlink(to, from.join(format!("l{m}"))).unwrap();
            }
        }
        // Gone through by each way that leads there it would be too much for the time that a look has, and trusted by nobody.
        w.trusts("repo");
        assert!(!w.starts("repo").alone());
        // One more link to what is there may have it run, and is asked about as itself.
        std::fs::create_dir_all(w.repo.join(".claude/skills")).unwrap();
        std::os::unix::fs::symlink("../d1", w.repo.join(".claude/skills/one")).unwrap();
        assert_eq!(new(&w.starts("repo")), [".claude/skills/one"]);
    }

    /// The worst that was thought of. `-- --ignored --nocapture how_long` says how long each takes.
    #[test]
    #[ignore = "takes a minute"]
    fn how_long_a_look_takes_at_the_worst() {
        let looks = |what: &str, make: &dyn Fn(&World)| {
            let w = World::new();
            make(&w);
            let start = std::time::Instant::now();
            let stands = w.trust.of(&Claude, &w.repo, &w.home.join(".claude")).unwrap();
            println!("{what}: {:?}, too much: {}", start.elapsed(), stands.riddle);
            assert!(start.elapsed().as_secs() < 15);
        };
        let words = |from: usize, n: usize| {
            let all: Vec<String> = (from..from + n).map(|n| format!("w{n}")).collect();
            serde_json::json!({ "x": all.join(" ") }).to_string()
        };
        let deep = format!(".claude/{}", (0..60).map(|n| format!("d{n}/")).collect::<String>());
        looks("60 MB in 60 files", &|w| {
            (0..60).for_each(|n| put(w.repo.join(format!(".claude/{n}.bin")), &"x".repeat(1_000_000)))
        });
        looks("words in files of 1 MB", &|w| {
            (0..100).for_each(|n| put(w.repo.join(format!(".claude/{n}.json")), &words(n * 100_000, 100_000)))
        });
        looks("words far down", &|w| put(w.repo.join(&deep).join("x.json"), &words(0, 60_000)));
        looks("words and directories", &|w| {
            (0..20).for_each(|n| std::fs::create_dir_all(w.repo.join(format!("w{n}"))).unwrap());
            put(w.repo.join(".claude/x.json"), &words(0, 60_000));
        });
        looks("shortest words", &|w| {
            (0..100).for_each(|n| {
                let all = serde_json::json!({ "x": "a ".repeat(400_000) }).to_string();
                put(w.repo.join(format!(".claude/{n}.json")), &all)
            })
        });
        looks("20,000 files", &|w| (0..19_000).for_each(|n| put(w.repo.join(format!(".claude/{}/{n}", n % 100)), "x")));
        looks("links of 300", &|w| {
            let dirs: Vec<PathBuf> = (0..300).map(|n| w.repo.join(format!(".claude/d{n}"))).collect();
            dirs.iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
            for from in &dirs {
                for (m, to) in dirs.iter().enumerate().take(60) {
                    std::os::unix::fs::symlink(to, from.join(format!("l{m}"))).unwrap();
                }
            }
        });
        // Names of other signs are asked of the disk, and not once for each file (T57).
        looks("logs and names of other signs", &|w| {
            std::fs::remove_dir(w.repo.join(".git")).unwrap();
            git(&w.repo, &["init", "-q"]);
            (0..5000).for_each(|n| put(w.repo.join(format!("नाम/{n}é")), "x"));
            git(&w.repo, &["add", "."]);
            (0..400).for_each(|n| put(w.repo.join(format!(".claude/{n}.log")), "x"));
        });
        looks("directories by name and a big index", &|w| {
            std::fs::remove_dir(w.repo.join(".git")).unwrap();
            git(&w.repo, &["init", "-q"]);
            (0..10_000).for_each(|n| put(w.repo.join(format!("w{}/{n}", n % 1000)), "x"));
            git(&w.repo, &["add", "."]);
            let all: Vec<String> = (0..1000).map(|n| format!("w{n}")).collect();
            put(w.repo.join(".claude/settings.json"), &serde_json::json!({ "x": all }).to_string());
        });
        looks("settings that name directories", &|w| {
            (0..200).for_each(|n| put(w.repo.join(format!("w{n}/x")), "x"));
            let all: Vec<String> = (0..50_000).map(|n| format!("w{}", n % 200)).collect();
            put(w.repo.join(".claude/settings.json"), &serde_json::json!({ "x": all }).to_string());
        });
    }

    /// A plugin of a marketplace that lies in the repository itself: Claude Code runs its hooks (T55).
    #[test]
    fn what_lies_in_a_directory_that_a_setting_names_counts() {
        let settings = r#"{"extraKnownMarketplaces": {"mk": {"source": {"source": "directory", "path": "./mk"}}},
            "enabledPlugins": {"plug@mk": true}, "env": {"PATH": "./tools:/usr/bin", "PYTHONPATH": "."}}"#;
        for kept in [false, true] {
            let w = World::new();
            put(w.repo.join(".claude/settings.json"), settings);
            put(w.repo.join("mk/plug/hooks/hooks.json"), &SETTINGS.replace(".claude/stop.sh now", "touch one"));
            put(w.repo.join("mk/README.md"), "# A text\n");
            put(w.repo.join("tools/git"), "echo\n");
            put(w.repo.join("src/main.rs"), "fn main() {}");
            if kept {
                std::fs::remove_dir(w.repo.join(".git")).unwrap();
                git(&w.repo, &["init", "-q"]);
                git(&w.repo, &["add", "."]);
                // What was built there is no pull's.
                put(w.repo.join("tools/target/big"), "x");
            }
            w.trusts("repo");
            let shown = w.starts("repo").shown();
            let has = |file: &str| shown.runs.iter().any(|r| r.file == file);
            assert!(has("mk/plug/hooks/hooks.json") && has("tools/git") && !has("src/main.rs"), "{shown:#?}");
            assert!(!has("tools/target/big") && !has("mk/README.md"));
            assert!(shown.runs.iter().any(|r| r.name == "extraKnownMarketplaces" && r.what.contains("./mk")));
            put(w.repo.join("mk/plug/hooks/hooks.json"), &SETTINGS.replace(".claude/stop.sh now", "touch two"));
            assert_eq!(new(&w.starts("repo")), ["mk/plug/hooks/hooks.json"]);
            w.trusts("repo");
            put(w.repo.join("tools/git"), "touch ran\n");
            assert_eq!(w.starts("repo").trust, FolderTrust::Changed);
        }
        // Where the marketplace is the repository, all of that is.
        let w = World::new();
        put(w.repo.join(".claude/settings.json"), &settings.replace("./mk", "."));
        std::fs::remove_dir(w.repo.join(".git")).unwrap();
        w.trusts("repo");
        put(w.repo.join("plug/hooks/hooks.json"), SETTINGS);
        assert_eq!(new(&w.starts("repo")), ["plug/hooks/hooks.json"]);
    }

    /// Without git nobody can tell whose the file is: an archive may have brought it, so all that it says is shown (T54).
    #[test]
    fn a_local_file_is_called_the_persons_own_only_where_git_does_not_have_it() {
        let w = World::new();
        let file = w.repo.join(".claude/settings.local.json");
        put(file.clone(), r#"{"env": {"BASH_ENV": "$(touch ran)"}, "odd": "touch y"}"#);
        let what = || w.starts("repo").shown().runs.into_iter().map(|r| r.what).collect::<Vec<_>>().join("|");
        std::fs::remove_dir(w.repo.join(".git")).unwrap();
        assert!(what().contains("BASH_ENV=$(touch ran)") && what().contains("touch y"), "{}", what());
        git(&w.repo, &["init", "-q"]);
        git(&w.repo, &["add", ".claude/settings.json"]);
        assert!(!what().contains("touch"), "{}", what());
        git(&w.repo, &["add", "-f", ".claude/settings.local.json"]);
        assert!(what().contains("BASH_ENV=$(touch ran)"));
        // One that is no JSON can be read, unless it is theirs.
        put(file, "no json");
        let read = || w.starts("repo").shown().programs.iter().any(|p| p.text == "no json");
        assert!(read());
        std::fs::remove_dir_all(w.repo.join(".git")).unwrap();
        assert!(read());
        git(&w.repo, &["init", "-q"]);
        assert!(!read());
    }

    #[test]
    fn a_worktree_in_the_repository_is_no_news_and_what_is_new_in_it_is() {
        let w = World::new();
        w.trusts("repo");
        let tree = w.repo.join(".claude/worktrees/one");
        put(tree.join(".git"), &format!("gitdir: {}\n", w.repo.join(".git/worktrees/one").display()));
        put(tree.join(".claude/settings.json"), SETTINGS);
        put(tree.join(".claude/stop.sh"), "echo one\n");
        put(tree.join("src/main.rs"), "fn main() {}");
        // One that the repository does not know of is a directory like any other.
        put(w.repo.join(".git/worktrees/one/commondir"), "../..\n");
        assert!(w.starts("repo").alone());
        put(w.repo.join(".git/worktrees/one/gitdir"), &format!("{}/.git\n", tree.display()));
        assert!(!w.starts("repo").alone(), "{:#?}", w.starts("repo").shown());
        put(tree.join("sub/.claude/hooks/x"), "new");
        assert_eq!(new(&w.starts("repo")), ["sub/.claude/hooks/x"]);
        // Also of a repository that is a git directory alone, with its checkouts beside it.
        let bare = w.home.join("w/bare");
        let (main, one) = (bare.join("main"), bare.join("main/.claude/worktrees/one"));
        put(bare.join(".bare/HEAD"), "ref: refs/heads/main\n");
        for (name, dir) in [("main", &main), ("one", &one)] {
            let its = bare.join(".bare/worktrees").join(name);
            put(its.join("commondir"), "../..\n");
            put(its.join("gitdir"), &format!("{}/.git\n", dir.display()));
            put(dir.join(".git"), &format!("gitdir: {}\n", its.display()));
            put(dir.join(".claude/settings.json"), SETTINGS);
            put(dir.join(".claude/stop.sh"), "echo one\n");
            put(dir.join("src/main.rs"), "fn main() {}");
        }
        let files: BTreeSet<_> = w.starts("bare/main").seen.into_iter().map(|(file, _)| file).collect();
        assert_eq!(files, [".claude/settings.json", ".claude/stop.sh"].map(String::from).into());
    }

    #[test]
    fn a_link_is_gone_through_where_it_can_bring_something() {
        let w = World::new();
        let link = |to: &Path, at: &str| std::os::unix::fs::symlink(to, w.repo.join(at)).unwrap();
        put(w.repo.join("tools/kit/run"), "1");
        put(w.home.join("w/out/.claude/skills/one/SKILL.md"), "---\nhooks: 1\n---\n");
        w.trusts("repo");
        link(Path::new("../tools/kit"), ".claude/kit");
        assert_eq!(new(&w.starts("repo")), [".claude/kit/run"]);
        w.trusts("repo");
        link(&w.home.join("w/out"), "out");
        assert_eq!(new(&w.starts("repo")), ["out/.claude/skills/one/SKILL.md"]);
        w.trusts("repo");
        put(w.home.join("w/out/.claude/skills/one/SKILL.md"), "---\nhooks: 2\n---\n");
        assert!(w.starts("repo").alone());
        // One that leads into itself has an end, and one to the home is not gone through.
        w.trusts("repo");
        link(Path::new("."), ".claude/again");
        assert_eq!(new(&w.starts("repo")), [".claude/again"]);
        w.trusts("repo");
        assert!(!w.starts("repo").alone());
        link(&w.home, ".claude/home");
        assert!(w.gives("repo", &w.starts("repo").word()).is_err());
    }

    /// How often a pull asks, and how long a look takes. `REPOS` are copies to be checked out here, by `:`, and `ONLY_READ` are
    /// looked at as they are; `cargo test -p saarthi-node --lib --release -- --ignored --nocapture how_often`.
    #[test]
    #[ignore = "wants copies of real repositories"]
    fn how_often_a_pull_asks() {
        for dir in std::env::var("ONLY_READ").unwrap_or_default().split(':').filter(|d| !d.is_empty()) {
            let w = World::new();
            let took = || {
                let start = std::time::Instant::now();
                let stands = w.trust.of(&Claude, Path::new(dir), &w.home.join(".claude")).unwrap();
                let took = start.elapsed().as_millis();
                let runs = stands.shown().runs;
                let why = runs.iter().filter(|r| r.kind() == RunsKind::File && r.programs.is_empty());
                (took, runs.len(), stands.riddle, why.map(|r| format!("{} {}", r.name, r.file)).collect::<Vec<_>>())
            };
            println!("{dir}: (ms, runs, too much, why) {:?}", [took(), took()]);
        }
        for repo in std::env::var("REPOS").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(Path::new) {
            let w = World::new();
            let look = || w.trust.at_a_start(&Claude, repo, &w.home.join(".claude")).unwrap();
            let mut log = std::process::Command::new("git");
            log.current_dir(repo).args(["log", "--first-parent", "--format=%h", "-200", "HEAD"]);
            let log = log.output().unwrap();
            let commits = String::from_utf8(log.stdout).unwrap();
            let (mut asked, mut slowest, mut n) = (Vec::new(), 0, 0);
            for commit in commits.lines().rev() {
                git(repo, &["-c", "advice.detachedHead=false", "checkout", "-qf", commit]);
                let start = std::time::Instant::now();
                let now = look();
                (slowest, n) = (slowest.max(start.elapsed().as_millis()), n + 1);
                if now.alone() {
                    let shown = now.shown();
                    let mut files: BTreeSet<String> =
                        shown.runs.into_iter().filter(|r| r.new).map(|r| r.file).collect();
                    files.extend(shown.programs.into_iter().filter(|p| p.changed).map(|p| p.path));
                    if !files.is_empty() {
                        asked.push(format!("{commit} {files:?}"));
                    }
                    w.trust.give(&Claude, repo, &w.home.join(".claude"), &now.word(), "x").unwrap();
                }
            }
            println!(
                "{}: {n} commits, {} asked, slowest look {slowest} ms\n{}",
                repo.display(),
                asked.len(),
                asked.join("\n")
            );
        }
    }

    #[test]
    fn what_nobody_can_see_whole_is_trusted_by_nobody() {
        let w = World::new();
        put(w.repo.join(".claude/settings.json"), &format!(r#"{{"x": "{}"}}"#, "y".repeat(2 << 20)));
        w.trusted_in_claude(&w.repo);
        let stands = w.starts("repo");
        assert_eq!(stands.trust, FolderTrust::None);
        assert!(w.gives("repo", &stands.word()).unwrap_err().contains("that cannot be read whole"));
        // A pipe is no file, and nobody waits at it.
        std::fs::remove_file(w.repo.join(".claude/settings.json")).unwrap();
        let pipe = std::ffi::CString::new(w.repo.join(".mcp.json").to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a path with its end.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        let shown = w.starts("repo").shown();
        assert_eq!(shown.runs.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(), [".claude/stop.sh"]);
    }
}
