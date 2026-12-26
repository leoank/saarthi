//! What a session in a box may do with which part of the disk, as one list whatever holds it there.

use std::path::{Path, PathBuf};

use super::{Backend, Kept, Network, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum May {
    /// Not even see it, whatever becomes of it outside.
    Never,
    /// Not even see it.
    Nothing,
    Read,
    /// Speak to the sockets there.
    Connect,
    Write,
}

impl May {
    pub fn is_shut(self) -> bool {
        matches!(self, Self::Never | Self::Nothing)
    }
}

/// Of the rules that a path is under the last one holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub path: PathBuf,
    pub may: May,
}

/// What a session is started with, beside its profile.
pub struct Start<'a> {
    pub cwd: &'a Path,
    /// The session's own directory.
    pub own: &'a Path,
    /// The memory of its project, which every session of the profile has.
    pub memory: Option<&'a Path>,
    pub user_claude: &'a Path,
    /// What no box may have ([`super::kept`]).
    pub kept: &'a Kept,
}

/// The profile's grants, a deeper one before the one it is in, then what is kept from every box, then what is the
/// session's own, which lies in what is kept from the others, and last what the profile denies.
pub fn rules(p: &Profile, s: &Start) -> Result<Vec<Rule>, String> {
    let rule = |may: May| move |path: PathBuf| Rule { path, may };
    if s.kept.harness.iter().any(|k| s.cwd == k) {
        return Err(format!(
            "{} has every conversation in it and is kept from every sandbox: start the session elsewhere",
            s.cwd.display()
        ));
    }
    if let Some(k) = s.kept.ours.iter().find(|k| s.cwd.starts_with(k)) {
        return Err(format!(
            "{} is saarthi's own ({}) and kept from every sandbox: start the session elsewhere",
            s.cwd.display(),
            k.display()
        ));
    }
    let claude_files = p.claude_files.iter().map(|f| s.user_claude.join(f));
    // On Linux a directory of its `PATH` that is not granted is not there.
    let programs = p.path.iter().map(PathBuf::from).filter(|_| p.backend == Backend::Bubblewrap);
    let read = std::iter::once(PathBuf::from("/nix/store")).chain(p.readonly.iter().cloned());
    let read = read.chain(claude_files).chain(programs);
    let write = std::iter::once(s.cwd.to_path_buf()).chain(p.readwrite.iter().cloned());
    // Of a path that is named twice the lesser holds.
    let mut out: Vec<Rule> = write.map(rule(May::Write)).chain(read.map(rule(May::Read))).collect();
    // Not granted first and then hidden: what is mounted over a file is gone when somebody replaces the file.
    out.retain(|r| p.shares(&r.path) || !s.kept.never(&r.path));
    out.sort_by_key(|r| real(&r.path).components().count());
    let granted = out.clone();
    // Of the machine's sockets those that the profile's own environment names, as an SSH agent's. Whoever answers there may be
    // on the network, so without one it has to be among what is granted. One that is not there yet may be later, as an
    // agent is that the user starts after the session.
    let named = p.env.values().map(PathBuf::from).filter(|v| v.is_absolute() && (is_socket(v) || !v.exists()));
    let named = named.filter(|v| p.by_itself() == Network::Open && !s.kept.never(v));
    out.extend(named.map(|v| rule(May::Connect)(real(&v))));
    out.push(rule(if p.nix() { May::Connect } else { May::Nothing })(NIX_DAEMON.into()));
    out.extend(s.kept.ours.iter().chain(&s.kept.harness).cloned().map(rule(May::Never)));
    out.extend(granted.into_iter().filter(|r| p.shares(&r.path) || s.kept.named(&r.path)));
    out.extend(s.kept.secrets.iter().cloned().map(rule(May::Never)));
    // By the path it is told, too, where a link leads to the home.
    let its = s.memory.into_iter().chain([s.own]).flat_map(|p| [real(p), p.to_path_buf()]);
    out.extend(its.map(rule(May::Write)));
    out.extend(p.denied.iter().flat_map(|d| [d.clone(), real(d)]).map(rule(May::Nothing)));
    Ok(out)
}

const NIX_DAEMON: &str = "/nix/var/nix/daemon-socket";

fn is_socket(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    path.metadata().is_ok_and(|m| m.file_type().is_socket())
}

/// What of `path` is there with its links followed, and the rest as it is written.
pub fn real(path: &Path) -> PathBuf {
    let there = path.ancestors().find_map(|a| Some((a, a.canonicalize().ok()?)));
    match there {
        Some((a, real)) => real.join(path.strip_prefix(a).expect("an ancestor")).components().collect(),
        None => path.to_path_buf(),
    }
}
