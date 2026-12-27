//! `saarthi connect` and `saarthi cp`: ssh and scp through the hub (ADR-0084), for a machine
//! whose node is linked when a direct ssh is not to be had. `connect host` is a shell on it,
//! over the Terminal relay a phone's shell uses (ADR-0054); `connect host command` runs the
//! command there with no terminal, over the Exec relay, stdin, stdout and stderr apart and
//! its exit status passed back, as `ssh host command` does, so `rsync -e 'saarthi connect'`
//! and `GIT_SSH_COMMAND='saarthi connect'` work; `cp` copies files and folders by running
//! `cat` and `tar` there, as scp does over ssh.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use ratatui::crossterm::terminal;
use saarthi_client::Client;
use saarthi_proto::control::v1::{ExecUp, ListShellsRequest, TerminalUp};
use saarthi_proto::node::v2::{ExecIn, TerminalIn};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

/// What `saarthi connect` was asked for.
pub struct Connect {
    pub host: String,
    /// The command and its arguments, joined with spaces as ssh joins them; empty for a shell.
    pub command: Vec<String>,
    /// Rejoin a shell the machine keeps: `Some("")` for the latest one no one is on.
    pub attach: Option<String>,
    /// List the shells the machine keeps, instead.
    pub list: bool,
}

/// The machine of `user@host` or `host`, as ssh's callers write it.
fn machine(host: &str) -> &str {
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

/// Puts stdin, stdout and stderr back to blocking: a caller such as rsync hands its remote
/// shell non-blocking ends, on which a blocking read sees "would block" as the input's end.
fn blocking_stdio() {
    #[cfg(unix)]
    for fd in 0..3 {
        // SAFETY: fcntl on the process's own standard descriptors.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 && flags & libc::O_NONBLOCK != 0 {
                libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
            }
        }
    }
}

/// Runs `saarthi connect`; its exit status.
pub async fn connect(mut client: Client, c: Connect) -> Result<i32> {
    blocking_stdio();
    let node_id = client.node_id(machine(&c.host)).await?;
    if c.list {
        let shells = client.list_shells(ListShellsRequest { node_id }).await?.into_inner().shells;
        for s in shells {
            println!(
                "{}  {} attached  {}",
                s.id,
                s.clients,
                if s.title.is_empty() { "(no title)".into() } else { crate::plain::name(&s.title) }
            );
        }
        return Ok(0);
    }
    if !c.command.is_empty() {
        let stdin = tokio::io::stdin();
        return exec(
            &mut client,
            &node_id,
            &c.command.join(" "),
            Some(stdin),
            &mut tokio::io::stdout(),
            &mut tokio::io::stderr(),
        )
        .await;
    }
    let shell_id = match c.attach.as_deref() {
        None => String::new(),
        Some("") => {
            let shells = client.list_shells(ListShellsRequest { node_id: node_id.clone() }).await?.into_inner().shells;
            shells.into_iter().filter(|s| s.clients == 0).max_by_key(|s| s.started_ms).map(|s| s.id).ok_or_else(
                || {
                    anyhow!(
                        "{} keeps no shell that no one is on; `saarthi connect {} --list` lists them",
                        c.host,
                        c.host
                    )
                },
            )?
        }
        Some(id) => id.to_string(),
    };
    shell(&mut client, &node_id, &c.host, shell_id).await
}

