//! The CLI's own way onto the hub's tailnet (ADR-0085): `saarthi agent`, one process per user
//! holding the CLI's one tailnet identity, started on demand by the first command that needs
//! it and gone after ten idle minutes. A start from saved state costs about a second, and two
//! processes on one identity knock each other off the tailnet ([[EXP-20261211-j444nn]]), so
//! every `tui`, `ctl`, `connect` and `cp` goes through this one: each connection to its socket
//! names a host and port on the tailnet and is then carried byte for byte to it.
//!
//! On the socket: the client writes `dial <host:port>\n` and reads `ok\n` or `error <why>\n`,
//! then speaks to the host; `stop\n` ends the agent.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use saarthi_node::identity::Identity;
use saarthi_tailnet::{AuthKey, Options, Tailnet};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

/// How long the agent stays with no connection before it exits.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// How long a first join may take; a later start from saved state takes about a second.
const JOIN: Duration = Duration::from_secs(45);

/// Where the agent keeps its socket, lock, log and the identity's state: `$XDG_STATE_HOME/
/// saarthi/cli`, else `~/.local/state/saarthi/cli`, beside the node's own state and private to
/// the user.
pub fn state_dir() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .context("HOME is not set")?;
    let dir = base.join("saarthi").join("cli");
    saarthi_node::sockets::private_dir(&dir).with_context(|| format!("making {}", dir.display()))?;
    Ok(dir)
}

pub fn socket_path() -> Result<PathBuf> {
    Ok(state_dir()?.join("agent.sock"))
}

/// The identity's device name: `saarthi-cli-<this machine's short name>`.
fn device_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most buf.len() bytes into buf.
    let n = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    let host = if n == 0 {
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).split('.').next().unwrap_or_default().to_lowercase()
    } else {
        String::new()
    };
    if host.is_empty() { "saarthi-cli".into() } else { format!("saarthi-cli-{host}") }
}

