//! A conversation in two places, this node's and the hub's: continued here from either, or carried on by a
//! fork. What is written for it is written in one way ([`Spawner::bring`], ADR-0099), and two answers tell
//! the cases apart: under the same id or a new one, and up to which line.
//!
//! | | id | up to |
//! |---|---|---|
//! | resume in place | same | nothing is written |
//! | the transcript is gone, or behind the hub's | same | the hub's last line |
//! | the copies went different ways | new | the hub's last line |
//! | fork | new | the chosen point |

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::{Harness, Place};
use saarthi_proto::node::v2::{Account, MemoryFile, Standing};
use tokio::io::AsyncReadExt;

use super::{Given, Spawner};
use crate::containment::{Profile, may_hold};
use crate::refusal::Refusal;
use crate::restore::{Behind, Job, Notice, Outcome, Source};

/// How a resume went.
#[derive(Debug, PartialEq)]
pub enum Resumed {
    InPlace,
    /// It cannot go on under its own id: a fork of what the hub has of it can, in `cwd`, which the hub is
    /// told as it is the hub that makes one.
    Fork {
        cwd: String,
        why: String,
    },
}

fn fork(cwd: &Path, why: String) -> Resumed {
    Resumed::Fork { cwd: cwd.to_string_lossy().into_owned(), why }
}

/// What a fork needs of the node its source ran on.
#[derive(Debug, Default)]
pub struct ForFork {
    pub memory: Vec<MemoryFile>,
    /// The last line of its transcript that the hub is sent, by its id, to wait for (ADR-0096); empty when
    /// this node has no transcript of it.
    pub last_line: String,
    pub standing: Standing,
}

/// The names of a project's memory files a fork wrote or added to, and of those it left as they were.
#[derive(Debug, Default, PartialEq)]
pub struct Carried {
    pub added: Vec<String>,
    pub kept: Vec<String>,
}

/// How a directory stands, by git: a line for each thing known. Counting what changed runs what the
/// repository's own configuration names, so it is done only when `$2` says so.
const STANDING: &str = r#"cd "$1" && commit=$(git rev-parse --short HEAD) || exit 0
printf 'commit=%s\nbranch=%s\n' "$commit" "$(git branch --show-current)"
[ -n "$2" ] && changes=$(git --no-optional-locks status --porcelain) || exit 0
printf 'changed=%s\n' "$(printf '%s' "$changes" | grep -c .)""#;

/// How long git may take over it: a fork does not wait longer to say how many files changed.
const STANDING_WAIT: Duration = Duration::from_secs(4);

/// The hub's copy of a conversation as it is fetched, gone when it has been read.
struct Fetched(PathBuf);

impl Drop for Fetched {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A conversation to write here.
struct Bring<'a> {
    to: Place,
    path: &'a Path,
    /// Its own file, when this node has one with the line `until` in it.
    own: Option<Source>,
    until: &'a str,
    behind: Option<Behind>,
    notice: Option<Notice>,
}