/// A shell on the node in this terminal, in raw mode until it ends or `~.` leaves it.
async fn shell(client: &mut Client, node_id: &str, host: &str, shell_id: String) -> Result<i32> {
    let (cols, rows) = terminal::size().unwrap_or((80, 24));
    let (tx, rx) = mpsc::channel::<TerminalUp>(64);
    let first = TerminalUp {
        node_id: node_id.to_string(),
        r#in: Some(TerminalIn { cols: cols.into(), rows: rows.into(), ..Default::default() }),
        shell_id,
    };
    tx.send(first).await?;
    let mut down = client.terminal(ReceiverStream::new(rx)).await?.into_inner();

    terminal::enable_raw_mode().context("the terminal could not be put in raw mode")?;
    let restore = Restore;

    // Keys, with ssh's escape: `~.` after a newline leaves.
    let keys = tx.clone();
    let (leave, mut left) = mpsc::channel::<()>(1);
    tokio::spawn(async move {
        let mut stdin = tokio::io::stdin();
        let mut buf = [0u8; 4096];
        let mut escape = Escape::default();
        loop {
            let n = match stdin.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };
            let (pass, quit) = escape.feed(&buf[..n]);
            if !pass.is_empty() {
                let up =
                    TerminalUp { r#in: Some(TerminalIn { input: pass, ..Default::default() }), ..Default::default() };
                if keys.send(up).await.is_err() {
                    return;
                }
            }
            if quit {
                let _ = leave.send(()).await;
                return;
            }
        }
    });
    // The window's size as it changes.
    #[cfg(unix)]
    {
        let resizes = tx.clone();
        tokio::spawn(async move {
            let Ok(mut winch) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change()) else {
                return;
            };
            while winch.recv().await.is_some() {
                if let Ok((cols, rows)) = terminal::size() {
                    let up = TerminalUp {
                        r#in: Some(TerminalIn { cols: cols.into(), rows: rows.into(), ..Default::default() }),
                        ..Default::default()
                    };
                    if resizes.send(up).await.is_err() {
                        return;
                    }
                }
            }
        });
    }
    drop(tx);

    let mut out = tokio::io::stdout();
    let mut attached = String::new();
    let ended = loop {
        tokio::select! {
            m = down.message() => match m {
                Ok(Some(m)) => {
                    if !m.shell_id.is_empty() {
                        // It is said in a line to paste, and it is the machine's word.
                        attached = Some(m.shell_id).filter(|id| saarthi_proto::ids::is_id(id)).unwrap_or_default();
                    }
                    if !m.output.is_empty() {
                        out.write_all(&m.output).await?;
                        out.flush().await?;
                    }
                    if !m.ended.is_empty() {
                        break Some(m.ended);
                    }
                }
                Ok(None) => break None,
                Err(e) => {
                    drop(restore);
                    let why = format!("the link to {host} broke: {}", e.message());
                    match attached.as_str() {
                        "" => bail!(why),
                        id => bail!("{why}. The shell goes on there: `saarthi connect {host} --attach {id}` rejoins it"),
                    }
                }
            },
            _ = left.recv() => break None,
        }
    };
    drop(restore);
    match ended {
        // `exit` and its kin: the shell is gone, as an ssh session would be, with its status.
        Some(why) if why == "the shell exited" => Ok(0),
        Some(why) if why.starts_with("the shell exited with ") => {
            Ok(why.rsplit(' ').next().and_then(|c| c.parse().ok()).unwrap_or(1))
        }
        Some(why) => {
            std::eprintln!("\r\nsaarthi: {}", crate::plain::plain(&why));
            Ok(1)
        }
        None => {
            if !attached.is_empty() {
                std::eprintln!(
                    "\r\nsaarthi: left the shell; it goes on on {host}: `saarthi connect {host} --attach {attached}` rejoins it"
                );
            }
            Ok(0)
        }
    }
}

/// Puts the terminal back as it was, however the shell ends.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

/// ssh's escape: a `~` first on a line, then `.`, leaves; `~~` sends one `~`; a `~` then
/// anything else sends both.
#[derive(Default)]
struct Escape {
    /// Not after a newline: a `~` is a `~`.
    mid_line: bool,
    /// A `~` came first on a line, held for what follows.
    tilde: bool,
}

impl Escape {
    /// What to pass on of these keys, and whether to leave.
    fn feed(&mut self, keys: &[u8]) -> (Vec<u8>, bool) {
        let mut pass = Vec::with_capacity(keys.len());
        for &b in keys {
            if self.tilde {
                self.tilde = false;
                match b {
                    b'.' => return (pass, true),
                    b'~' => pass.push(b'~'),
                    _ => pass.extend([b'~', b]),
                }
                self.mid_line = !matches!(b, b'\r' | b'\n');
                continue;
            }
            if b == b'~' && !self.mid_line {
                self.tilde = true;
                continue;
            }
            pass.push(b);
            self.mid_line = !matches!(b, b'\r' | b'\n');
        }
        (pass, false)
    }
}

