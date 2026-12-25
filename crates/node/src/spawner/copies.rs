//! A conversation in two places, this node's and the hub's: continued here from either, brought level
//! with the hub's, written anew where it is lost, or forked from another session's.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use saarthi_harness::{Harness, Place, Restore};
use saarthi_proto::node::v2::ClaudeToken;

use super::Spawner;
use crate::containment::Profile;

impl Spawner {
    /// Continues the finished session `id` headless in the directory its transcript belongs to,
    /// where claude looks for it, or, that gone, in `cwd`, where it was last. In place: the same
    /// id and transcript, its context kept (EXP-20261106-62st4b). Refused while the session runs,
    /// and when neither this node nor the hub has a transcript of it. It runs under the profile
    /// whose config directory holds its transcript, so a sandboxed session stays one.
    ///
    /// The hub names the last line it holds (`last_line_id`, ADR-0066): a transcript here that
    /// lacks it catches up from the hub's copy, or, when the two diverged, the session forks
    /// into a new one from the hub's copy, whose id comes back; this transcript is left as it
    /// was. Lines of two copies are never merged.
    #[allow(clippy::too_many_arguments)]
    pub async fn resume(
        self: &Arc<Self>,
        harness: &str,
        id: &str,
        cwd: &str,
        prompt: &str,
        model: &str,
        claude_token: Option<&ClaudeToken>,
        ran_in: &str,
        last_line_id: &str,
    ) -> Result<Option<String>, String> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err("the session id is not a UUID".into());
        }
        if self.sessions.is_live(id).await || self.procs.lock().await.contains_key(id) {
            return Err("the session is still running".into());
        }
        let harness = self.sessions.harness_called(harness)?;
        let own = self.belongs_here(&*harness, cwd, id).await.and_then(|(path, own)| {
            let own = self.allowed(&own, false).ok()?;
            // Where claude would find it, and no other.
            let name = crate::fork::project(harness.records()?, &own.to_string_lossy());
            path.parent()?.ends_with(name).then_some(own)
        });
        let dir = own.map_or_else(|| self.allowed(cwd, false), Ok)?;
        let has = |claude_dir: &Path| crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), id).exists();
        let local = if has(self.sessions.claude_dir()) {
            Some(None)
        } else {
            self.contained.profiles.all().find(|p| p.claude_dir().is_some_and(|d| has(&d))).map(|p| Some(p.clone()))
        };
        let profile = match local {
            Some(profile) => {
                let claude_dir = profile
                    .as_ref()
                    .and_then(|p| p.claude_dir())
                    .unwrap_or_else(|| self.sessions.claude_dir().to_path_buf());
                if let Some(fork) = self.reconcile(&*harness, id, &dir, &claude_dir, last_line_id).await? {
                    self.start(harness, &fork, &dir, prompt, model, "", true, profile.as_ref(), claude_token).await?;
                    return Ok(Some(fork));
                }
                profile
            }
            None => self.restore(&*harness, id, &dir, ran_in).await?,
        };
        self.start(harness, id, &dir, prompt, model, "", true, profile.as_ref(), claude_token).await.map(|()| None)
    }

    /// This node's claude config directories: its own, then each sandboxed profile's.
    fn config_dirs(&self) -> impl Iterator<Item = PathBuf> {
        std::iter::once(self.sessions.claude_dir().to_path_buf()).chain(self.claude_dirs().into_iter().map(|(_, d)| d))
    }

    /// The transcript of session `id`, if this node has it: where its hooks say, or, of one it
    /// has not seen since it started, in the project of its last directory `cwd` or, as a `cd`
    /// changes that and not where the transcript is, in any.
    async fn transcript_here(&self, cwd: &str, id: &str) -> Option<PathBuf> {
        if let Some(path) = self.sessions.transcript_path(id).await.filter(|p| p.exists()) {
            return Some(path);
        }
        let in_cwd = self.config_dirs().map(|d| crate::sessions::transcript_path(&d, cwd, id)).find(|p| p.exists());
        in_cwd.or_else(|| {
            let projects = self.config_dirs().filter_map(|d| std::fs::read_dir(d.join("projects")).ok()).flatten();
            projects.flatten().map(|p| p.path().join(format!("{id}.jsonl"))).find(|p| p.exists())
        })
    }

    /// What a fork needs of session `id`, last in `cwd`, from the node it ran on: its project's
    /// memory, and the last line of its transcript that the hub is sent, by its uuid, to wait for
    /// (ADR-0096); that is empty when this node has no transcript of it.
    pub async fn for_a_fork(&self, id: &str, cwd: &str) -> (Vec<saarthi_proto::node::v2::MemoryFile>, String) {
        let harness = self.sessions.harness_of(id).await;
        let Some((path, own)) = self.belongs_here(&*harness, cwd, id).await else {
            return (self.read_memory(cwd), String::new());
        };
        let last = |r| crate::transcript::last_kept(r, &path).ok();
        (self.read_memory(&own), harness.records().and_then(last).unwrap_or_default())
    }

    /// The transcript of session `id`, last in `cwd`, if this node has it, and the directory it
    /// belongs to, `cwd` when its lines name none.
    async fn belongs_here(&self, harness: &dyn Harness, cwd: &str, id: &str) -> Option<(PathBuf, String)> {
        let path = self.transcript_here(cwd, id).await?;
        let records = harness.records()?;
        let project = path.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let lines = std::fs::File::open(&path).map(std::io::BufReader::new).ok();
        let lines = lines.into_iter().flat_map(|f| std::io::BufRead::lines(f).map_while(Result::ok));
        let own = crate::fork::own_dir(records, lines, &project).unwrap_or_else(|| cwd.to_string());
        Some((path, own))
    }

    /// The project memory of the directory `cwd`, from the config directory a session there
    /// ran in: this node's own, else a sandboxed profile's that has one (ADR-0087).
    fn read_memory(&self, cwd: &str) -> Vec<saarthi_proto::node::v2::MemoryFile> {
        let (harness, root) = (self.sessions.harness(), crate::fork::memory_root(Path::new(cwd)));
        let Some(records) = harness.records() else { return Vec::new() };
        let dir = self.config_dirs().filter_map(|d| records.memory(&d, &root)).find(|d| d.is_dir());
        dir.map(|d| crate::fork::read_memory(&d)).unwrap_or_default()
    }

    /// Starts the new session `id` in `f.cwd`, forked from another session, here or on another
    /// node (ADR-0087, ADR-0096): the hub's copy of its conversation written as `id`'s
    /// transcript, moved to this place by its harness, the old project's memory
    /// added to this one's, then resumed on the host. Where the session itself ran, the lines
    /// are written as they are: claude keeps its thinking and its prompt cache only while nothing
    /// before them changed. Returns a note of what was carried.
    pub async fn fork(self: &Arc<Self>, id: &str, f: &saarthi_proto::node::v2::Fork) -> Result<String, String> {
        if uuid::Uuid::parse_str(id).is_err() || uuid::Uuid::parse_str(&f.from_harness_session).is_err() {
            return Err("a session id is not a UUID".into());
        }
        let dir = self.allowed(&f.cwd, f.create)?;
        let claude_dir = self.sessions.claude_dir().to_path_buf();
        let path = crate::sessions::transcript_path(&claude_dir, &dir.to_string_lossy(), id);
        if path.exists() {
            return Err("a session with that id is already here".into());
        }
        let api = self.hub.as_ref().ok_or("this node has no hub to fork from")?;
        let lines = api
            .transcript_of(&f.from_node_id, &f.from_session_id)
            .await
            .map_err(|e| format!("the hub's copy of the session did not come: {e}"))?;
        let harness = self.sessions.harness_called(&f.harness)?;
        let records = harness.records().ok_or("its harness keeps no records to fork from")?;
        // The session's own transcript is only where it ran: this machine, this directory and
        // this config directory.
        let same_place = path.with_file_name(format!("{}.jsonl", f.from_harness_session)).exists();
        let root = crate::fork::memory_root(&dir);
        let here = Place {
            machine: "here".into(),
            session: id.into(),
            cwd: dir.to_string_lossy().into_owned(),
            last: String::new(),
            checkout: crate::fork::checkout(&dir).unwrap_or(Path::new("")).to_string_lossy().into_owned(),
            home: std::env::var("HOME").unwrap_or_default(),
            project: root.to_string_lossy().into_owned(),
        };
        let there = Place {
            machine: "there".into(),
            session: f.from_harness_session.clone(),
            cwd: crate::fork::own_dir(records, &lines, &f.from_project).unwrap_or_else(|| f.from_cwd.clone()),
            last: f.from_cwd.clone(),
            checkout: String::new(),
            home: f.from_home.clone(),
            project: lines.iter().find_map(|l| records.project(l)).unwrap_or_default(),
        };
        let mut restore = records.restore(here.clone());
        restore.from(if same_place { &here } else { &there });
        let transcript = written(&mut *restore, &lines);
        if transcript.is_empty() {
            return Err("the hub holds no conversation of that session to fork".into());
        }
        let memory = records.memory(&claude_dir, &root);
        let write = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, transcript.as_bytes()).await
        };
        write.await.map_err(|e| format!("could not write the forked transcript {}: {e}", path.display()))?;
        let carried = match &memory {
            Some(memory) => crate::fork::add_memory(memory, &f.memory, |t| restore.text(t))
                .map_err(|e| format!("could not add the project's memory in {}: {e}", memory.display()))?,
            None => 0,
        };
        tracing::info!(session = %id, from = %f.from_session_id, cwd = %dir.display(), lines = transcript.lines().count(),
            memory = carried, "forked a session here");
        self.start(harness, id, &dir, &f.prompt, &f.model, "", true, None, f.claude_token.as_ref()).await?;
        Ok(match (f.memory.len(), carried) {
            (0, _) => "forked; the old project had no memory to carry".into(),
            (n, 0) => format!("forked; the project here already had the {n} memory files"),
            (n, k) => format!("forked, with {k} of the old project's {n} memory files added here"),
        })
    }

    /// Brings this node's transcript of `id` level with the hub's before a resume (ADR-0066):
    /// nothing when it has the hub's last line; the hub's later lines appended when it is
    /// behind; when the copies diverged, the hub's copy written as a new session, whose id
    /// it returns.
    async fn reconcile(
        &self,
        harness: &dyn Harness,
        id: &str,
        dir: &Path,
        claude_dir: &Path,
        last_line_id: &str,
    ) -> Result<Option<String>, String> {
        if last_line_id.is_empty() {
            return Ok(None);
        }
        let path = crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), id);
        let local = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| format!("could not read the transcript {}: {e}", path.display()))?;
        let Some(records) = harness.records() else { return Ok(None) };
        if local.lines().any(|l| crate::transcript::is_record(records, l, last_line_id)) {
            return Ok(None);
        }
        let Some(api) = &self.hub else {
            return Ok(None);
        };
        let lines = api
            .transcript_of("", &self.sessions.outbox().ids().id(id))
            .await
            .map_err(|e| format!("this node's transcript is behind the hub's, and the hub's did not come: {e}"))?;
        // Never written while a process has it open.
        if self.sessions.is_live(id).await || self.procs.lock().await.contains_key(id) {
            return Err("the session is running".into());
        }
        let last = crate::transcript::last_id(records, &local);
        match crate::transcript::catch_up(records, &lines, last.as_deref()) {
            crate::transcript::CatchUp::From(from) => {
                let mut more = String::new();
                for line in &lines[from..] {
                    more.push_str(line);
                    more.push('\n');
                }
                let mut text = local;
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&more);
                tokio::fs::write(&path, text).await.map_err(|e| format!("could not catch the transcript up: {e}"))?;
                tracing::info!(session = %id, lines = lines.len() - from, "caught a transcript up with the hub's to resume");
                Ok(None)
            }
            crate::transcript::CatchUp::Fork => {
                let fork = uuid::Uuid::new_v4().to_string();
                let to = crate::sessions::transcript_path(claude_dir, &dir.to_string_lossy(), &fork);
                tokio::fs::write(&to, written(&mut *records.restore(Place::default()), &lines))
                    .await
                    .map_err(|e| format!("could not write the forked transcript {}: {e}", to.display()))?;
                tracing::info!(session = %id, %fork, "this node's transcript and the hub's diverged; resuming the hub's as a new session");
                Ok(Some(fork))
            }
        }
    }

    /// Writes the transcript of session `id` in `dir` from the hub's copy, for a node that
    /// no longer has it (wiped, or a fresh disk), where the launch profile it ran under keeps
    /// its transcripts; returns that profile, `None` for the host.
    async fn restore(
        &self,
        harness: &dyn Harness,
        id: &str,
        dir: &Path,
        ran_in: &str,
    ) -> Result<Option<Profile>, String> {
        let profile = match ran_in {
            "" => None,
            name => match self.contained.profiles.all().find(|p| p.name == name) {
                Some(p) => Some(p.clone()),
                None => {
                    return Err(format!(
                        "the session ran under the launch profile {name}, which this node does not have"
                    ));
                }
            },
        };
        let claude_dir = match profile.as_ref().and_then(|p| p.claude_dir()) {
            Some(d) => d,
            None => self.sessions.claude_dir().to_path_buf(),
        };
        let api = self.hub.as_ref().ok_or("this node has no transcript of the session, and no hub to ask for one")?;
        let lines = api
            .transcript_of("", &self.sessions.outbox().ids().id(id))
            .await
            .map_err(|e| format!("this node has no transcript of the session, and the hub's did not come: {e}"))?;
        let records = harness.records().ok_or("its harness keeps no records to restore")?;
        let transcript = written(&mut *records.restore(Place::default()), &lines);
        if transcript.is_empty() {
            return Err("neither this node nor the hub has a transcript of the session".into());
        }
        let path = crate::sessions::transcript_path(&claude_dir, &dir.to_string_lossy(), id);
        let write = async {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&path, transcript.as_bytes()).await
        };
        write.await.map_err(|e| format!("could not write the restored transcript {}: {e}", path.display()))?;
        tracing::info!(session = %id, path = %path.display(), lines = transcript.lines().count(),
            "restored a transcript from the hub to resume");
        Ok(profile)
    }
}

/// A conversation as `restore` writes it.
fn written(restore: &mut dyn Restore, lines: &[String]) -> String {
    lines.iter().filter_map(|l| restore.line(l)).map(|l| l + "\n").collect()
}
