//! Which folders a person trusts (ADR-0114). A session that the node starts has nobody at a terminal whom its harness could ask
//! whether it may do what a repository's settings say, so where nobody said so it goes by its person's own. What is trusted is
//! what was there to be seen: each file that has something run is remembered by a hash of what it said, and one that says
//! something else is asked about again.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use saarthi_harness::follows::{Ground, Kind, Runs, Says};
use saarthi_harness::{Files, Harness};
use saarthi_proto::control::v2::{self, FolderTrust, RunsKind, Unread};
use saarthi_proto::event::v2::Unfollowed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::disk::Disk;
use crate::outbox::now_ms;
use crate::refusal::Refusal;

/// How many ways of one file are remembered: of as many branches it is not asked about again.
const KEPT: usize = 32;

/// How much of a program's text is shown, and of all of them.
const TEXT: usize = 64 << 10;
const TEXTS: usize = 512 << 10;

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
    cwd: PathBuf,
    top: PathBuf,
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
        let (places, top) = (places(&cwd), crate::fork::checkout(&cwd).unwrap_or(&cwd).to_path_buf());
        let folder = places.last().expect("itself at least");
        let ground = Ground { cwd: &cwd, top: &top, root: folder };
        let (says, programs, seen, riddle) = seen(follows.says(&ground, &Plain), &ground);
        let mut stands = Stands {
            folder: folder.clone(),
            cwd: cwd.clone(),
            top: top.clone(),
            says,
            programs,
            seen,
            riddle,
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
            for (says, file, new) in &mut stands.says {
                *new = says.counts.is_none() || !stands.seen.iter().filter(|s| s.0 == *file).all(|s| g.has(s));
            }
            for (path, program) in &mut stands.programs {
                program.changed = !g.has(&(path.clone(), program.hash.clone()));
            }
        } else if let Some(place) = follows.trusted(&places, config, &Plain).filter(|_| !stands.riddle) {
            // For whoever shows it: it was trusted there, and there is something that this is no word on.
            stands.by = harness.id().into();
            let way = stands.says.iter().any(|(says, ..)| says.way);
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
            stands.lacks = follows.lacks(&ground, &Plain);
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
            return Err("a file there cannot be read whole, so nobody can trust what it says".into());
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
struct Plain;

impl Files for Plain {
    fn head(&self, path: &Path, max: usize) -> Option<String> {
        path.is_file().then(|| Disk.head(path, max))?
    }
    fn list(&self, dir: &Path) -> Vec<PathBuf> {
        Disk.list(dir)
    }
    fn tracked(&self, file: &Path) -> Option<bool> {
        crate::tracked::is(file)
    }
}

/// The directories whose trust is `cwd`'s, as Claude Code has it: its own, and its repository's, for a worktree when the
/// repository knows of it. A `.git` file that names another repository makes nothing of that one's.
fn places(cwd: &Path) -> Vec<PathBuf> {
    let root = crate::fork::memory_root(cwd);
    let trees = || std::fs::read_dir(root.join(".git/worktrees")).into_iter().flatten().flatten();
    let known = || {
        trees().filter_map(|t| std::fs::read_to_string(t.path().join("gitdir")).ok()).any(|git| {
            let tree = Path::new(git.trim()).parent().and_then(|t| t.canonicalize().ok());
            tree.is_some_and(|t| cwd.starts_with(t))
        })
    };
    let counts = root != cwd && (cwd.starts_with(&root) || known());
    std::iter::once(cwd.to_path_buf()).chain(counts.then(|| root.clone())).collect()
}

/// A path from the folder: the same in each of its worktrees.
fn from(file: &Path, at: &Ground) -> String {
    let short = [at.top, at.root].iter().find_map(|dir| file.strip_prefix(dir).ok());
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

type Named = (Says, String, bool);
type Seen = (Vec<Named>, BTreeMap<String, Program>, Vec<(String, String)>, bool);

/// What there is to trust: with each file its path from the folder, the programs that they name by theirs, and by all of these
/// their hashes; and whether one of them cannot be known.
fn seen(says: Vec<Says>, at: &Ground) -> Seen {
    let (mut all, mut programs, mut files, mut riddle) = (Vec::new(), BTreeMap::new(), BTreeSet::new(), false);
    for one in says {
        let name = from(&one.file, at);
        match &one.counts {
            Some(text) if text.is_empty() => {}
            Some(text) => files.extend(hash(text.as_bytes()).map(|h| (name.clone(), h))),
            None => riddle = true,
        }
        for file in one.runs.iter().flat_map(|r| &r.words).flat_map(|word| named(word, at)) {
            let name = from(&file, at);
            if programs.contains_key(&name) {
                continue;
            }
            let lies = file.canonicalize().ok();
            let program = match &lies {
                Some(to) if to.starts_with(at.top) || to.starts_with(at.root) => Program::read(to),
                Some(to) => Some(Program::outside(to)),
                None => None,
            };
            match program {
                Some(p) => drop(programs.insert(name, p)),
                None => riddle = true,
            }
        }
        all.push((one, name, false));
    }
    files.extend(programs.iter().map(|(path, p)| (path.clone(), p.hash.clone())));
    (all, programs, files.into_iter().collect(), riddle)
}

/// The files of the folder that a word of a command may be.
fn named(word: &str, at: &Ground) -> Vec<PathBuf> {
    let word = Path::new(word);
    let mut all: Vec<PathBuf> = [at.cwd, at.top].iter().map(|dir| plain(&dir.join(word))).collect();
    all.dedup();
    all.retain(|f| (f.starts_with(at.top) || f.starts_with(at.root)) && f.is_file());
    all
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
        let lacks: Vec<String> =
            counts.into_iter().map(|(kind, n)| kind.counted(n)).chain(self.lacks.clone()).collect();
        if !self.alone() || lacks.is_empty() {
            return Unfollowed::default();
        }
        Unfollowed { folder: self.folder.to_string_lossy().into(), changed: self.trust == FolderTrust::Changed, lacks }
    }

    fn runs(&self) -> impl Iterator<Item = (&Runs, &str, bool)> {
        self.says.iter().flat_map(|(says, file, new)| says.runs.iter().map(move |r| (r, &**file, *new)))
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
            Kind::Setting => RunsKind::Unspecified,
        };
        let at = Ground { cwd: &self.cwd, top: &self.top, root: &self.folder };
        let programs = |r: &Runs| {
            let all: BTreeSet<String> = r.words.iter().flat_map(|w| named(w, &at)).map(|f| from(&f, &at)).collect();
            all.into_iter().filter(|path| self.programs.contains_key(path)).collect()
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
        let run = |(r, file, new): (&Runs, &str, bool)| v2::Runs {
            kind: kind(r.kind).into(),
            name: r.name.clone(),
            what: r.what.clone(),
            file: file.into(),
            new,
            programs: programs(r),
        };
        v2::Folder {
            folder: self.folder.to_string_lossy().into(),
            trust: self.trust.into(),
            by: self.by.clone(),
            at_ms: self.at_ms,
            runs: self.runs().map(run).collect(),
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
        assert_eq!(shown.programs.len(), 4, "each once, and none from outside of the folder");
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
        assert_eq!(named, ["bin/binary bin/long", "bin/in", "bin/out", "", "bin/in", "", ""]);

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
        assert_eq!(shown.programs.iter().map(|p| p.text.len()).sum::<usize>(), TEXTS);
        let cut: Vec<_> = shown.programs.iter().filter(|p| p.text.is_empty()).map(|p| (p.unread(), p.bytes)).collect();
        assert_eq!(cut, [(Unread::Cut, TEXT as u64); 4]);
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

    #[test]
    fn what_nobody_can_see_whole_is_trusted_by_nobody() {
        let w = World::new();
        put(w.repo.join(".claude/settings.json"), &format!(r#"{{"x": "{}"}}"#, "y".repeat(2 << 20)));
        w.trusted_in_claude(&w.repo);
        let stands = w.starts("repo");
        assert_eq!(stands.trust, FolderTrust::None);
        assert!(w.gives("repo", &stands.word()).unwrap_err().contains("cannot be read whole"));
        // A pipe is no file, and nobody waits at it.
        std::fs::remove_file(w.repo.join(".claude/settings.json")).unwrap();
        let pipe = std::ffi::CString::new(w.repo.join(".mcp.json").to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a path with its end.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        assert!(w.starts("repo").shown().runs.is_empty());
    }
}
