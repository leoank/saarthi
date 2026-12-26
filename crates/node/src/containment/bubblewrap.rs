//! Linux's: `bwrap` called directly, with a user, mount, pid and network namespace of the session's own (ADR-0105,
//! [[EXP-20261225-bey1ps]], [[EXP-20261225-n6fpkk]]). What it is not given is not there, the machine's loopback and abstract
//! sockets too. With an open network `pasta` joins the namespace from beside while the box waits, so that nothing stands
//! between the node and `bwrap`, and goes when the namespace does.

use std::path::{Path, PathBuf};

use super::{Child, Containment, May, Network, Prepared, Rule};

pub struct Bubblewrap;

/// What of the system any program needs, where it is there.
const SYSTEM: [&str; 6] = ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc"];

/// Where the machine's own resolver is found inside, which may listen on its loopback alone.
const RESOLVER: &str = "169.254.1.1";

/// What the box sees of each path so far; the last that a path is under holds, as a mount hides what is below it.
struct Seen(Vec<(PathBuf, May)>);

impl Seen {
    fn may(&self, path: &Path) -> May {
        self.0.iter().rev().find(|(p, _)| path.starts_with(p)).map_or(May::Nothing, |(_, may)| *may)
    }
}

/// The mounts that make what `rules` say. A directory above one of them that the session may write in is mounted on itself, as
/// what something is mounted on cannot be renamed: moved away, what is hidden in it would be in the open for the next box.
///
/// A file cannot be kept for good: the mount over it is gone as soon as somebody outside puts another in its place, as
/// Claude Code does with its login ([[EXP-20261225-rwyvtp]]). Where one that is never to be seen lies in what the session is
/// given, there is no box.
fn mounts(rules: &[Rule]) -> Result<Vec<String>, String> {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let mut out: Vec<String> = SYSTEM.iter().flat_map(|p| ["--ro-bind-try", p, p]).map(String::from).collect();
    let mut seen = Seen(SYSTEM.iter().map(|p| (p.into(), May::Read)).collect());
    let mut held = Vec::new();
    let hold = |real: &Path, seen: &Seen, held: &mut Vec<PathBuf>, out: &mut Vec<String>| {
        let above: Vec<&Path> = real.ancestors().skip(1).filter(|a| seen.may(a) == May::Write).collect();
        for dir in above.into_iter().rev() {
            if !held.iter().any(|h| h == dir) && !seen.0.iter().any(|(p, _)| p == dir) {
                out.extend(["--bind".into(), text(dir), text(dir)]);
                held.push(dir.to_path_buf());
            }
        }
    };
    for r in rules {
        if r.may == May::Never && !r.path.is_dir() {
            let dir = super::real(r.path.parent().unwrap_or(Path::new("/")));
            if !seen.may(&dir).is_shut() || !seen.may(&r.path).is_shut() {
                return Err(format!(
                    "{} is not for a sandbox, and lies in {}, which this one is given: on Linux a single file cannot be \
                     kept from it. Give it the directories there that it is to have, and not the one around them",
                    r.path.display(),
                    dir.display()
                ));
            }
        }
        // What is not there cannot be mounted.
        let Ok(real) = r.path.canonicalize() else { continue };
        if r.may.is_shut() {
            // What it leads to has a rule of its own.
            if real == r.path && !seen.may(&real).is_shut() {
                hold(&real, &seen, &mut held, &mut out);
                match real.is_dir() {
                    true => out.extend(["--tmpfs".into(), text(&real)]),
                    false => out.extend(["--ro-bind".into(), "/dev/null".into(), text(&real)]),
                }
                seen.0.push((real, r.may));
            }
            continue;
        }
        // A link in a place that a session may write in could be its own, and leads to no more than it has.
        if real != r.path && seen.may(&r.path) == May::Write {
            continue;
        }
        if seen.may(&real) != r.may {
            hold(&real, &seen, &mut held, &mut out);
            let how = if r.may == May::Write { "--bind" } else { "--ro-bind" };
            out.extend([how.into(), text(&real), text(&real)]);
            seen.0.push((real.clone(), r.may));
        }
        if real != r.path && seen.may(&r.path).is_shut() {
            out.extend(["--symlink".into(), text(&real), text(&r.path)]);
            seen.0.push((r.path.clone(), r.may));
        }
    }
    Ok(out)
}

