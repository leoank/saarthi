//! The way to the hub by this machine's own node (ADR-0109, 8): a socket that is the user's alone.

use std::path::{Path, PathBuf};

use hyper_util::rt::TokioIo;
use tokio::net::UnixStream;
use tonic::transport::Channel;

/// The socket of this machine's node, when one answers on it: `~/.local/state/saarthi/run/control.sock`. A node with a state
/// directory of its own has it there.
pub fn machines_socket() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    let path = PathBuf::from(home).join(".local/state/saarthi/run/control.sock");
    std::os::unix::net::UnixStream::connect(&path).is_ok().then_some(path)
}

/// A channel over a machine's own socket, connected by the first call. Within a tokio runtime.
pub fn over_socket(path: &Path) -> Channel {
    let path = path.to_path_buf();
    let to = tower::service_fn(move |_| {
        let path = path.clone();
        async move { UnixStream::connect(path).await.map(TokioIo::new) }
    });
    crate::endpoint("http://machine").expect("an address").connect_with_connector_lazy(to)
}
