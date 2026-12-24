//! A client's command (ADR-0084), as `ssh host command` runs one: on `OpenExec` the node
//! dials `ExecStream` back to the hub, naming it, and runs the command with the owner's
//! shell (`$SHELL -c`, in their home), with no terminal: its stdin is what comes down, its
//! stdout and stderr go up apart, as they come, and then its exit status. The client going
//! away kills it. Only with `--terminal`: a command is as much as a shell.

use std::process::Stdio;
use std::sync::Arc;

use saarthi_proto::node::v1::{ExecIn, ExecOut, OpenExec};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::hub_client::HubClient;

/// The most of its output one message carries.
const CHUNK: usize = 64 * 1024;

/// Serves one `OpenExec`; `allowed` is whether the node runs with `--terminal`.
pub async fn open(api: Arc<HubClient>, open: OpenExec, allowed: bool) {
    let (up, up_rx) = mpsc::channel::<ExecOut>(64);
    let _ = up.send(ExecOut { id: open.id.clone(), ..Default::default() }).await;
    let down = match api.exec_stream(ReceiverStream::new(up_rx)).await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(id = %open.id, error = %e, "the hub did not take a command's stream");
            return;
        }
    };
    if !allowed {
        return refuse(up, down, "this node runs no commands for clients: it runs without --terminal".into()).await;
    }
    run(&open.id, &open.command, up, down).await;
}

/// Runs `command` with stdin from `down` and its output and exit sent `up`.
pub async fn run(id: &str, command: &str, up: mpsc::Sender<ExecOut>, mut down: tonic::Streaming<ExecIn>) {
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
        Err(e) => return refuse(up, down, format!("it could not start: {e}")).await,
    };
    tracing::info!(%id, "a client's command started");
    let mut stdin = child.stdin.take();
    let out = tokio::spawn(pipe(child.stdout.take().expect("piped"), up.clone(), false));
    let err = tokio::spawn(pipe(child.stderr.take().expect("piped"), up.clone(), true));
    let status = loop {
        tokio::select! {
            m = down.message() => match m {
                Ok(Some(ExecIn { stdin: bytes, eof })) => {
                    if let Some(w) = stdin.as_mut()
                        && !bytes.is_empty()
                        && w.write_all(&bytes).await.is_err()
                    {
                        // it closed its stdin: what more comes is dropped
                        stdin = None;
                    }
                    if eof {
                        stdin = None;
                    }
                }
                // The client went away: the command goes with it.
                Ok(None) | Err(_) => {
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
        Err(e) => return refuse(up, down, format!("waiting for it: {e}")).await,
    };
    tracing::info!(%id, code, "a client's command ended");
    let _ = up.send(ExecOut { exited: true, code, ..Default::default() }).await;
    drop(up);
    linger(down).await;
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

async fn pipe(mut from: impl AsyncRead + Unpin, up: mpsc::Sender<ExecOut>, stderr: bool) {
    let mut buf = vec![0u8; CHUNK];
    loop {
        match from.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let bytes = buf[..n].to_vec();
                let m = if stderr {
                    ExecOut { stderr: bytes, ..Default::default() }
                } else {
                    ExecOut { stdout: bytes, ..Default::default() }
                };
                if up.send(m).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Says why it did not run, as an exit.
async fn refuse(up: mpsc::Sender<ExecOut>, down: tonic::Streaming<ExecIn>, why: String) {
    let _ = up.send(ExecOut { exited: true, code: 255, error: why, ..Default::default() }).await;
    drop(up);
    linger(down).await;
}

/// Dropping the call at once would cancel it before the end went out: it is held until the
/// hub, having passed the end on, closes it.
async fn linger(mut down: tonic::Streaming<ExecIn>) {
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(Some(_)) = down.message().await {}
    })
    .await;
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| "/".into())
}
