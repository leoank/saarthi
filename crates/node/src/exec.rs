//! A client's command (ADR-0084), as `ssh host command` runs one, over a [`Tunnel`]: the node runs it with the
//! owner's shell (`$SHELL -c`, in their home), with no terminal: its stdin is what comes down, its
//! stdout and stderr go up apart, as they come, and then its exit status. The client going
//! away kills it. Only with `--terminal`: a command is as much as a shell.

use std::process::Stdio;

use saarthi_proto::control::v2::exec_down::Body as Said;
use saarthi_proto::control::v2::{ExecDown, exec_up};
use saarthi_proto::node::v2::{tunnel_down, tunnel_up};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::tunnel::{Tunnel, Up};

/// The most of its output one message carries.
const CHUNK: usize = 64 * 1024;

async fn say(up: &Up, body: Said) -> bool {
    up.send(tunnel_up::Body::Exec(ExecDown { body: Some(body) })).await
}

/// Runs `command` for a client.
pub async fn serve(id: &str, command: &str, tunnel: Tunnel) {
    let Tunnel { up, mut down, open } = tunnel;
    if open.await.is_err() {
        return;
    }
    let mut child = match Command::new(crate::spawner::login_shell())
        .arg("-c")
        .arg(command)
        .current_dir(dirs_home())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // a group of its own, so leaving ends what it started too, as ssh's hangup does
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return up.failed(format!("it could not start: {e}")).await,
    };
    tracing::info!(%id, "a client's command started");
    let mut stdin = child.stdin.take();
    let out = tokio::spawn(pipe(child.stdout.take().expect("piped"), up.clone(), false));
    let err = tokio::spawn(pipe(child.stderr.take().expect("piped"), up.clone(), true));
    let status = loop {
        tokio::select! {
            m = down.recv() => match m {
                Some(tunnel_down::Body::Exec(m)) => match m.body {
                    Some(exec_up::Body::Stdin(bytes)) => {
                        if let Some(w) = stdin.as_mut()
                            && w.write_all(&bytes).await.is_err()
                        {
                            // it closed its stdin: what more comes is dropped
                            stdin = None;
                        }
                    }
                    Some(exec_up::Body::Eof(_)) => stdin = None,
                    _ => {}
                },
                Some(_) => {}
                // The client went away: the command goes with it.
                None => {
                    tracing::info!(%id, "a client's command left by its client");
                    if let Some(pid) = child.id() {
                        // SIGHUP, as a terminal going away sends, then SIGKILL to the rest.
                        unsafe { libc::killpg(pid as i32, libc::SIGHUP) };
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        unsafe { libc::killpg(pid as i32, libc::SIGKILL) };
                    }
                    let _ = child.kill().await;
                    return;
                }
            },
            s = child.wait() => break s,
        }
    };
    // Its output to the end, then how it ended.
    let _ = out.await;
    let _ = err.await;
    let code = match status {
        Ok(s) => code_of(s),
        Err(e) => return up.failed(format!("waiting for it: {e}")).await,
    };
    tracing::info!(%id, code, "a client's command ended");
    say(&up, Said::Exited(code)).await;
}

/// Its exit status, or 128 + the signal that killed it, as a shell says it.
fn code_of(s: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = s.signal() {
            return 128 + sig;
        }
    }
    s.code().unwrap_or(1)
}

async fn pipe(mut from: impl AsyncRead + Unpin, up: Up, stderr: bool) {
    let mut buf = vec![0u8; CHUNK];
    loop {
        match from.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let bytes = buf[..n].to_vec();
                if !say(&up, if stderr { Said::Stderr(bytes) } else { Said::Stdout(bytes) }).await {
                    return;
                }
            }
        }
    }
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| "/".into())
}