/// All that `bwrap` is told but the program, for a descriptor: in its arguments anybody of the machine could read the
/// environment.
fn arguments(at: &Prepared) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = [
        // The network's too, whatever it is to have.
        "--unshare-user",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--unshare-cgroup-try",
        "--unshare-net",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
    ]
    .map(String::from)
    .into();
    for (name, value) in &at.env {
        out.extend(["--setenv".into(), name.clone(), value.clone()]);
    }
    out.extend(mounts(&at.rules)?);
    out.extend(["--chdir".into(), at.cwd.to_string_lossy().into_owned()]);
    Ok(out)
}

/// A program on the node's own `PATH`, by the name it has there: `pasta` is a link, and tells by it what it is to be.
pub fn on_the_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Why no box can be made here, with what to do about it. `bwrap` is asked for one that holds nothing.
pub fn ready(network: Network) -> Result<(), String> {
    let missing = |name: &str, package: &str| {
        format!("`{name}` is not on the node's PATH: install {package}, which the home-manager module does by itself")
    };
    let bwrap = on_the_path("bwrap").ok_or_else(|| missing("bwrap", "bubblewrap"))?;
    if network == Network::Open && on_the_path("pasta").is_none() {
        return Err(missing("pasta", "passt"));
    }
    let curl = on_the_path("curl").ok_or_else(|| missing("curl", "curl"))?;
    let curl = curl.canonicalize().unwrap_or(curl);
    if !SYSTEM.iter().chain(&["/nix/store"]).any(|d| curl.starts_with(d)) {
        return Err(format!(
            "the hooks need a `curl` that a sandbox has too, in /usr or the Nix store, not {}",
            curl.display()
        ));
    }
    let tried = std::process::Command::new(&bwrap)
        .args(["--unshare-user", "--unshare-pid", "--unshare-net", "--ro-bind", "/", "/", "--proc", "/proc"])
        .args(["--dev", "/dev", "--", "/bin/sh", "-c", ":"])
        .output()
        .map_err(|e| format!("{}: {e}", bwrap.display()))?;
    if tried.status.success() {
        return Ok(());
    }
    let is = |file: &str, value: &str| std::fs::read_to_string(file).is_ok_and(|v| v.trim() == value);
    let said = String::from_utf8_lossy(&tried.stderr).trim().to_string();
    Err(if is("/proc/sys/user/max_user_namespaces", "0") {
        "this machine allows no user namespaces: set user.max_user_namespaces to more than 0 (sysctl) and restart the node"
            .into()
    } else if is("/proc/sys/kernel/unprivileged_userns_clone", "0") {
        "this machine allows user namespaces to root alone: set kernel.unprivileged_userns_clone to 1 (sysctl) and restart \
         the node"
            .into()
    } else if is("/proc/sys/kernel/apparmor_restrict_unprivileged_userns", "1") {
        format!(
            "AppArmor allows user namespaces only to programs it knows, as on Ubuntu, and not to {}: give it a profile with \
             `userns,` in /etc/apparmor.d (the guide has one) and restart the node",
            bwrap.canonicalize().unwrap_or(bwrap).display()
        )
    } else {
        format!("bwrap cannot make a sandbox here: {said}")
    })
}

#[async_trait::async_trait]
impl Containment for Bubblewrap {
    #[cfg(not(target_os = "linux"))]
    async fn spawn(&self, _at: &Prepared, _program: &str, _args: &[String]) -> Result<Child, String> {
        Err("bubblewrap runs only on Linux".into())
    }