/// Runs the agent until it is stopped or idle; another already running makes this one leave.
pub async fn serve(authkey_file: Option<PathBuf>) -> Result<()> {
    let dir = state_dir()?;
    // One agent per user: a second started at the same moment must not bring the identity up
    // beside the first.
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("agent.lock"))?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: flock on a descriptor this process owns; held until it exits.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            tracing::info!("another agent holds the identity; leaving");
            return Ok(());
        }
    }
    let identity = dir.join("cli-tailnet");
    let joined_before = std::fs::read_dir(&identity).map(|mut d| d.next().is_some()).unwrap_or(false);
    // A file of its own, or who this machine is, which has the key among the rest.
    let authkey = authkey_file.filter(|f| f.exists()).and_then(|f| match Identity::load(&f) {
        Ok(Some(own)) => own.tailnet_key.map(AuthKey::Value),
        _ => Some(AuthKey::File(f)),
    });
    if !joined_before && authkey.is_none() {
        bail!(
            "the CLI has not joined the hub's tailnet yet and has no auth key: set `tailnet_authkey_file` in ctl.toml, or use --direct"
        );
    }
    let hostname = device_name();
    tracing::info!(%hostname, joined_before, "the agent starts its tailnet identity");
    let tailnet = Tailnet::start(Options {
        name: "cli".into(),
        dir: identity,
        hostname,
        authkey,
        ephemeral: false,
        give_up_after: Some(JOIN),
    })
    .await
    .context("joining the hub's tailnet")?;
    let socket = dir.join("agent.sock");
    let listener =
        saarthi_node::sockets::bind(&socket).with_context(|| format!("listening on {}", socket.display()))?;
    tracing::info!(socket = %socket.display(), ips = %tailnet.ips(), "the agent is up");
    let open = Arc::new(AtomicUsize::new(0));
    let mut last = Instant::now();
    let (stop, mut stopped) = tokio::sync::mpsc::channel::<()>(1);
    loop {
        tokio::select! {
            got = listener.accept() => {
                let (conn, _) = got?;
                last = Instant::now();
                let (tailnet, open, stop) = (tailnet.clone(), open.clone(), stop.clone());
                open.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    // A client hanging up ends its copy with an error: nothing to report.
                    if let Err(e) = carry(conn, &tailnet, &stop).await {
                        tracing::debug!(error = %format!("{e:#}"), "a connection ended");
                    }
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
            _ = stopped.recv() => break,
            _ = tokio::time::sleep(Duration::from_secs(30)) => {
                if open.load(Ordering::SeqCst) > 0 {
                    last = Instant::now();
                } else if last.elapsed() > IDLE {
                    tracing::info!("idle; the agent leaves");
                    break;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&socket);
    drop(lock);
    Ok(())
}

/// One client's connection: its request, then the bytes both ways.
async fn carry(conn: UnixStream, tailnet: &Arc<Tailnet>, stop: &tokio::sync::mpsc::Sender<()>) -> Result<()> {
    let mut conn = BufReader::new(conn);
    let mut line = String::new();
    conn.read_line(&mut line).await?;
    let line = line.trim();
    if line == "stop" {
        conn.get_mut().write_all(b"ok\n").await?;
        let _ = stop.send(()).await;
        return Ok(());
    }
    let Some(addr) = line.strip_prefix("dial ") else {
        conn.get_mut().write_all(b"error no such request\n").await?;
        return Ok(());
    };
    // Right after a start from saved state the netmap may not name the host yet
    // ([[EXP-20261112-rq8kgc]]): a failed dial is tried again a few times.
    let mut tries = 0;
    let mut remote = loop {
        match tailnet.dial(addr).await {
            Ok(s) => break s,
            Err(_) if tries < 6 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            Err(e) => {
                conn.get_mut().write_all(format!("error {addr}: {e}\n").as_bytes()).await?;
                return Ok(());
            }
        }
    };
    conn.get_mut().write_all(b"ok\n").await?;
    tokio::io::copy_bidirectional(&mut conn, &mut remote).await?;
    Ok(())
}

/// A connection to the agent, started if it is not running; its first join is waited for.
pub async fn up(authkey_file: Option<&Path>) -> Result<UnixStream> {
    let socket = socket_path()?;
    match UnixStream::connect(&socket).await {
        Ok(c) => Ok(c),
        Err(_) => wait_for(&socket, start(authkey_file)?).await,
    }
}

/// A connection to `host:port` on the tailnet through the agent, started if it is not
/// running.
pub async fn dial(addr: &str, authkey_file: Option<&Path>) -> std::io::Result<UnixStream> {
    let mut conn = BufReader::new(up(authkey_file).await.map_err(std::io::Error::other)?);
    conn.get_mut().write_all(format!("dial {addr}\n").as_bytes()).await?;
    let mut reply = String::new();
    conn.read_line(&mut reply).await?;
    match reply.trim().strip_prefix("error ") {
        None if reply.trim() == "ok" => Ok(conn.into_inner()),
        Some(why) => Err(std::io::Error::other(format!("through the tailnet: {why}"))),
        None => Err(std::io::Error::other("the agent did not answer")),
    }
}

/// An agent this command started, and where its output begins in the log.
struct Started {
    process: std::process::Child,
    log: PathBuf,
    from: u64,
}

impl Started {
    /// Why it left, once it has, in its own words. One that found another agent holding the
    /// identity left in good order: that one answers.
    fn failed(&mut self) -> Option<String> {
        if self.process.try_wait().ok()??.success() {
            return None;
        }
        let log = std::fs::read(&self.log).unwrap_or_default();
        let said = String::from_utf8_lossy(log.get(self.from as usize..).unwrap_or_default()).into_owned();
        Some(match said.rsplit_once("Error: ") {
            Some((_, why)) => why.trim().to_string(),
            None => format!("see {}", self.log.display()),
        })
    }
}

/// Starts `saarthi agent` in the background, in a session of its own so it outlives this
/// terminal, its output to `agent.log`.
fn start(authkey_file: Option<&Path>) -> Result<Started> {
    let path = state_dir()?.join("agent.log");
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let from = log.metadata()?.len();
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("agent");
    if let Some(f) = authkey_file {
        cmd.arg("--authkey-file").arg(f);
    }
    cmd.stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid in the child between fork and exec, async-signal-safe.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    let process = cmd.spawn().context("starting saarthi agent")?;
    Ok(Started { process, log: path, from })
}

/// Waits for the agent's socket to answer, a first join taking many seconds, or for the agent
/// to give up.
async fn wait_for(socket: &Path, mut agent: Started) -> Result<UnixStream> {
    let until = Instant::now() + JOIN + Duration::from_secs(5);
    while Instant::now() < until {
        if let Ok(c) = UnixStream::connect(socket).await {
            return Ok(c);
        }
        if let Some(why) = agent.failed() {
            bail!("the agent did not start: {why}");
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Err(anyhow!("the agent did not come up: see {}, or use --direct", agent.log.display()))
}

/// Stops a running agent; whether one was running.
pub async fn stop() -> Result<bool> {
    let Ok(conn) = UnixStream::connect(socket_path()?).await else { return Ok(false) };
    let mut conn = BufReader::new(conn);
    conn.get_mut().write_all(b"stop\n").await?;
    let mut reply = String::new();
    let _ = conn.read_line(&mut reply).await;
    Ok(true)
}
