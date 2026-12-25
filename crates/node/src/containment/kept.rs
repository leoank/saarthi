//! What no box may have, whatever its profile grants: the one list of where saarthi keeps its sockets, its tokens and what is
//! another session's (ADR-0105). It names directories and not the sockets in them, so that one more needs no word here;
//! `tests/boxes.rs` starts a node and fails when it binds a socket that is not in one of them.

use std::path::{Path, PathBuf};

use super::Profiles;
use saarthi_harness::Harness;

/// Where this node was told to keep what it would keep elsewhere, and who else listens.
#[derive(Debug, Default)]
pub struct Told {
    pub state_dir: PathBuf,
    pub home: PathBuf,
    pub sockets: Vec<PathBuf>,
    /// Those that hold a token.
    pub files: Vec<PathBuf>,
}

/// Each path as it is written and as it is with its links followed.
pub fn kept(told: &Told, profiles: &Profiles, harness: &dyn Harness) -> Vec<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME").map_or_else(|| told.home.join(".local/state"), PathBuf::from);
    let mut all = vec![
        told.state_dir.clone(),
        // The machine's node's and the command line's, whoever asks.
        told.home.join(".local/state/saarthi"),
        state.join("saarthi"),
        told.home.join(".config/saarthi"),
        around(&crate::wrapper::default_socket()),
        crate::claude_api::host_socket_dir(),
        around(&crate::shells::default_socket()),
    ];
    all.extend(told.sockets.iter().map(|s| around(s)));
    all.extend(told.files.iter().cloned());
    all.extend(profiles.all().flat_map(|p| p.state_dir.iter().chain(&p.token_file)).cloned());
    all.extend(harness.needs(Path::new("")).denied);
    all.extend(all.clone().iter().map(|p| super::real(p)));
    all.sort();
    all.dedup();
    all
}

/// The directory of a socket when it is there for that, and else, as when it was put into a home, the socket.
fn around(socket: &Path) -> PathBuf {
    let dir = socket.parent().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("saarthi")));
    dir.unwrap_or(socket).to_path_buf()
}
