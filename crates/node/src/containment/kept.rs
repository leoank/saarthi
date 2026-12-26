//! What no box may have, whatever its profile grants: the one list of where saarthi keeps its sockets, its tokens and what is
//! another session's, and of the user's own login and conversations (ADR-0105). It names directories and not the sockets in them, so that one more needs no word here;
//! `tests/boxes.rs` starts a node and fails when it binds a socket that is not in one of them.

use std::path::{Path, PathBuf};

use super::Profiles;
use saarthi_harness::KNOWN;

/// Where this node was told to keep what it would keep elsewhere, and who else listens.
#[derive(Debug, Default)]
pub struct Told {
    pub state_dir: PathBuf,
    pub home: PathBuf,
    pub sockets: Vec<PathBuf>,
    /// Those that hold a token.
    pub files: Vec<PathBuf>,
    /// Where the harness keeps its own of the user's.
    pub harness: Vec<PathBuf>,
}

/// Each path as it is written and as it is with its links followed.
#[derive(Debug, Default)]
pub struct Kept {
    /// Saarthi's own.
    pub ours: Vec<PathBuf>,
    /// The harnesses' directories in the user's home, with every conversation and what else they remember. What a profile
    /// names in one of them it has, `claude_files` and `pi_files` too; to grant what lies around it does not mean it.
    pub harness: Vec<PathBuf>,
    /// The files with the user's own login, which are kept however they are named.
    pub secrets: Vec<PathBuf>,
}

pub fn kept(told: &Told, profiles: &Profiles) -> Kept {
    let state = std::env::var_os("XDG_STATE_HOME").map_or_else(|| told.home.join(".local/state"), PathBuf::from);
    let mut ours = vec![
        told.state_dir.clone(),
        // The machine's node's and the command line's, whoever asks.
        told.home.join(".local/state/saarthi"),
        state.join("saarthi"),
        told.home.join(".config/saarthi"),
        around(&crate::wrapper::default_socket()),
        crate::claude_api::host_socket_dir(),
        around(&crate::shells::default_socket()),
    ];
    ours.extend(told.sockets.iter().map(|s| around(s)));
    ours.extend(told.files.iter().cloned());
    ours.extend(profiles.all().flat_map(|p| p.state_dir.iter().chain(&p.token_file)).cloned());
    ours.extend(KNOWN.iter().flat_map(|h| h.needs(Path::new("")).denied));
    let of = |h: &dyn saarthi_harness::Harness| {
        let named = std::env::var_os(h.config_env(Path::new("")).0).filter(|d| !d.is_empty()).map(PathBuf::from);
        named.into_iter().chain([h.config(&told.home)])
    };
    let dirs: Vec<PathBuf> = told.harness.iter().cloned().chain(KNOWN.into_iter().flat_map(of)).collect();
    let secrets = dirs.iter().flat_map(|d| KNOWN.iter().flat_map(|h| h.secrets(&told.home, d))).collect();
    Kept { ours: both(ours), harness: both(dirs), secrets: both(secrets) }
}

fn both(mut all: Vec<PathBuf>) -> Vec<PathBuf> {
    all.extend(all.clone().iter().map(|p| super::real(p)));
    all.sort();
    all.dedup();
    all
}

impl Kept {
    /// Whether `path` is never a box's, whoever names it.
    pub fn never(&self, path: &Path) -> bool {
        let real = super::real(path);
        self.ours.iter().chain(&self.secrets).any(|k| path.starts_with(k) || real.starts_with(k))
    }

    /// Whether `path` is one that a profile has by naming it in the harness's directory.
    pub fn named(&self, path: &Path) -> bool {
        self.harness.iter().any(|d| path.starts_with(d) && path != d)
    }
}

/// The directory of a socket when it is there for that, and else, as when it was put into a home, the socket.
fn around(socket: &Path) -> PathBuf {
    let dir = socket.parent().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("saarthi")));
    dir.unwrap_or(socket).to_path_buf()
}