/// Runs `command` on the node with no terminal: `stdin`'s bytes go to it (None for none),
/// its stdout and stderr to `out` and `err`; its exit status, 255 when it could not run.
async fn exec(
    client: &mut Client,
    node_id: &str,
    command: &str,
    stdin: Option<impl AsyncRead + Unpin + Send + 'static>,
    out: &mut (impl tokio::io::AsyncWrite + Unpin),
    err: &mut (impl tokio::io::AsyncWrite + Unpin),
) -> Result<i32> {
    let (tx, rx) = mpsc::channel::<ExecUp>(32);
    let eof_at_once = stdin.is_none();
    tx.send(ExecUp {
        node_id: node_id.to_string(),
        command: command.to_string(),
        r#in: Some(ExecIn { eof: eof_at_once, ..Default::default() }),
    })
    .await?;
    // The stream stays open until the command ends: its end would be taken for the client
    // leaving, which kills the command.
    let _open = tx.clone();
    if let Some(mut from) = stdin {
        tokio::spawn(async move {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let (bytes, eof) = match from.read(&mut buf).await {
                    Ok(0) | Err(_) => (Vec::new(), true),
                    Ok(n) => (buf[..n].to_vec(), false),
                };
                let up = ExecUp { r#in: Some(ExecIn { stdin: bytes, eof }), ..Default::default() };
                if tx.send(up).await.is_err() || eof {
                    return;
                }
            }
        });
    } else {
        drop(tx);
    }
    let mut down = client.exec(ReceiverStream::new(rx)).await?.into_inner();
    loop {
        match down.message().await? {
            Some(m) => {
                if !m.stdout.is_empty() {
                    out.write_all(&m.stdout).await?;
                    out.flush().await?;
                }
                if !m.stderr.is_empty() {
                    err.write_all(&m.stderr).await?;
                    err.flush().await?;
                }
                if m.exited {
                    if !m.error.is_empty() {
                        err.write_all(format!("saarthi: {}\n", m.error).as_bytes()).await?;
                    }
                    return Ok(m.code);
                }
            }
            None => bail!("the node closed the command's stream before it ended"),
        }
    }
}

/// `host:path` as scp reads it: a colon before any slash; `./a:b` and `/a:b` are local.
fn remote(spec: &str) -> Option<(&str, &str)> {
    let (host, path) = spec.split_once(':')?;
    (!host.is_empty() && !host.contains('/')).then_some((host, path))
}

