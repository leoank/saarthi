//! A shell for a client (ADR-0054, ADR-0078), over a [`Tunnel`]: the node attaches it to a shell the
//! holder on this machine keeps, a new one or the one the client names. The holder sends the
//! shell's screen as it is, then its output; what the client types goes in, a resize resizes
//! it. The client hanging up detaches: the shell goes on, for the client to attach to again.
//! The shell ending says why. Only with `--terminal`: a shell is the owner's whole account on
//! this machine.

use std::path::PathBuf;

use saarthi_proto::control::v2::terminal_down::Body as Said;
use saarthi_proto::control::v2::{Size, TerminalDown, terminal_up};
use saarthi_proto::node::v2::{tunnel_down, tunnel_up};
use saarthi_proto::shells::v1::{AttachIn, Open, Resize, attach_in, attach_out};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::tunnel::Tunnel;

fn resize(s: Size) -> Resize {
    Resize { cols: s.cols, rows: s.rows, width_px: s.width_px, height_px: s.height_px }
}

/// Serves a client's shell, a new one running `program`. `holder` is the shell holder's socket.
pub async fn serve(id: &str, open: terminal_up::Open, program: String, holder: PathBuf, tunnel: Tunnel) {
    let Tunnel { up, mut down, open: taken } = tunnel;
    if taken.await.is_err() {
        return;
    }
    let mut client = match crate::shells::reach(&holder).await {
        Ok(c) => c,
        Err(e) => return up.failed(format!("the shell holder is not running: {e}")).await,
    };
    let (to_holder, holder_rx) = mpsc::channel::<AttachIn>(64);
    let first = Open { id: open.shell, program, size: open.size.map(resize) };
    let _ = to_holder.send(AttachIn { body: Some(attach_in::Body::Open(first)) }).await;
    let mut from_holder = match client.attach(ReceiverStream::new(holder_rx)).await {
        Ok(r) => r.into_inner(),
        Err(e) if e.code() == tonic::Code::NotFound => return up.failed(e.message()).await,
        Err(e) => return up.failed(format!("the shell holder refused: {}", e.message())).await,
    };
    let say = async |body| up.send(tunnel_up::Body::Terminal(TerminalDown { body: Some(body) })).await;

    loop {
        tokio::select! {
            m = down.recv() => {
                let Some(m) = m else {
                    // The client went away: detached, the shell goes on.
                    tracing::info!(%id, "a terminal detached by its client");
                    return;
                };
                let body = match m {
                    tunnel_down::Body::Terminal(t) => match t.body {
                        Some(terminal_up::Body::Input(input)) => attach_in::Body::Input(input),
                        Some(terminal_up::Body::Resize(s)) => attach_in::Body::Resize(resize(s)),
                        _ => continue,
                    },
                    _ => continue,
                };
                let _ = to_holder.send(AttachIn { body: Some(body) }).await;
            },
            m = from_holder.message() => match m {
                Ok(Some(m)) => match m.body {
                    Some(attach_out::Body::Attached(a)) => {
                        tracing::info!(%id, shell = %a.id, started = a.started, "a terminal attached");
                        say(Said::Attached(a.id)).await;
                    }
                    Some(attach_out::Body::Output(bytes)) => {
                        if !say(Said::Output(bytes)).await {
                            return;
                        }
                    }
                    Some(attach_out::Body::Ended(why)) => {
                        tracing::info!(%id, %why, "a terminal's shell ended");
                        say(Said::Ended(why)).await;
                        return;
                    }
                    None => {}
                },
                // The holder let go of this client (it fell behind, or the holder went):
                // the stream closes without a reason, and the client attaches again.
                Ok(None) | Err(_) => {
                    tracing::info!(%id, "the shell holder let a terminal go");
                    return;
                }
            },
        }
    }
}
