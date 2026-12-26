//! macOS's own sandbox, through mxc, with a profile whose text is ours: mxc's own puts all that is denied last, so that a
//! session's directory could not be allowed inside one that is denied to its siblings, and under open egress it leaves
//! every unix socket of the machine in reach that nobody named, a tmux server's as well ([[EXP-20261225-n6ffnc]]).

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use super::{Child, Containment, May, Network, Prepared, Rule};

pub struct Seatbelt;

/// What any program needs to start.
const BASE: &str = include_str!("base.sb");

/// The resolver, by which every name is looked up.
const RESOLVER: &str = "/private/var/run/mDNSResponder";

/// With a path these are of unix sockets alone. Named one by one, as an operation that a rule names outranks one that a
/// later rule only means by `network*`.
const SOCKETS: &str = "network-bind network-outbound";

/// The profile's text: of the rules that have a filter the last one that matches holds.
fn text(at: &Prepared) -> String {
    let mut out = BASE.to_string();
    if at.network == Network::Open {
        // Not to this machine by any of its addresses, and to no socket but where a rule below says so. By IPv4 alone: an
        // IPv4 address written as an IPv6 one (`::ffff:127.0.0.1`) is no `localhost` to seatbelt. These four in this order
        // hold; with `ip` for the protocol, or a refusal before the last of what is allowed, 127.0.0.1 answered
        // ([[EXP-20261225-rwyvtp]]). `tests/boxes_net.rs` tries them.
        out += "(allow network-outbound (remote tcp4 \"*:*\"))\n(allow network-outbound (remote udp4 \"*:*\"))\n\
                (deny network-outbound (remote tcp4 \"localhost:*\"))\n(deny network-outbound (remote udp4 \"localhost:*\"))\n\
                (allow network-bind (local ip))\n(allow system-socket)\n";
        let _ = writeln!(out, "(allow network-outbound (literal {}))", quoted(Path::new(RESOLVER)));
    }
    if let Some(port) = at.egress.as_ref().and_then(|e| e.port()) {
        let _ = writeln!(out, "(allow system-socket)\n(allow network-outbound (remote tcp4 \"localhost:{port}\"))");
    }
    if let Some(dir) = developer_dir() {
        let _ = writeln!(out, "(allow file-read* (subpath {}))", quoted(&dir));
    }
    for r in &at.rules {
        let path = quoted(&rooted(&r.path));
        let _ = match r.may {
            May::Never | May::Nothing => {
                writeln!(out, "(deny file-read* file-read-metadata file-write* {SOCKETS} (subpath {path}))")
            }
            May::Read => writeln!(
                out,
                "(allow file-read* file-read-metadata (subpath {path}))\n(deny file-write* {SOCKETS} (subpath {path}))"
            ),
            May::Connect => writeln!(out, "(allow file-read-metadata network-outbound (subpath {path}))"),
            May::Write => writeln!(out, "(allow file-read* file-read-metadata file-write* {SOCKETS} (subpath {path}))"),
        };
    }
    for dir in on_the_way(&at.rules) {
        let _ = writeln!(out, "(allow file-read-metadata (literal {}))", quoted(&dir));
    }
    for dir in pinned(&at.rules) {
        let _ = writeln!(out, "(deny file-write-unlink (literal {}))", quoted(&dir));
    }
    out
}

/// Where Xcode is when it is chosen: `/usr/bin/git` and its like only start what is there.
fn developer_dir() -> Option<PathBuf> {
    let dir = std::fs::read_link("/private/var/db/xcode_select_link").ok().filter(|d| d.is_absolute())?;
    let app = dir.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf);
    Some(app.unwrap_or(dir))
}

/// The directories above what is allowed inside something that is not: a program that follows a path looks at each.
fn on_the_way(rules: &[Rule]) -> BTreeSet<PathBuf> {
    let shut = |p: &Path| rules.iter().any(|r| r.may.is_shut() && p.starts_with(rooted(&r.path)));
    let open = rules.iter().filter(|r| !r.may.is_shut()).map(|r| rooted(&r.path));
    open.flat_map(|p| p.ancestors().skip(1).map(Path::to_path_buf).collect::<Vec<_>>()).filter(|p| shut(p)).collect()
}

