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
use saarthi_proto::control::v2::{self, FolderTrust, RunsKind};
use saarthi_proto::event::v2::Unfollowed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::disk::Disk;
use crate::outbox::now_ms;
use crate::refusal::Refusal;

/// How many ways of one file are remembered: of as many branches it is not asked about again.
const KEPT: usize = 32;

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
    says: Vec<(Says, String, bool)>,
    lacks: Vec<String>,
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
        let (says, seen, riddle) = seen(follows.says(&ground, &Plain), &ground);
        let mut stands =
            Stands { folder: folder.clone(), says, seen, riddle, trust: FolderTrust::None, ..Default::default() };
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
                // The file itself, or a program that it names.
                let of = format!("{file} > ");
                let its = |s: &&(String, String)| s.0 == *file || s.0.starts_with(&of);
                *new = says.counts.is_none() || !stands.seen.iter().filter(its).all(|s| g.has(s));
            }
        } else if let Some(place) = follows.trusted(&places, config, &Plain).filter(|_| !stands.riddle) {
            (stands.by, stands.at_ms, stands.trust) = (harness.id().into(), now_ms(), FolderTrust::Given);
            if starts {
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

/// What there is to trust: with each file its path from the folder, and by that and the programs it names their hashes; and whether
/// one of them cannot be known.
#[allow(clippy::type_complexity)]
fn seen(says: Vec<Says>, at: &Ground) -> (Vec<(Says, String, bool)>, Vec<(String, String)>, bool) {
    let (mut all, mut files, mut riddle) = (Vec::new(), BTreeSet::new(), false);
    for one in says {
        let name = from(&one.file, at);
        match &one.counts {
            Some(text) if text.is_empty() => {}
            Some(text) => files.extend(hash(text.as_bytes()).map(|h| (name.clone(), h))),
            None => riddle = true,
        }
        for word in &one.words {
            for program in programs(word, at) {
                // Beside the file that names it: that is what is new when it changes.
                let its = format!("{name} > {}", from(&program, at));
                let open = std::fs::File::open(&program).ok();
                match open.and_then(hash) {
                    Some(h) => files.extend([(its, h)]),
                    None => riddle = true,
                }
            }
        }
        all.push((one, name, false));
    }
    (all, files.into_iter().collect(), riddle)
}

/// The files of the folder that a word of a command may be.
fn programs(word: &str, at: &Ground) -> Vec<PathBuf> {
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
        let run = |(r, file, new): (&Runs, &str, bool)| v2::Runs {
            kind: kind(r.kind).into(),
            name: r.name.clone(),
            what: r.what.clone(),
            file: file.into(),
            new,
        };
        v2::Folder {
            folder: self.folder.to_string_lossy().into(),
            trust: self.trust.into(),
            by: self.by.clone(),
            at_ms: self.at_ms,
            runs: self.runs().map(run).collect(),
            lacks: self.lacks.clone(),
            seen: self.word(),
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
        assert_eq!((changed.trust, new(&changed)), (FolderTrust::Changed, vec![".claude/settings.json".to_string()]));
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