/// A path quoted for the remote shell; a leading `~/` is the home the command starts in.
fn quote(path: &str) -> String {
    let path = path.strip_prefix("~/").unwrap_or(path);
    let path = if path.is_empty() || path == "~" { "." } else { path };
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// Runs `saarthi cp`: from this machine to one, or from one to this machine, as scp does.
pub async fn cp(mut client: Client, recursive: bool, mut paths: Vec<String>) -> Result<i32> {
    blocking_stdio();
    let dst = paths.pop().context("saarthi cp SRC... DST")?;
    if paths.is_empty() {
        bail!("saarthi cp SRC... DST: no source");
    }
    match remote(&dst) {
        Some((host, to)) => {
            if paths.iter().any(|p| remote(p).is_some()) {
                bail!("copying between two machines is not done: copy to here first");
            }
            let node_id = client.node_id(machine(host)).await?;
            upload(&mut client, &node_id, recursive, &paths, to).await
        }
        None => {
            let mut hosts = paths.iter().map(|p| remote(p).map(|(h, _)| h));
            let host = hosts.next().flatten().context("one side of a copy is a machine: host:path")?;
            if paths.iter().any(|p| remote(p).map(|(h, _)| h) != Some(host)) {
                bail!("the sources are all on one machine, or all here");
            }
            let node_id = client.node_id(machine(host)).await?;
            let from: Vec<&str> = paths.iter().map(|p| remote(p).unwrap().1).collect();
            download(&mut client, &node_id, recursive, &from, Path::new(&dst)).await
        }
    }
}

async fn upload(client: &mut Client, node_id: &str, recursive: bool, srcs: &[String], to: &str) -> Result<i32> {
    let mut quiet = tokio::io::sink();
    let mut err = tokio::io::stderr();
    // One file: into the folder if `to` is one, else as `to`.
    if let [src] = srcs
        && Path::new(src).is_file()
    {
        let name = Path::new(src).file_name().context("a file name")?.to_string_lossy().into_owned();
        let (to, name) = (quote(to), quote(&name));
        let command = format!("if [ -d {to} ]; then cat > {to}/{name}; else cat > {to}; fi");
        let file = tokio::fs::File::open(src).await.with_context(|| format!("reading {src}"))?;
        return exec(client, node_id, &command, Some(file), &mut quiet, &mut err).await;
    }
    for src in srcs {
        let p = Path::new(src);
        if p.is_dir() && !recursive {
            bail!("{src} is a folder: -r copies folders");
        }
        if !p.exists() {
            bail!("{src}: no such file");
        }
    }
    // Several, or folders: a tar of them, unpacked into the folder `to`.
    let mut tar = tokio::process::Command::new("tar");
    tar.arg("-cf").arg("-");
    for src in srcs {
        let p = Path::new(src.trim_end_matches('/'));
        let parent = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        tar.arg("-C").arg(parent).arg(p.file_name().context("a file name")?);
    }
    let mut tar = tar.stdout(std::process::Stdio::piped()).spawn().context("running tar")?;
    let stream = tar.stdout.take().expect("piped");
    let to = quote(to);
    let command = format!("mkdir -p {to} && tar -xf - -C {to}");
    let code = exec(client, node_id, &command, Some(stream), &mut quiet, &mut err).await?;
    if !tar.wait().await?.success() {
        bail!("tar could not read the sources");
    }
    Ok(code)
}

async fn download(client: &mut Client, node_id: &str, recursive: bool, srcs: &[&str], dst: &Path) -> Result<i32> {
    let mut err = tokio::io::stderr();
    let into_dir = dst.is_dir();
    if !recursive {
        if srcs.len() > 1 && !into_dir {
            bail!("{} is not a folder, for several files", dst.display());
        }
        for src in srcs {
            let name = Path::new(src).file_name().map(|n| n.to_owned()).unwrap_or_else(|| "file".into());
            let target: PathBuf = if into_dir { dst.join(name) } else { dst.to_path_buf() };
            let mut file =
                tokio::fs::File::create(&target).await.with_context(|| format!("writing {}", target.display()))?;
            let code =
                exec(client, node_id, &format!("cat {}", quote(src)), None::<tokio::io::Empty>, &mut file, &mut err)
                    .await?;
            file.flush().await?;
            if code != 0 {
                let _ = tokio::fs::remove_file(&target).await;
                return Ok(code);
            }
        }
        return Ok(0);
    }
    // Folders: a tar of them there, unpacked here.
    tokio::fs::create_dir_all(dst).await?;
    let mut parts = Vec::new();
    for src in srcs {
        let src = src.trim_end_matches('/');
        let (parent, name) = match src.rsplit_once('/') {
            Some((p, n)) => (if p.is_empty() { "/" } else { p }, n),
            None => (".", src),
        };
        parts.push(format!("-C {} {}", quote(parent), quote(name)));
    }
    let mut tar = tokio::process::Command::new("tar")
        .arg("-xf")
        .arg("-")
        .arg("-C")
        .arg(dst)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .context("running tar")?;
    let mut into = tar.stdin.take().expect("piped");
    let code =
        exec(client, node_id, &format!("tar -cf - {}", parts.join(" ")), None::<tokio::io::Empty>, &mut into, &mut err)
            .await?;
    into.shutdown().await.ok();
    drop(into);
    if !tar.wait().await?.success() {
        bail!("tar could not unpack what came");
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_escape_leaves_on_tilde_dot_first_on_a_line_and_passes_the_rest() {
        let mut e = Escape::default();
        assert_eq!(e.feed(b"ls\r"), (b"ls\r".to_vec(), false));
        assert_eq!(e.feed(b"~~x"), (b"~x".to_vec(), false), "~~ sends one");
        assert_eq!(e.feed(b"a~."), (b"a~.".to_vec(), false), "not first on a line");
        assert_eq!(e.feed(b"\r~"), (b"\r".to_vec(), false), "held");
        assert_eq!(e.feed(b"."), (Vec::new(), true));
        let mut e = Escape::default();
        assert_eq!(e.feed(b"~q"), (b"~q".to_vec(), false));
    }

    #[test]
    fn paths_read_as_scp_reads_them() {
        assert_eq!(remote("lgspark1:/tmp/x"), Some(("lgspark1", "/tmp/x")));
        assert_eq!(remote("ank@lgspark1:x"), Some(("ank@lgspark1", "x")));
        assert_eq!(remote("./a:b"), None);
        assert_eq!(remote("/a:b"), None);
        assert_eq!(remote("plain"), None);
        assert_eq!(machine("ank@lgspark1"), "lgspark1");
        assert_eq!(quote("~/a b"), "'a b'");
        assert_eq!(quote(""), "'.'");
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}
