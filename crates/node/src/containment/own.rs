//! A sandboxed session's own directory in its profile's, `<state_dir>/s/<id>/`, which it alone is granted (ADR-0105): its
//! config directory, its scratch and its home, and the two sockets by which it reaches the node.
//!
//! Whatever is in it may have been put there by the session, a link to somewhere else too, and the node is not
//! confined: what the node does there goes through [`Own::make`] and [`Own::has`].

use std::os::unix::fs::{DirBuilderExt, symlink};
use std::path::{Path, PathBuf};

use saarthi_harness::Records;

use super::Profile;

/// Short, as `$TMPDIR` is in it and a socket's path has 103 bytes on macOS.
const SESSIONS: &str = "s";

/// 60 random bits of the session's id, for the same reason.
const NAME: usize = 16;

/// What the hooks of a session in a box are told their socket by.
pub const HOOK_SOCKET: &str = "SAARTHI_HOOK_SOCK";

#[derive(Debug, Clone)]
pub struct Own {
    pub dir: PathBuf,
    /// The profile's one config directory, which every session had until each got its own: a project's memory is there
    /// still, for all of them, and the sessions of that time.
    pub shared: PathBuf,
}

impl Profile {
    /// The directory of session `id`; none for a profile on the host.
    pub fn own(&self, id: &str) -> Option<Own> {
        let name: String = id.chars().filter(char::is_ascii_alphanumeric).take(NAME).collect();
        let state = self.sandboxed()?;
        Some(Own { dir: state.join(SESSIONS).join(name), shared: state.join("claude") })
    }

    /// The config directory that its sessions shared.
    pub fn shared(&self) -> Option<PathBuf> {
        Some(self.sandboxed()?.join("claude"))
    }

    /// Every config directory in which there may be a session of it.
    pub fn claude_dirs(&self) -> Vec<PathBuf> {
        let each = self.sandboxed().and_then(|s| std::fs::read_dir(s.join(SESSIONS)).ok());
        let each = each.into_iter().flatten().flatten().map(|d| d.path().join("claude"));
        self.shared().into_iter().chain(each).collect()
    }

    /// Whether a path in its state directory is one that its sessions may share when it is granted, as a cache is, and not
    /// one's own or a transcript.
    pub fn shares(&self, path: &Path) -> bool {
        let Some(state) = self.sandboxed() else { return false };
        path.starts_with(state)
            && path != state
            && !["claude", SESSIONS].iter().any(|d| path.starts_with(state.join(d)))
    }
}

impl Own {
    pub fn claude(&self) -> PathBuf {
        self.dir.join("claude")
    }

    pub fn api_socket(&self) -> PathBuf {
        self.dir.join("api.sock")
    }

    pub fn hook_socket(&self) -> PathBuf {
        self.dir.join("hook.sock")
    }

    /// Makes it, with links to `files` of the user's config directory in its own.
    pub fn prepare(&self, files: &[String], user_claude: &Path) -> Result<(), String> {
        for d in ["", "claude", "tmp", "home"] {
            let dir = self.dir.join(d);
            let failed = |e| format!("the session's own directory {}: {e}", dir.display());
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(failed)?;
            if dir.symlink_metadata().map_err(failed)?.is_symlink() {
                return Err(format!("{} is a link, which the session made: it is not started again", dir.display()));
            }
        }
        for f in files {
            let (from, to) = (user_claude.join(f), self.claude().join(f));
            if from.exists() && to.symlink_metadata().is_err() {
                symlink(&from, &to).map_err(|e| format!("linking {}: {e}", to.display()))?;
            }
        }
        Ok(())
    }

    /// Links the memory of `project` in its config directory to the profile's, and says where that is.
    pub fn remember(&self, records: &dyn Records, project: &Path) -> Result<Option<PathBuf>, String> {
        let (Some(link), Some(memory)) =
            (records.memory(&self.claude(), project), records.memory(&self.shared, project))
        else {
            return Ok(None);
        };
        let failed = |e| format!("the project's memory {}: {e}", memory.display());
        std::fs::create_dir_all(&memory).map_err(failed)?;
        if link.symlink_metadata().is_err() {
            self.make(link.parent().expect("in its config directory"))?;
            symlink(&memory, &link).map_err(failed)?;
        }
        Ok(Some(memory))
    }

    /// Whether `path` is in it once links are followed.
    pub fn has(&self, path: &Path) -> bool {
        crate::fork::within(&self.dir, path)
    }

    /// Makes a directory in it.
    pub fn make(&self, dir: &Path) -> Result<(), String> {
        if !self.has(dir) {
            return Err(format!("{} leads out of the sandbox's own directory", dir.display()));
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
    }
}
