//! The shell holder (ADR-0078): `saarthi-node shells serve`, a per-user process apart from the
//! node that owns every shell a client opened, each a login shell under a PTY with its screen
//! kept in libghostty-vt, until the shell exits or is killed. Clients attach and detach as
//! they come and go: one attaching gets the screen as it is, then the live output; several
//! may be attached at once, each seeing the same and any typing; the shell takes the size of
//! whoever attached or resized last. The node reaches it over a unix socket, starting one
//! when none answers, so a node restart or upgrade leaves the shells running.

#[cfg(feature = "shells")]
mod holder;
#[cfg(feature = "shells")]
pub mod vt;

#[cfg(feature = "shells")]
pub use holder::{Holder, SCROLLBACK, Service, serve};

use std::path::{Path, PathBuf};
use std::time::Duration;

use saarthi_proto::shells::v1::shells_client::ShellsClient;

/// Where the holder listens unless told: in the runtime directory where there is one (Linux),
/// else beside the node's other state.
pub fn default_socket() -> PathBuf {
    if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| Path::new(d).is_dir()) {
        return PathBuf::from(run).join("saarthi").join("shells.sock");
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/state/saarthi/shells.sock")
}

/// A client of the holder on `socket`.
pub async fn connect(socket: &Path) -> anyhow::Result<ShellsClient<tonic::transport::Channel>> {
    let path = socket.to_path_buf();
    let channel = tonic::transport::Endpoint::from_static("http://shells.saarthi")
        .connect_with_connector(tower::service_fn(move |_: tonic::transport::Uri| {
            let path = path.clone();
            async move {
                Ok::<_, std::io::Error>(hyper_util::rt::TokioIo::new(tokio::net::UnixStream::connect(path).await?))
            }
        }))
        .await?;
    Ok(ShellsClient::new(channel))
}

/// The holder on `socket`, started when none answers: this program as `saarthi-node shells
/// serve`, in a session of its own so it outlives the node, its output in the log beside the
/// socket. Under the node module a holder runs as a service of its own (ADR-0078); this is
/// for a node run by hand.
pub async fn reach(socket: &Path) -> anyhow::Result<ShellsClient<tonic::transport::Channel>> {
    if let Ok(c) = connect(socket).await {
        return Ok(c);
    }
    let exe = std::env::current_exe()?;
    let log = socket.with_extension("log");
    if let Some(dir) = socket.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&log)?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["shells", "serve", "--socket"]).arg(socket);
    cmd.stdin(std::process::Stdio::null()).stdout(file.try_clone()?).stderr(file);
    use std::os::unix::process::CommandExt;
    // Its own session: the node's ending, or a signal to its group, does not reach it.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    tracing::info!(pid = child.id(), socket = %socket.display(), "started a shell holder");
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(c) = connect(socket).await {
            return Ok(c);
        }
    }
    anyhow::bail!("the shell holder did not answer on {}", socket.display())
}
