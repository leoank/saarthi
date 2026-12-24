//! The node's unix sockets: how long a path may be, and directories only this user can enter.

use std::io;
use std::path::Path;

use tokio::net::UnixListener;

/// The most bytes a unix socket's path may have, its NUL not counted: 104 bytes of
/// `sun_path` on macOS, 108 on Linux.
const PATH_MAX: usize = if cfg!(target_os = "macos") { 103 } else { 107 };

/// Whether a socket can be at `path`; the error says how long it would be.
pub fn fits(path: &Path) -> io::Result<()> {
    let len = path.as_os_str().len();
    if len > PATH_MAX {
        return Err(io::Error::other(format!(
            "{}: a socket's path would be {len} bytes, and {PATH_MAX} is the most this system takes; choose a shorter state directory",
            path.display()
        )));
    }
    Ok(())
}

/// Makes `dir` if it is missing, for this user only.
pub fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Listens at `path`, in place of a socket left there.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    fits(path)?;
    let _ = std::fs::remove_file(path);
    UnixListener::bind(path)
}

/// Listens at `path` in a directory made private. One where somebody still answers is left to them, as
/// `AddrInUse`: taking it would leave them running where nothing can reach them.
pub fn bind_private(path: &Path) -> io::Result<UnixListener> {
    fits(path)?;
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    bind(path)
}
