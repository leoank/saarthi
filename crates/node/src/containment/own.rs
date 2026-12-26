//! A sandboxed session's own directory in its profile's, `<state_dir>/s/<id>/`, which it alone is granted (ADR-0105): its
//! config directory, its scratch and its home, and the two sockets by which it reaches the node.
//!
//! Whatever is in it may have been put there by the session, a link to somewhere else too, and the node is not
//! confined: what the node does there goes through [`Own::make`] and [`Own::has`]. Nor is what it says of itself taken for
//! true: which directory it may work in is written beside it ([`Own::began`]), and a transcript there is its own or nobody's
//! ([`may_hold`]).

use std::os::unix::fs::{DirBuilderExt, symlink};
use std::path::{Path, PathBuf};

use saarthi_harness::Records;

use super::Profile;

/// Short, as `$TMPDIR` is in it and a socket's path has 103 bytes on macOS.
pub(super) const SESSIONS: &str = "s";

/// 60 random bits of the session's id, for the same reason.
pub(super) const NAME: usize = 16;

/// What the hooks of a session in a box are told their socket by.
pub const HOOK_SOCKET: &str = "SAARTHI_HOOK_SOCK";

#[derive(Debug, Clone)]
pub struct Own {
    pub dir: PathBuf,
    /// The profile's one config directory, which every session had until each got its own: a project's memory is there
    /// still, for all of them, and the sessions of that time.
    pub shared: PathBuf,
}

pub(super) fn name(id: &str) -> String {
    id.chars().filter(char::is_ascii_alphanumeric).take(NAME).collect()
}

/// Whether `file` can be a transcript that a session left in the config directory `config`: in one of a session's own no
/// other's, by which it would speak for that one.
pub fn may_hold(config: &Path, file: &Path) -> bool {
    let own = config.parent().filter(|own| own.parent().is_some_and(|s| s.ends_with(SESSIONS)));
    let named = own.and_then(|own| own.file_name()?.to_str()).filter(|n| n.len() == NAME && *n == name(n));
    let id = file.file_stem().unwrap_or_default().to_string_lossy();
    named.is_none_or(|n| n == name(&id))
}

#[cfg(test)]
#[test]
fn a_transcript_in_a_sessions_own_directory_is_that_sessions() {
    let id = "0a1b2c3d-4e5f-4789-8abc-def012345678.jsonl";
    let holds = |config: &str, file: &str| may_hold(Path::new(config), Path::new(file));
    assert!(holds("/st/box/s/0a1b2c3d4e5f4789/claude", id));
    assert!(!holds("/st/box/s/0a1b2c3d4e5f4789/claude", "ffff2c3d-4e5f-4789-8abc-def012345678.jsonl"));
    // A config directory that all share, and one of a node that somebody keeps below an `s`.
    assert!(holds("/st/box/claude", id) && holds("/srv/s/app/claude", id));
}

impl Profile {
    /// The directory of session `id`; none for a profile on the host.
    pub fn own(&self, id: &str) -> Option<Own> {
        let state = self.sandboxed()?;
        Some(Own { dir: state.join(SESSIONS).join(name(id)), shared: state.join("claude") })
    }

    /// The config directory that its sessions shared.
    pub fn shared(&self) -> Option<PathBuf> {
        Some(self.sandboxed()?.join("claude"))
    }

    /// Every config directory in which there may be a session of it.
    pub fn claude_dirs(&self) -> Vec<PathBuf> {
        let each = self.sandboxed().and_then(|s| std::fs::read_dir(s.join(SESSIONS)).ok());
        let each = each.into_iter().flatten().flatten().map(|d| d.path().join("claude")).filter(|d| d.is_dir());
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

    /// The directory that the session was first started in, when it was started here.
    pub fn began(&self) -> Option<PathBuf> {
        std::fs::read_to_string(self.dir.with_extension("cwd")).ok().map(PathBuf::from)
    }

    /// Writes down that it is started in `cwd`, where it cannot say otherwise. One that goes on goes on there.
    pub fn begin(&self, cwd: &Path) -> Result<(), String> {
        let file = self.dir.with_extension("cwd");
        std::fs::write(&file, &*cwd.to_string_lossy()).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Writes down that it is there now, by when that file was last written.
    pub fn still_there(&self) {
        let file = std::fs::File::options().append(true).open(self.dir.with_extension("cwd"));
        let _ = file.and_then(|f| f.set_modified(std::time::SystemTime::now()));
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
