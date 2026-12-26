//! What a session in a sandbox left in its scratch and its home goes a while after it is over; its conversation stays, for
//! history, a resume and a fork. The node deletes here what a session made, and is not confined, so nothing it finds is
//! trusted: the two directories are moved out of the session's own by descriptors, which no link leads elsewhere, to a
//! directory where no session ever writes, and emptied there without following one.

use std::ffi::{CStr, CString};
use std::io::{Error, ErrorKind, Result};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::own::{NAME, Own, SESSIONS, name};
use super::{Profile, real};

/// How long after its end.
pub const AFTER: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Beside the sessions' own directories, and no name of one.
const GONE: &str = "gone";

const PARTS: [&CStr; 2] = [c"home", c"tmp"];

impl Profile {
    /// Its sessions that were last there before `then` and have something to go. Those alone that the node wrote down
    /// ([`Own::begin`]).
    pub fn last_there_before(&self, then: SystemTime) -> Vec<Own> {
        let (Some(state), Some(shared)) = (self.sandboxed(), self.shared()) else { return Vec::new() };
        let all = std::fs::read_dir(state.join(SESSIONS)).into_iter().flatten().flatten();
        all.filter_map(|e| {
            let file = e.path();
            let id = file.file_stem()?.to_str().filter(|n| n.len() == NAME && *n == name(n))?;
            let meta = file.symlink_metadata().ok()?;
            let old = file.extension()? == "cwd" && meta.is_file() && meta.modified().ok()? < then;
            let own = Own { dir: file.with_file_name(id), shared: shared.clone() };
            let left = |d: &str| own.dir.join(d).symlink_metadata().is_ok();
            (old && (left("home") || left("tmp"))).then_some(own)
        })
        .collect()
    }

    /// Deletes what was put aside, now or before the node was stopped in the middle of it.
    pub fn empty(&self) -> Result<()> {
        match self.sandboxed().map(|s| s.join(SESSIONS).join(GONE)) {
            Some(gone) if gone.symlink_metadata().is_ok_and(|m| m.is_dir()) => empty(&gone),
            _ => Ok(()),
        }
    }
}

impl Own {
    /// Moves its scratch and its home to where they are deleted.
    pub fn put_aside(&self) -> Result<()> {
        let sessions = open_dir(libc::AT_FDCWD, &text(&real(self.dir.parent().expect("in its profile's")))?)?;
        let its = text(Path::new(self.dir.file_name().expect("its name")))?;
        let own = open_dir(sessions.as_raw_fd(), &its)?;
        let gone = CString::new(GONE).expect("no NUL");
        // SAFETY: a plain call on a descriptor that is open, as those below.
        unsafe { libc::mkdirat(sessions.as_raw_fd(), gone.as_ptr(), 0o700) };
        move_parts(&own, &open_dir(sessions.as_raw_fd(), &gone)?)
    }
}

/// Whatever became of the path of `own` since it was opened.
fn move_parts(own: &OwnedFd, gone: &OwnedFd) -> Result<()> {
    for part in PARTS {
        // To be moved a directory has to be writable, and may have been locked.
        if let Ok(dir) = open_dir(own.as_raw_fd(), part) {
            #[cfg(target_os = "macos")]
            unsafe {
                libc::fchflags(dir.as_raw_fd(), 0)
            };
            unsafe { libc::fchmod(dir.as_raw_fd(), 0o700) };
        } else {
            unsafe { libc::fchmodat(own.as_raw_fd(), part.as_ptr(), 0o700, libc::AT_SYMLINK_NOFOLLOW) };
        }
        let to = CString::new(uuid::Uuid::new_v4().simple().to_string()).expect("no NUL");
        if unsafe { libc::renameat(own.as_raw_fd(), part.as_ptr(), gone.as_raw_fd(), to.as_ptr()) } != 0 {
            let e = Error::last_os_error();
            if e.kind() != ErrorKind::NotFound {
                return Err(e);
            }
        }
    }
    Ok(())
}

fn text(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(Error::other)
}