/// The directories that may not be renamed. A rule names a path: with one of the directories above it moved, or itself, what
/// it denied would be in reach under another name, and what it granted could be made a link to somewhere else for the
/// next start.
fn pinned(rules: &[Rule]) -> BTreeSet<PathBuf> {
    let writable: Vec<PathBuf> = rules.iter().filter(|r| r.may == May::Write).map(|r| rooted(&r.path)).collect();
    let within = |p: &Path| writable.iter().any(|w| p.starts_with(w));
    let above = rules.iter().map(|r| rooted(&r.path));
    let above = above.flat_map(|p| p.ancestors().map(Path::to_path_buf).collect::<Vec<_>>());
    // A file that may be written is written anew by a rename over it.
    above.filter(|p| within(p) && (p.is_dir() || !writable.contains(p))).collect()
}

/// The kernel compares with where a path leads, and these three are links on every Mac.
fn rooted(path: &Path) -> PathBuf {
    let link = ["/etc", "/tmp", "/var"].into_iter().find(|l| path.starts_with(l));
    link.map_or_else(|| path.to_path_buf(), |_| Path::new("/private").join(path.strip_prefix("/").expect("absolute")))
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""))
}

#[async_trait::async_trait]
impl Containment for Seatbelt {
    #[cfg(all(target_os = "macos", feature = "sandbox"))]
    async fn spawn(&self, at: &Prepared, program: &str, args: &[String]) -> Result<Child, String> {
        use std::os::fd::OwnedFd;

        use mxc_sdk::v1::configs::SeatbeltConfig;
        use mxc_sdk::v1::{self, ContainerRequest, Containment};

        let mut seatbelt = SeatbeltConfig::default();
        seatbelt.profile_override = Some(text(at));
        // `exec`, so the process mxc reports and kills is claude, not the shell around it.
        let words = std::iter::once(program).chain(args.iter().map(String::as_str));
        let command = words.map(|s| format!("'{}'", s.replace('\'', "'\\''"))).collect::<Vec<_>>().join(" ");
        let request = ContainerRequest {
            containment: Containment::Seatbelt(seatbelt),
            environment: Some(at.env.clone()),
            inherit_default_environment: Some(false),
            working_directory: Some(at.cwd.to_string_lossy().into_owned()),
            ..ContainerRequest::new(format!("exec {command}"))
        };
        let mut proc = v1::spawn(request, Default::default()).map_err(|e| format!("starting the sandbox: {e}"))?;
        let stdio = proc
            .take_native_stdio()
            .map_err(|e| format!("the sandbox's pipes: {e}"))?
            .ok_or("the sandbox gave no pipes")?;
        let (Some(stdin), Some(stdout), Some(stderr)) = (stdio.stdin, stdio.stdout, stdio.stderr) else {
            let _ = proc.kill();
            return Err("the sandbox gave no stdin, stdout or stderr".into());
        };
        let reader = |fd: OwnedFd| -> Result<Box<dyn tokio::io::AsyncRead + Send + Unpin>, String> {
            let pipe = tokio::net::unix::pipe::Receiver::from_owned_fd(fd);
            Ok(Box::new(pipe.map_err(|e| format!("a sandbox pipe: {e}"))?))
        };
        let stdin =
            tokio::net::unix::pipe::Sender::from_owned_fd(stdin).map_err(|e| format!("the sandbox's stdin: {e}"))?;
        Ok(Child {
            pid: proc.id(),
            stdin: Box::new(stdin),
            stdout: reader(stdout)?,
            stderr: reader(stderr)?,
            proc: super::Proc::Seatbelt(proc),
        })
    }

    #[cfg(not(all(target_os = "macos", feature = "sandbox")))]
    async fn spawn(&self, _at: &Prepared, _program: &str, _args: &[String]) -> Result<Child, String> {
        Err("this node has no seatbelt".into())
    }
}