impl Spawner {
    /// Continues the finished session `id` headless in the directory its transcript belongs to,
    /// where claude looks for it, or, when this node has none, in `cwd`, where it was last. In place: the
    /// same id and transcript, its context kept (EXP-20261106-62st4b). Refused while the session runs,
    /// and when neither this node nor the hub has a transcript of it. It runs under the profile
    /// whose config directory holds its transcript, so a sandboxed session stays one.
    ///
    /// The hub names the last line it holds (`last_line_id`, ADR-0066): a transcript here that
    /// lacks it catches up from the hub's copy. Lines of two copies are never merged: when they
    /// went different ways, or the transcript is under a directory no session can start in now, this one is
    /// left as it is and the answer is to fork.
    #[allow(clippy::too_many_arguments)]
    pub async fn resume(
        self: &Arc<Self>,
        harness: &str,
        id: &str,
        cwd: &str,
        prompt: &str,
        model: &str,
        account: Option<&Account>,
        ran_in: &str,
        last_line_id: &str,
        mode: &str,
        given: &Given,
    ) -> Result<Resumed, Refusal> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("the session id is not a UUID".into());
        }
        if self.runs(id).await {
            return Err("the session is still running".into());
        }
        // Nor is what it writes last to be missed.
        self.gone(id).await?;
        let harness = self.sessions.harness_wanted(harness).await?;
        // One that was started in a sandbox here goes on in it, where it was started, whatever it left behind.
        let boxed = self.contained.profiles.all().find_map(|p| Some((p.clone(), p.own(id)?.began()?)));
        let within = given.within.as_deref();
        let (dir, profile) = match boxed {
            Some((profile, began)) => (self.allowed(&began.to_string_lossy(), false, within)?, Some(profile)),
            None => match self.found(&*harness, id, cwd, ran_in, within).await? {
                Ok(found) => found,
                Err(fork) => return Ok(fork),
            },
        };
        let (to, path) = self.place(&*harness, &dir, profile.as_ref(), id)?;
        let records = harness.records().ok_or("its harness keeps no records to go on from")?;
        let read = |e: std::io::Error| format!("could not read the transcript {}: {e}", path.display());
        self.take_over(&*harness, profile.as_ref(), id, &path)?;
        let there = path.exists();
        let whole = there
            && (last_line_id.is_empty()
                || self.hub.is_none()
                || crate::restore::has(records, &path, last_line_id).map_err(read)?);
        if !whole {
            if self.hub.is_none() {
                return Err("this node has no transcript of the session, and no hub to ask for one".into());
            }
            if last_line_id.is_empty() {
                return Err("neither this node nor the hub has a transcript of the session".into());
            }
            let behind = match there {
                true => Some(Behind {
                    stamp: crate::restore::stamp(&path).map_err(read)?,
                    last: crate::transcript::last_kept(records, &path).map_err(read)?,
                }),
                false => None,
            };
            let bring = Bring { to, path: &path, own: None, until: last_line_id, behind, notice: None };
            if self.bring(&harness, id, bring).await? == Outcome::Diverged {
                return Ok(fork(
                    &dir,
                    "this machine's copy of the session and the hub's went different ways, so the hub's resumed as \
                     a new session; this machine's copy is untouched"
                        .into(),
                ));
            }
        }
        self.start(harness, id, &dir, prompt, model, mode, true, profile.as_ref(), account, given).await?;
        Ok(Resumed::InPlace)
    }

    /// Where session `id` goes on and under which profile, by where its transcript is or, when this node has none, where it was
    /// last; or, when it cannot under its own id, that it is to be forked.
    async fn found(
        &self,
        harness: &dyn Harness,
        id: &str,
        cwd: &str,
        ran_in: &str,
        within: Option<&Path>,
    ) -> Result<Result<(PathBuf, Option<Profile>), Resumed>, Refusal> {
        let here = self.belongs_here(harness, cwd, id).await;
        let own = here.as_ref().and_then(|(path, own)| {
            let own = self.allowed(own, false, within).ok()?;
            // Where the harness would find it, and no other.
            let name = crate::fork::project(harness.records()?, &own.to_string_lossy());
            path.parent()?.ends_with(name).then_some(own)
        });
        let dir = own.map_or_else(|| self.allowed(cwd, false, within), Ok)?;
        let records = harness.records();
        let has = |config: &Path| records.is_some_and(|r| r.path(config, &dir.to_string_lossy(), id).exists());
        let local = if has(self.sessions.config_of(harness)) {
            Some(None)
        } else {
            // Its own directory, or the one that a profile's sessions shared once.
            let its = |p: &&Profile| p.own(id).is_some_and(|own| has(&own.config(harness)) || has(&own.shared));
            self.contained.profiles.all().find(its).map(|p| Some(p.clone()))
        };
        let profile = match (local, here) {
            (Some(profile), _) => profile,
            // A second transcript of the same id is not written: which is the session's would be a guess.
            (None, Some((_, own))) => {
                return Ok(Err(fork(
                    &dir,
                    format!(
                        "the session belongs to {own}, where none can be started now, so what the hub has of it goes on \
                     in {} as a new session",
                        dir.display()
                    ),
                )));
            }
            (None, None) => {
                self.contained.profiles.get(ran_in).map_err(|e| format!("the session ran in a sandbox: {e}"))?.cloned()
            }
        };
        Ok(Ok((dir, profile)))
    }

    /// Starts the new session `id` as a fork of another, as the hub has written it down (ADR-0099): the
    /// conversation up to the point it names, written as `id`'s transcript, moved to this place by
    /// its harness, with a notice of where it goes on; the old project's memory added to this one's; then
    /// resumed, under the profile asked for as any start is. Where the source itself ran, its lines
    /// are written as they are but for the session's id: claude keeps its thinking and its prompt cache
    /// only while nothing before them changed.
    pub async fn fork(
        self: &Arc<Self>,
        id: &str,
        f: &saarthi_proto::node::v2::Fork,
        within: Option<&Path>,
    ) -> Result<Carried, Refusal> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("the session id is not a UUID".into());
        }
        let harness = self.sessions.harness_wanted(&f.harness).await?;
        let records = harness.records().ok_or("its harness keeps no records to fork from")?;
        let profile = self.contained.profiles.get(&f.profile)?.cloned();
        let dir = self.allowed(&f.cwd, f.create, within)?;
        if self.transcript_here(&*harness, &f.cwd, id).await.is_some() {
            return Err("a session with that id is already here".into());
        }
        let (to, path) = self.place(&*harness, &dir, profile.as_ref(), id)?;
        let (source, from) = (f.source.clone().unwrap_or_default(), f.from.clone().unwrap_or_default());
        // Its own file has it all and need not be fetched. With no hub to ask it is the only one there is,
        // which is how one is forked while the hub is away (the plan's 5.7), once that is built.
        let own =
            match self.transcript_here(&*harness, &source.cwd, &source.harness_session).await.filter(|_| source.here) {
                Some(file) if crate::restore::has(records, &file, &f.last_line_id).unwrap_or(false) => {
                    Some(Source { file, authors: vec![(0, source.clone())] })
                }
                _ => None,
            };
        let boxed = profile.as_ref().and_then(|p| p.own(id));
        let sandboxed = boxed.is_some();
        let now = Standing { machine: f.machine.clone(), ..self.standing(&dir, sandboxed).await };
        let notice = Notice { at: jiff::Timestamp::now().to_string(), text: crate::fork::notice(&from, &now) };
        let bring =
            Bring { to: to.clone(), path: &path, own, until: &f.last_line_id, behind: None, notice: Some(notice) };
        self.bring(&harness, id, bring).await?;

        let carried = || -> Result<Carried, String> {
            let root = Path::new(&to.project);
            if f.memory.is_empty() {
                return Ok(Carried::default());
            }
            let memory = match &boxed {
                // Its profile's, of which it writes in this directory alone.
                Some(own) => own.remember(records, root)?,
                None => records.memory(Path::new(&to.config), root),
            };
            let Some(memory) = memory else { return Ok(Carried::default()) };
            let mut restore = records.restore(to.clone());
            let was =
                crate::restore::place_of(records, &source, &to, [from.directory.clone()].into_iter(), [].into_iter());
            restore.from(&Place { cwd: from.directory.clone(), project: from.project.clone(), ..was });
            let (added, kept) = crate::fork::add_memory(&memory, &f.memory, |t| restore.text(t), sandboxed)
                .map_err(|e| format!("could not add the project's memory in {}: {e}", memory.display()))?;
            Ok(Carried { added, kept })
        };
        let started = match carried() {
            Ok(carried) => {
                let (mode, given) = (&f.permission_mode, Given::new(&f.bounds, &f.extras));
                let account = f.account.as_ref();
                self.start(
                    harness.clone(),
                    id,
                    &dir,
                    &f.prompt,
                    &f.model,
                    mode,
                    true,
                    profile.as_ref(),
                    account,
                    &given,
                )
                .await
                .map(|()| carried)
            }
            Err(e) => Err(Refusal::from(e)),
        };
        if started.is_err() {
            let _ = match &boxed {
                Some(own) => std::fs::remove_dir_all(&own.dir),
                None => std::fs::remove_file(&path),
            };
        }
        started
    }

    /// Has a session that is about to go on hear what it is told now, though it was started without: one begun at a
    /// terminal was told of a question tool that it has no more.
    pub(super) async fn tell_anew(
        &self,
        harness: &Arc<dyn Harness>,
        told: &str,
        config: &Path,
        cwd: &str,
        id: &str,
    ) -> Result<(), String> {
        let Some(path) = harness.records().map(|r| r.path(config, cwd, id)).filter(|_| !told.is_empty()) else {
            return Ok(());
        };
        let (harness, file, told) = (harness.clone(), path.clone(), told.to_string());
        let telling = move || crate::restore::tell_anew(harness.records().expect("just asked"), &file, &told);
        let told = tokio::task::spawn_blocking(telling).await.map_err(|e| e.to_string())?;
        if told.map_err(|e| format!("could not write the transcript {}: {e}", path.display()))? {
            tracing::info!(session = %id, "its recorded prompt is left out, so that it hears what it is told now");
            // Read from its start again: the hub passes over what it has.
            self.sessions.outbox().holds(&path, 0);
            self.sessions.begin_anew(id).await;
        }
        Ok(())
    }

    async fn runs(&self, id: &str) -> bool {
        self.sessions.is_live(id).await || self.procs.lock().await.contains_key(id)
    }

    /// Where session `id` goes when it is run in `dir` under `profile`, and its transcript's file.
    fn place(
        &self,
        harness: &dyn Harness,
        dir: &Path,
        profile: Option<&Profile>,
        id: &str,
    ) -> Result<(Place, PathBuf), String> {
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let own = profile.and_then(|p| p.own(id));
        let host = || self.sessions.config_of(harness).to_path_buf();
        let config = own.as_ref().map_or_else(host, |own| own.config(harness));
        let to = Place {
            machine: "this".into(),
            session: id.into(),
            cwd: text(dir),
            last: String::new(),
            checkout: text(crate::fork::checkout(dir).unwrap_or(Path::new(""))),
            home: std::env::var("HOME").unwrap_or_default(),
            config: text(&config),
            project: text(&crate::fork::memory_of(dir, own.is_some())),
        };
        let path = harness.records().ok_or("its harness keeps no records")?.path(&config, &to.cwd, id);
        if let Some(own) = own {
            own.prepare(harness, &[], Path::new(""))?;
            own.make(path.parent().expect("in its config directory"))?;
            if !own.has(&path) {
                return Err(format!("{} leads out of the sandbox's own directory", path.display()));
            }
        }
        Ok((to, path))
    }

    /// Moves the records of session `id` to `path`, in its own directory, when they are in the one that its profile's
    /// sessions shared.
    fn take_over(&self, harness: &dyn Harness, profile: Option<&Profile>, id: &str, path: &Path) -> Result<(), String> {
        let Some(own) = profile.and_then(|p| p.own(id)).filter(|_| !path.exists()) else { return Ok(()) };
        let Some(old) = path.strip_prefix(own.config(harness)).ok().map(|p| own.shared.join(p)) else { return Ok(()) };
        // A link is another session's doing.
        if !old.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Ok(());
        }
        let records = harness.records();
        let beside = |p: &Path| records.and_then(|r| r.beside(p)).and_then(|d| Some(d.parent()?.to_path_buf()));
        let files = beside(&old).zip(beside(path)).filter(|(old, _)| old.is_dir());
        for (from, to) in [(old, path.to_path_buf())].into_iter().chain(files) {
            std::fs::rename(&from, &to).map_err(|e| format!("moving {}: {e}", from.display()))?;
            self.sessions.outbox().moved(&from, &to);
        }
        tracing::info!(session = %id, "moved from its profile's shared directory to its own");
        Ok(())
    }

    /// Writes a conversation as the transcript of session `id`, from its own file or, fetched, the hub's
    /// copy, a line at a time. Its lines are the hub's already, so none of them is sent back.
    async fn bring(&self, harness: &Arc<dyn Harness>, id: &str, b: Bring<'_>) -> Result<Outcome, String> {
        let failed = |e: std::io::Error| format!("could not write the transcript {}: {e}", b.path.display());
        if let Some(parent) = b.path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(failed)?;
        }
        let mut fetched = None;
        let source = match b.own {
            Some(own) => own,
            None => {
                let hub = self.hub.as_ref().ok_or("this node has no hub to ask for the conversation")?;
                let file = b.path.with_extension("jsonl.hub");
                let _ = tokio::fs::remove_file(&file).await;
                let mut out = tokio::io::BufWriter::new(tokio::fs::File::from_std(
                    crate::restore::create(&file).map_err(failed)?,
                ));
                fetched = Some(Fetched(file.clone()));
                let authors = hub
                    .transcript_of(&self.sessions.outbox().ids().id(id), &mut out)
                    .await
                    .map_err(|e| format!("the hub's copy of the session did not come: {e}"))?;
                Source { file, authors }
            }
        };
        // Never written while a process has it open.
        if self.runs(id).await {
            return Err("the session is running".into());
        }
        let (harness, path, until) = (harness.clone(), b.path.to_path_buf(), b.until.to_string());
        let writing = tokio::task::spawn_blocking(move || {
            let records = harness.records().expect("asked for its place");
            let job = Job { path: &path, until: &until, behind: b.behind, notice: b.notice };
            crate::restore::write(records, b.to, &source, job)
        });
        let done = writing.await.map_err(|e| e.to_string())??;
        drop(fetched);
        if let Outcome::Written { lines, held } = done {
            self.sessions.outbox().holds(b.path, held);
            self.sessions.begin_anew(id).await;
            tracing::info!(session = %id, path = %b.path.display(), lines, "wrote a conversation to go on from");
        }
        Ok(done)
    }

    /// A harness's directories here: the host's, then each sandboxed session's.
    fn config_dirs(&self, harness: &dyn Harness) -> impl Iterator<Item = PathBuf> {
        let boxed: Vec<_> = self.contained.profiles.all().flat_map(|p| p.dirs_of(harness)).collect();
        std::iter::once(self.sessions.config_of(harness).to_path_buf()).chain(boxed)
    }

    /// The transcript of session `id`, if this node has it: where its hooks say, or, of one it
    /// has not seen since it started, in the project of its last directory `cwd` or, as a `cd`
    /// changes that and not where the transcript is, in any.
    async fn transcript_here(&self, harness: &dyn Harness, cwd: &str, id: &str) -> Option<PathBuf> {
        if let Some(path) = self.sessions.transcript_path(id).await.filter(|p| p.exists()) {
            return Some(path);
        }
        let (records, file) = (harness.records()?, PathBuf::from(format!("{id}.jsonl")));
        let dirs = || self.config_dirs(harness).filter(|d| may_hold(d, &file));
        let in_cwd = dirs().map(|d| records.path(&d, cwd, id)).find(|p| p.exists());
        in_cwd.or_else(|| dirs().flat_map(|d| records.all(&d)).find(|p| p.ends_with(&file)))
    }

    /// What a fork needs of session `id`, last in `cwd`, from the node it ran on; its project's memory
    /// unless that is to stay.
    pub async fn for_a_fork(&self, id: &str, cwd: &str, no_memory: bool) -> ForFork {
        let harness = self.sessions.harness_of(id).await;
        let here = self.belongs_here(&*harness, cwd, id).await;
        // The one it ran in. A sandboxed session's project is another than the host's of the same name.
        let profile = here.as_ref().and_then(|(path, _)| {
            self.contained.profiles.all().find(|p| p.dirs_of(&*harness).iter().any(|d| path.starts_with(d)))
        });
        let sandboxed = profile.is_some();
        // Where it was started, as the node wrote it down: what a sandboxed session's transcript says of that it may have
        // written itself.
        let began = profile.and_then(|p| p.own(id)?.began());
        let own = began.unwrap_or_else(|| here.as_ref().map_or(cwd, |(_, own)| own).into());
        // A sandboxed session's memory is its profile's.
        let config = here
            .as_ref()
            .map(|_| profile.and_then(Profile::shared).unwrap_or_else(|| self.sessions.claude_dir().to_path_buf()));
        let last = |(path, _): &(PathBuf, String)| crate::transcript::last_kept(harness.records()?, path).ok();
        // The hub waits for the last line, which nobody else may send.
        if let Some((path, _)) = here.clone() {
            let (sessions, profiles) = (self.sessions.clone(), self.boxed_dirs());
            tokio::spawn(async move { sessions.read_late(&path, &profiles).await });
        }
        ForFork {
            memory: if no_memory { Vec::new() } else { self.read_memory(&own, config.as_deref(), sandboxed) },
            last_line: here.as_ref().and_then(last).unwrap_or_default(),
            standing: self.standing(&own, sandboxed).await,
        }
    }

    /// The transcript of session `id`, last in `cwd`, if this node has it, and the directory it
    /// belongs to, `cwd` when its lines name none.
    async fn belongs_here(&self, harness: &dyn Harness, cwd: &str, id: &str) -> Option<(PathBuf, String)> {
        let path = self.transcript_here(harness, cwd, id).await?;
        let records = harness.records()?;
        let project = path.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let lines = crate::containment::open(&path).map(std::io::BufReader::new).ok();
        let lines = lines.into_iter().flat_map(|f| std::io::BufRead::lines(f).map_while(Result::ok));
        let own = crate::fork::own_dir(records, lines, &project).unwrap_or_else(|| cwd.to_string());
        Some((path, own))
    }

    /// How `dir` stands now. A session in a sandbox can write the configuration of the repository it is in,
    /// so nothing that runs what that names is asked of git there.
    pub(super) async fn standing(&self, dir: &Path, sandboxed: bool) -> Standing {
        let mut out = Vec::new();
        // Through the login shell, as a session is started: the node itself may have no git.
        let git = tokio::process::Command::new(&self.shell)
            .args(["-l", "-c", r#"exec "$0" "$@""#, "/bin/sh", "-c", STANDING, "sh"])
            .arg(dir)
            .arg(if sandboxed { "" } else { "count" })
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn();
        if let Ok(mut git) = git
            && let Some(mut said) = git.stdout.take()
        {
            // What it said by then is kept.
            let _ = tokio::time::timeout(STANDING_WAIT, said.read_to_end(&mut out)).await;
        }
        let out = String::from_utf8_lossy(&out);
        let of = |name: &str| out.lines().find_map(|l| l.strip_prefix(name)).unwrap_or_default().to_string();
        Standing {
            machine: String::new(),
            directory: dir.to_string_lossy().into_owned(),
            branch: of("branch="),
            commit: of("commit="),
            changed: of("changed=").parse().ok(),
            project: crate::fork::memory_of(dir, sandboxed).to_string_lossy().into_owned(),
        }
    }

    /// The project memory of the directory `cwd`, from the config directory `ran_in` of a session there, or,
    /// that not known, this node's own, else a sandboxed profile's that has one (ADR-0087).
    fn read_memory(&self, cwd: &Path, ran_in: Option<&Path>, boxed: bool) -> Vec<MemoryFile> {
        let (harness, root) = (self.sessions.harness(), crate::fork::memory_of(cwd, boxed));
        let Some(records) = harness.records() else { return Vec::new() };
        let own = self.sessions.claude_dir();
        let shared = self.contained.profiles.all().filter_map(Profile::shared);
        let dirs = std::iter::once(own.to_path_buf()).chain(shared).filter(|d| ran_in.is_none_or(|r| r == d));
        let dir = dirs
            .filter_map(|d| {
                Some((records.memory(&d, &root)?, d != own)).filter(|(m, boxed)| !boxed || crate::fork::within(&d, m))
            })
            .find(|(d, _)| d.is_dir());
        dir.map(|(d, boxed)| crate::fork::read_memory(&d, boxed)).unwrap_or_default()
    }
}