/// A directory, and no link to one.
fn open_dir(at: RawFd, path: &CStr) -> Result<OwnedFd> {
    let how = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    let fd = unsafe { libc::openat(at, path.as_ptr(), how) };
    if fd < 0 {
        return Err(Error::last_os_error());
    }
    // SAFETY: it was just opened, for whoever gets it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Empties `gone`, in which nobody else writes. A directory's own directories are moved up beside it first, so that one may be
/// as deep as a session could make it: neither the stack nor a path's length grows with it.
fn empty(gone: &Path) -> Result<()> {
    let mut failed = None;
    let mut dirs = Vec::new();
    let mut each = |path: PathBuf, dirs: &mut Vec<PathBuf>| {
        let done = unlock(&path).and_then(|is_dir| match is_dir {
            true => {
                let to = gone.join(uuid::Uuid::new_v4().simple().to_string());
                std::fs::rename(&path, &to).map(|()| dirs.push(to))
            }
            false => std::fs::remove_file(&path),
        });
        done.map_err(|e| failed = Some(e)).is_ok()
    };
    let within = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
    };
    for path in within(gone) {
        each(path, &mut dirs);
    }
    while let Some(dir) = dirs.pop() {
        // Again until it is empty, or nothing more can be done.
        while within(&dir).into_iter().fold(false, |any, path| each(path, &mut dirs) | any) {}
        let _ = std::fs::remove_dir(&dir);
    }
    failed.map_or(Ok(()), Err)
}