    #[cfg(target_os = "linux")]
    async fn spawn(&self, at: &Prepared, program: &str, args: &[String]) -> Result<Child, String> {
        use std::io::{Read, Write};
        use std::os::fd::AsRawFd;
        use std::process::Stdio;

        let failed = |what: &'static str| move |e: std::io::Error| format!("starting the sandbox: {what}: {e}");
        let bwrap = on_the_path("bwrap").ok_or("bwrap is not on the node's PATH")?;
        let open = at.network == Network::Open;
        let (mut told, info) = std::io::pipe().map_err(failed("a pipe"))?;
        let (held, mut go) = std::io::pipe().map_err(failed("a pipe"))?;
        let mut given = arguments(at)?;
        given.extend(["--info-fd".into(), info.as_raw_fd().to_string()]);
        given.extend(["--block-fd".into(), held.as_raw_fd().to_string()]);
        let mut handed = vec![info.as_raw_fd(), held.as_raw_fd()];
        // With a list the names are those that the node gives, and the machine's hosts file is no part of them.
        let files = match (open, &at.egress) {
            (true, _) => vec![("/etc/resolv.conf", linux::resolver())],
            (false, Some(_)) => vec![
                ("/etc/resolv.conf", format!("nameserver {RESOLVER}\n")),
                ("/etc/hosts", "127.0.0.1 localhost\n::1 localhost\n".into()),
            ],
            (false, None) => Vec::new(),
        };
        let mut data = Vec::new();
        for (path, text) in files {
            let Ok(at) = Path::new(path).canonicalize() else { continue };
            let file = linux::in_memory(text.as_bytes()).map_err(failed("its resolver"))?;
            handed.push(file.as_raw_fd());
            given.extend(["--ro-bind-data".into(), file.as_raw_fd().to_string()]);
            given.push(at.to_string_lossy().into_owned());
            data.push(file);
        }
        let given: Vec<u8> = given.iter().flat_map(|a| a.bytes().chain([0])).collect();
        let given = linux::in_memory(&given).map_err(failed("its arguments"))?;

        let mut command = tokio::process::Command::new(&bwrap);
        command.arg("--args").arg(given.as_raw_fd().to_string()).arg("--").arg(program).args(args);
        // The first process inside is bwrap's own, and what it was started with can be read there.
        command.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        handed.push(given.as_raw_fd());
        // SAFETY: two system calls alone, which may be made between fork and exec.
        unsafe {
            command.pre_exec(move || {
                for &fd in &handed {
                    if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                // The kernel's keys that the node has by its session keyring are not the box's, and no namespace parts them.
                // Without keys in the kernel there are none.
                const KEYCTL_JOIN_SESSION_KEYRING: libc::c_long = 1;
                libc::syscall(libc::SYS_keyctl, KEYCTL_JOIN_SESSION_KEYRING, std::ptr::null::<libc::c_char>());
                Ok(())
            });
        }
        let mut child = linux::on_a_lasting_thread(move || command.spawn()).await.map_err(failed("bwrap"))?;
        // Its ends are its own now, so that an end of it is seen.
        drop((info, held, data, given));

        let egress = at.egress.clone();
        let ready = tokio::task::spawn_blocking(move || {
            let mut said = Vec::new();
            let mut byte = [0];
            while !said.ends_with(b"}") && told.read(&mut byte)? == 1 {
                said.push(byte[0]);
            }
            let pid = serde_json::from_slice::<serde_json::Value>(&said).ok().and_then(|v| v["child-pid"].as_u64());
            // It says why on its stderr.
            let pid = pid.ok_or_else(|| std::io::Error::other("bwrap made none"))?;
            if open {
                linux::connect(pid)?;
            }
            if let Some(egress) = egress {
                let (user, net) = linux::namespaces(pid)?;
                egress.open(&user, &net)?;
            }
            go.write_all(b"1")
        });
        let Err(e) = ready.await.map_err(|e| e.to_string())? else { return Ok(Child::of(child)) };
        let _ = child.start_kill();
        let mut said = String::new();
        if let Some(mut err) = child.stderr.take() {
            let _ = tokio::io::AsyncReadExt::read_to_string(&mut err, &mut said).await;
        }
        Err(format!("starting the sandbox: {e}: {}", said.trim()))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs::File;
    use std::io::{Error, Result, Seek, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::sync::{LazyLock, mpsc};

    use super::{RESOLVER, on_the_path};

    /// A file that is nowhere, with `content`, to be read from its start.
    pub fn in_memory(content: &[u8]) -> Result<File> {
        // SAFETY: a descriptor of our own, checked before it is taken.
        let mut file = unsafe {
            let fd = libc::memfd_create(c"saarthi".as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 {
                return Err(Error::last_os_error());
            }
            File::from_raw_fd(fd)
        };
        file.write_all(content)?;
        file.rewind()?;
        Ok(file)
    }

    /// The machine's `resolv.conf` with the one resolver that the box has.
    pub fn resolver() -> String {
        let machines = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        let rest = machines.lines().filter(|l| ["search", "options", "domain"].iter().any(|w| l.starts_with(w)));
        std::iter::once(format!("nameserver {RESOLVER}")).chain(rest.map(String::from)).map(|l| l + "\n").collect()
    }

    /// Runs `f` on a thread that is there as long as the process: `--die-with-parent` holds a box to the thread that
    /// started it, and those of the runtime come and go.
    pub async fn on_a_lasting_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        type Job = Box<dyn FnOnce() + Send>;
        static THREAD: LazyLock<mpsc::Sender<Job>> = LazyLock::new(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::Builder::new()
                .name("sandboxes".into())
                .spawn(move || rx.into_iter().for_each(|job| job()))
                .expect("a thread");
            tx
        });
        let (tx, rx) = tokio::sync::oneshot::channel();
        let runtime = tokio::runtime::Handle::current();
        let job = move || {
            let _in = runtime.enter();
            let _ = tx.send(f());
        };
        THREAD.send(Box::new(job)).expect("it is there as long as the process");
        rx.await.expect("it answers")
    }

    /// The network namespace of the box whose first process is `pid`, after the user namespace that it belongs to.
    pub fn namespaces(pid: u64) -> Result<(OwnedFd, File)> {
        const NS_GET_USERNS: libc::c_ulong = 0xb701;
        let net = File::open(format!("/proc/{pid}/ns/net"))?;
        // SAFETY: it gives a new descriptor.
        let owner = unsafe {
            let fd = libc::ioctl(net.as_raw_fd(), NS_GET_USERNS as _);
            if fd < 0 {
                return Err(Error::last_os_error());
            }
            OwnedFd::from_raw_fd(fd)
        };
        Ok((owner, net))
    }

    /// Joins the box whose first process is `pid` to the network. Its `pasta` ends with the namespace.
    pub fn connect(pid: u64) -> Result<()> {
        let pasta = on_the_path("pasta").ok_or_else(|| Error::other("pasta is not on the node's PATH"))?;
        let (owner, _net) = namespaces(pid)?;
        let done = std::process::Command::new(pasta)
            .args(["--quiet", "--config-net", "-t", "none", "-u", "none", "-T", "none", "-U", "none", "--no-map-gw"])
            .args(["--dns-forward", RESOLVER])
            // By our own, as it closes what it inherits.
            .args(["--userns", &format!("/proc/{}/fd/{}", std::process::id(), owner.as_raw_fd())])
            .args(["--netns", &format!("/proc/{pid}/ns/net")])
            .stdin(std::process::Stdio::null())
            .output()?;
        match done.status.success() {
            true => Ok(()),
            false => Err(Error::other(String::from_utf8_lossy(&done.stderr).trim().to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mounts of a home that is granted whole: what is kept is hidden and one's own put back into it, a tool of the
    /// profile's is a link into the store, and a link where a session writes grants nothing.
    #[test]
    fn a_later_rule_hides_an_earlier_one_and_links_are_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        for d in ["h/st/box/s/1", "h/w", "h/deep/er/kept", "h/deep/er/too", "store/tool", "secret"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("h/token"), "t").unwrap();
        std::os::unix::fs::symlink(dir.join("store/tool"), dir.join("current")).unwrap();
        std::os::unix::fs::symlink(dir.join("secret"), dir.join("h/w/made")).unwrap();
        let rule = |path: &str, may| Rule { path: dir.join(path), may };
        let made = mounts(&[
            rule("store", May::Read),
            rule("h", May::Write),
            rule("current", May::Read),
            rule("h/w/made", May::Read),
            rule("h/st", May::Nothing),
            rule("h/token", May::Nothing),
            rule("nowhere", May::Nothing),
            rule("secret", May::Nothing),
            rule("h/deep/er/kept", May::Nothing),
            rule("h/deep/er/too", May::Read),
            rule("h/st/box/s/1", May::Write),
        ])
        .unwrap();
        let made: Vec<String> =
            made[SYSTEM.len() * 3..].iter().map(|a| a.replace(&*dir.to_string_lossy(), "")).collect();
        let is = "--ro-bind /store /store --bind /h /h --symlink /store/tool /current --tmpfs /h/st \
                  --ro-bind /dev/null /h/token --bind /h/deep /h/deep --bind /h/deep/er /h/deep/er \
                  --tmpfs /h/deep/er/kept --ro-bind /h/deep/er/too /h/deep/er/too --bind /h/st/box/s/1 /h/st/box/s/1";
        assert_eq!(made.join(" "), is);

        // What is never to be seen: a directory is hidden, and a file in what is hidden or not given need not be.
        for (never, may) in
            [("h/st", true), ("h/st/token", true), ("secret/x", true), ("h/token", false), ("h/later", false)]
        {
            let all = [rule("h", May::Write), rule("h/st", May::Never), rule(never, May::Never)];
            assert_eq!(mounts(&all).is_ok(), may, "{never}");
        }
        assert!(mounts(&[rule("h/token", May::Read), rule("h/token", May::Never)]).is_err(), "given by itself");
    }
}
