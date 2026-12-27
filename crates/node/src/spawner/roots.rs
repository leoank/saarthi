//! The directories sessions may be started in: those under the node's spawn roots.

use std::path::{Path, PathBuf};

use super::Spawner;
use crate::refusal::Refusal;

/// A spawn root as a canonical directory, created when missing; None, logged, when it
/// cannot be made or is not a directory.
pub(super) fn resolve_root(root: &Path) -> Option<PathBuf> {
    if !root.exists() {
        match std::fs::create_dir_all(root) {
            Ok(()) => tracing::info!(root = %root.display(), "created a missing spawn root"),
            Err(e) => {
                tracing::error!(root = %root.display(), error = %e, "spawn root left out: cannot create it");
                return None;
            }
        }
    }
    match root.canonicalize() {
        Ok(dir) if dir.is_dir() => Some(dir),
        Ok(_) => {
            tracing::error!(root = %root.display(), "spawn root left out: not a directory");
            None
        }
        Err(e) => {
            tracing::error!(root = %root.display(), error = %e, "spawn root left out");
            None
        }
    }
}

fn expanded(cwd: &str) -> Result<PathBuf, String> {
    match cwd.strip_prefix("~/") {
        Some(rest) => Ok(std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)).ok_or("HOME is not set")?),
        None => Ok(PathBuf::from(cwd)),
    }
}

fn elsewhere(cwd: &str, within: &Path) -> Refusal {
    Refusal::refused(
        "Spawn",
        format!(
            "a session in a sandbox starts others in its own directory alone, {}, or below it, and {cwd} is not there: name one \
             that is, or ask your person to start it",
            within.display()
        ),
    )
}

impl Spawner {
    pub fn roots(&self) -> Vec<String> {
        self.roots.iter().map(|r| r.to_string_lossy().into_owned()).collect()
    }

    /// The directory a session may be spawned in: a directory under a root, after `~` and
    /// symlinks are resolved. With `create`, the missing part of the path is made, once its
    /// nearest existing parent is known to be under a root and the rest is plain names. One that has to be `within` another
    /// is refused before anything is said of what is there.
    pub(super) fn allowed(&self, cwd: &str, create: bool, within: Option<&Path>) -> Result<PathBuf, Refusal> {
        if let Some(within) = within {
            let real = expanded(cwd).ok().and_then(|p| p.ancestors().find(|a| a.exists())?.canonicalize().ok());
            if real.is_none_or(|p| !p.starts_with(within)) {
                return Err(elsewhere(cwd, within));
            }
        }
        let dir = self.under_a_root(cwd, create)?;
        // What was missing may have been made since, as a link.
        match within {
            Some(within) if !dir.starts_with(within) => Err(elsewhere(cwd, within)),
            _ => Ok(dir),
        }
    }

    /// The directory in which the session `id` may start others, or below it, when it is in a sandbox: the one that it was
    /// started in, whatever else it may write. One on the host is its person already.
    pub async fn keeps_to(&self, id: &str) -> Result<Option<PathBuf>, Refusal> {
        let under = self.sessions.profile(id).await;
        let mut boxes = self.contained.profiles.all().filter_map(|p| Some((p.name == under, p.own(id)?)));
        match boxes.find(|(under, own)| *under || own.began().is_some() || own.dir.exists()) {
            None => Ok(None),
            Some((_, own)) => own.began().map(Some).ok_or_else(|| {
                Refusal::refused("Spawn", "the node does not know any more in which directory this session was started")
            }),
        }
    }

    fn under_a_root(&self, cwd: &str, create: bool) -> Result<PathBuf, String> {
        if self.roots.is_empty() {
            return Err("spawning is off on this node: start it with --spawn-root".into());
        }
        let expanded = expanded(cwd)?;
        if !expanded.is_absolute() {
            return Err(format!("{cwd} is not an absolute path"));
        }
        let base = expanded.ancestors().find(|a| a.exists()).ok_or_else(|| format!("{cwd}: no part of it exists"))?;
        let missing = expanded.strip_prefix(base).expect("an ancestor").to_path_buf();
        if !missing.as_os_str().is_empty() {
            if !create {
                return Err(format!("{cwd} does not exist"));
            }
            if !missing.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                return Err(format!("{cwd}: a directory to create may not contain . or .."));
            }
            let base = base.canonicalize().map_err(|e| format!("{cwd}: {e}"))?;
            if !self.roots.iter().any(|r| base.starts_with(r)) {
                return Err(format!("{cwd} is not under a spawn root of this node"));
            }
            std::fs::create_dir_all(base.join(&missing)).map_err(|e| format!("creating {cwd}: {e}"))?;
            tracing::info!(dir = %base.join(&missing).display(), "created a directory to spawn in");
        }
        let dir = expanded.canonicalize().map_err(|e| format!("{cwd}: {e}"))?;
        if !dir.is_dir() {
            return Err(format!("{cwd} is not a directory"));
        }
        if !self.roots.iter().any(|r| dir.starts_with(r)) {
            return Err(format!("{cwd} is not under a spawn root of this node"));
        }
        Ok(dir)
    }
}
