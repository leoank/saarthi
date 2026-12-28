//! A sandboxed session's own directory in its profile's, `<state_dir>/s/<id>/`, which it alone is granted (ADR-0105): its
//! config directory, its scratch and its home, and the three sockets by which it reaches the node.
//!
//! Whatever is in it may have been put there by the session, a link to somewhere else too, and the node is not
//! confined: what the node does there goes through [`Own::make`], [`Own::has`], [`open`] and [`list`]. Nor is what it says of itself taken for
//! true: which directory it may work in is written beside it ([`Own::began`]), and a transcript there is its own or nobody's
//! ([`may_hold`]).

use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};

use saarthi_harness::{Files, Harness, Records};

use super::Profile;
use crate::disk::Disk;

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

/// The session's own directory that `path` names a file in, if it names one.
pub fn of(path: &Path) -> Option<&Path> {
    path.ancestors().find(|d| {
        let named = d.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.len() == NAME && *n == name(n));
        named && d.parent().is_some_and(|s| s.ends_with(SESSIONS))
    })
}

/// Opens a file to be read by the node. What was looked at by its name can be another file by the time that it is opened, as
/// a session changes what is in its directory while it runs: so of one there it is the open file that has to lie there. Nor
/// is anything but a file read, which could keep the node waiting.
pub fn open(path: &Path) -> std::io::Result<File> {
    match of(path) {
        Some(own) => open_in(own, path),
        None => {
            let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path)?;
            let is = file.metadata()?.is_file();
            is.then_some(file).ok_or_else(|| std::io::Error::other("it is no file"))
        }
    }
}

/// The same of a directory that sandboxed sessions write in, as the memory of a project, and is no one's own.
pub fn open_in(dir: &Path, path: &Path) -> std::io::Result<File> {
    lying_in(dir, std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path)?)
}

/// Writes a whole file there: nothing is in it before it is known where it lies.
pub fn write_in(dir: &Path, path: &Path, content: impl AsRef<[u8]>) -> std::io::Result<()> {
    // Through a link it would make a file elsewhere before that is seen.
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    let mut file = lying_in(dir, open.open(path)?)?;
    file.set_len(0)?;
    std::io::Write::write_all(&mut file, content.as_ref())
}

/// An open file, if it is one and lies in `dir`. Of one that has another name too nobody can say where that is.
fn lying_in(dir: &Path, file: File) -> std::io::Result<File> {
    let about = file.metadata()?;
    let inside = about.is_file() && about.nlink() <= 1 && lies_at(&file)?.starts_with(dir.canonicalize()?);
    inside.then_some(file).ok_or_else(|| std::io::Error::other("it leads out of the sandbox's own directory"))
}

/// The files in a directory; in a session's own none where that is a link out of it.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let out = of(dir).is_some_and(|own| !crate::fork::within(own, dir));
    let all = (!out).then(|| std::fs::read_dir(dir).ok()).flatten();
    all.into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// Where an open file is.
fn lies_at(file: &File) -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    return std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()));
    #[cfg(not(target_os = "linux"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut path = [0u8; libc::PATH_MAX as usize];
        // SAFETY: it writes a path of at most PATH_MAX, with its end.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, path.as_mut_ptr()) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let end = path.iter().position(|b| *b == 0).unwrap_or(path.len());
        Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&path[..end])))
    }
}