/// Takes from what is at `path` what keeps it from being deleted; whether it is a directory, and no link to one.
fn unlock(path: &Path) -> Result<bool> {
    #[cfg(target_os = "macos")]
    // SAFETY: a plain call with a path that lives as long.
    unsafe {
        libc::lchflags(text(path)?.as_ptr(), 0)
    };
    let is_dir = path.symlink_metadata()?.is_dir();
    if is_dir {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(is_dir)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::containment::{Backend, Profiles};

    const ID: &str = "0a1b2c3d-4e5f-4789-8abc-def012345678";

    /// A profile, a session of it with something in each of its directories, and a directory outside that has to stay.
    fn world() -> (tempfile::TempDir, Profile, Own, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let text = format!("[profiles.x]\nbackend = \"host\"\nstate_dir = \"{}\"\n", dir.path().join("st").display());
        let all = Profiles::parse(&text, dir.path()).unwrap();
        let p = Profile { backend: Backend::Seatbelt, ..all.all().next().unwrap().clone() };
        let own = p.own(ID).unwrap();
        own.prepare(&saarthi_harness::claude::Claude, &[], dir.path()).unwrap();
        own.begin(Path::new("/w")).unwrap();
        for d in ["claude", "home", "tmp"] {
            std::fs::write(own.dir.join(d).join("made"), "x").unwrap();
        }
        let decoy = dir.path().join("decoy");
        for d in ["home", "tmp", "deep/er"] {
            std::fs::create_dir_all(decoy.join(d)).unwrap();
            std::fs::write(decoy.join(d).join("mine"), "x").unwrap();
        }
        (dir, p, own, decoy)
    }

    fn whole(decoy: &Path) -> bool {
        ["home", "tmp", "deep/er"].iter().all(|d| decoy.join(d).join("mine").exists())
    }

    fn mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn of_a_session_long_over_the_scratch_and_the_home_go_and_the_conversation_stays() {
        let (_dir, p, own, decoy) = world();
        let now = SystemTime::now();
        assert!(p.last_there_before(now - AFTER).is_empty(), "it was there a moment ago");
        let later = now + Duration::from_secs(60);
        assert_eq!(p.last_there_before(later).len(), 1);
        // Links out of it, a link in the place of the other, and what cannot simply be deleted.
        let home = own.dir.join("home");
        std::fs::create_dir_all(home.join("a/b")).unwrap();
        symlink(&decoy, home.join("a/b/out")).unwrap();
        symlink(decoy.join("deep/er/mine"), home.join("a/file")).unwrap();
        std::fs::create_dir_all(home.join("locked/in")).unwrap();
        std::fs::write(home.join("locked/in/f"), "x").unwrap();
        #[cfg(target_os = "macos")]
        for f in ["locked/in/f", "locked/in"] {
            let flagged = unsafe { libc::lchflags(text(&home.join(f)).unwrap().as_ptr(), libc::UF_IMMUTABLE) };
            assert_eq!(flagged, 0);
        }
        mode(&home.join("locked"), 0);
        mode(&home, 0);
        std::fs::remove_dir_all(own.dir.join("tmp")).unwrap();
        symlink(decoy.join("tmp"), own.dir.join("tmp")).unwrap();

        own.put_aside().unwrap();
        p.empty().unwrap();
        assert!(whole(&decoy));
        assert!(own.dir.join("claude/made").exists() && own.began().is_some());
        assert!(!own.dir.join("home").exists() && own.dir.join("tmp").symlink_metadata().is_err());
        assert_eq!(std::fs::read_dir(own.dir.with_file_name(GONE)).unwrap().count(), 0);
        // Nothing is left to go, and it is there again when it is started again.
        assert!(p.last_there_before(later).is_empty());
        own.prepare(&saarthi_harness::claude::Claude, &[], &decoy).unwrap();
        assert_eq!(std::fs::read_dir(own.dir.join("home")).unwrap().count(), 0);
    }

    #[test]
    fn a_link_in_the_place_of_its_own_directory_leads_nowhere_at_any_moment() {
        let (_dir, p, own, decoy) = world();
        let was = own.dir.with_extension("was");
        // Swapped after it was looked at.
        let (open, gone) = (open_dir(libc::AT_FDCWD, &text(&own.dir).unwrap()).unwrap(), own.dir.with_file_name(GONE));
        std::fs::create_dir(&gone).unwrap();
        std::fs::rename(&own.dir, &was).unwrap();
        symlink(&decoy, &own.dir).unwrap();
        move_parts(&open, &open_dir(libc::AT_FDCWD, &text(&gone).unwrap()).unwrap()).unwrap();
        assert!(whole(&decoy) && !was.join("home").exists());
        // And before.
        assert!(own.put_aside().is_err());
        p.empty().unwrap();
        assert!(whole(&decoy));
        // One where the deleted go is not taken for that.
        std::fs::remove_dir(&gone).unwrap();
        symlink(&decoy, &gone).unwrap();
        p.empty().unwrap();
        std::fs::remove_file(&own.dir).unwrap();
        std::fs::rename(&was, &own.dir).unwrap();
        assert!(own.put_aside().is_err());
        assert!(whole(&decoy));
    }

    /// Deeper than a path may be long. It is made from its deepest directory up, each time by a short path: with AppArmor in the
    /// kernel nothing is made below 4096 bytes, not from a descriptor either, though a tree can be moved there.
    #[test]
    fn a_home_as_deep_as_a_session_can_make_it_goes_too() {
        let (_dir, p, own, _) = world();
        let (home, made) = (own.dir.join("home"), own.dir.join("made"));
        let name = "d".repeat(200);
        for _ in 0..400 {
            std::fs::create_dir(&made).unwrap();
            std::fs::rename(&home, made.join(&name)).unwrap();
            std::fs::rename(&made, &home).unwrap();
        }
        own.put_aside().unwrap();
        p.empty().unwrap();
        assert_eq!(std::fs::read_dir(own.dir.with_file_name(GONE)).unwrap().count(), 0);
    }

    /// What cannot be deleted is left for another day, and told, and the rest goes.
    #[cfg(target_os = "macos")]
    #[test]
    fn one_thing_that_cannot_go_keeps_nothing_else() {
        let (_dir, p, own, _) = world();
        let kept = own.dir.join("home/kept");
        std::fs::create_dir(&kept).unwrap();
        std::fs::write(kept.join("f"), "x").unwrap();
        let acl = |how: &str, path: &Path| {
            let done = std::process::Command::new("/bin/chmod").args([how, "everyone deny delete"]).arg(path).status();
            assert!(done.unwrap().success());
        };
        acl("+a", &kept);
        own.put_aside().unwrap();
        assert!(p.empty().is_err());
        let left = || std::fs::read_dir(own.dir.with_file_name(GONE)).unwrap().flatten().next().map(|e| e.path());
        let left_dir = left().expect("what it was in");
        let names: Vec<_> = std::fs::read_dir(&left_dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["kept"], "beside it nothing");
        acl("-a", &left_dir.join("kept"));
        p.empty().unwrap();
        assert!(left().is_none());
    }

    /// Only what the node wrote down is a session's.
    #[test]
    fn what_the_node_did_not_make_is_left() {
        let (_dir, p, own, _) = world();
        std::fs::remove_file(own.dir.with_extension("cwd")).unwrap();
        for d in ["mine", "caches/home"] {
            std::fs::create_dir_all(own.dir.with_file_name(d)).unwrap();
        }
        assert!(p.last_there_before(SystemTime::now() + AFTER).is_empty());
    }
}