#[cfg(test)]
#[test]
fn a_file_in_a_sessions_own_directory_is_opened_where_it_lies() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let own = dir.path().join("box/s/0a1b2c3d4e5f4789");
    std::fs::create_dir_all(own.join("claude")).unwrap();
    let (key, link, pipe) = (dir.path().join("key"), own.join("claude/link"), own.join("claude/pipe"));
    std::fs::write(&key, "k").unwrap();
    std::fs::write(own.join("claude/its"), "i").unwrap();
    symlink(&key, &link).unwrap();
    symlink(dir.path(), own.join("up")).unwrap();
    std::fs::hard_link(&key, own.join("claude/hard")).unwrap();
    let c = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
    // SAFETY: a path with its end.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    assert!(open(&own.join("claude/its")).is_ok() && open(&key).is_ok());
    for bad in [
        link,
        pipe,
        own.join("claude/hard"),
        own.join("up/key"),
        own.join("claude/../../../../key"),
        own.join("claude"),
    ] {
        assert!(open(&bad).is_err(), "{}", bad.display());
    }
    // What is to be written is written nowhere else either, and the file there keeps what it has.
    for bad in ["claude/link", "claude/hard", "up/key"] {
        assert!(write_in(&own, &own.join(bad), "x").is_err(), "{bad}");
    }
    assert_eq!(std::fs::read_to_string(&key).unwrap(), "k");
    write_in(&own, &own.join("claude/its"), "").unwrap();
    assert_eq!((list(&own.join("claude")).len(), list(&own.join("up")).len()), (4, 0));
    // A link to it of the user's own making, as where the state directory is on another disk.
    symlink(dir.path().join("box"), dir.path().join("too")).unwrap();
    assert!(open(&dir.path().join("too/s/0a1b2c3d4e5f4789/claude/its")).is_ok());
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

    /// Every directory in which there may be a session of it of this harness.
    pub fn dirs_of(&self, harness: &dyn Harness) -> Vec<PathBuf> {
        let each = self.sandboxed().and_then(|s| std::fs::read_dir(s.join(SESSIONS)).ok());
        let each = each.into_iter().flatten().flatten().map(|d| d.path().join(harness.folder())).filter(|d| d.is_dir());
        self.shared().filter(|d| d.ends_with(harness.folder())).into_iter().chain(each).collect()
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

    /// Where a harness keeps its own there.
    pub fn config(&self, harness: &dyn Harness) -> PathBuf {
        self.dir.join(harness.folder())
    }

    pub fn api_socket(&self) -> PathBuf {
        self.dir.join("api.sock")
    }

    pub fn hook_socket(&self) -> PathBuf {
        self.dir.join("hook.sock")
    }

    /// By which it calls the hub as itself ([`crate::own_socket`]).
    pub fn control_socket(&self) -> PathBuf {
        self.dir.join("control.sock")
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

    /// Takes away what is not to last of a harness's own directory: what the session wrote there would count from now on.
    pub fn clear(&self, harness: &dyn Harness) -> Result<(), String> {
        let (Some(lasting), dir) = (harness.lasting(), self.config(harness)) else { return Ok(()) };
        if dir.symlink_metadata().is_err() {
            return Ok(());
        }
        if !self.has(&dir) {
            return Err(format!("{} leads out of the sandbox's own directory", dir.display()));
        }
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if lasting.iter().any(|l| entry.file_name() == *l) {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            let gone = if is_dir { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            gone.map_err(|e| format!("{} could not be cleared: {e}", path.display()))?;
        }
        Ok(())
    }

    /// Makes it, with links to `files` of the user's directory of the harness, `user`, in its own.
    pub fn prepare(&self, harness: &dyn Harness, files: &[String], user: &Path) -> Result<(), String> {
        for d in ["", harness.folder(), "tmp", "home"] {
            let dir = self.dir.join(d);
            let failed = |e| format!("the session's own directory {}: {e}", dir.display());
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(failed)?;
            if dir.symlink_metadata().map_err(failed)?.is_symlink() {
                return Err(format!("{} is a link, which the session made: it is not started again", dir.display()));
            }
        }
        for f in files {
            let (from, to) = (user.join(f), self.config(harness).join(f));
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

/// What a harness reads for a hook of the session: nothing that is not in it.
impl Files for Own {
    fn head(&self, path: &Path, max: usize) -> Option<String> {
        self.has(path).then(|| Disk.head(path, max))?
    }

    fn list(&self, dir: &Path) -> Vec<PathBuf> {
        if self.has(dir) { Disk.list(dir) } else { Vec::new() }
    }
}
