//! A command on a node for a client, with no terminal (ADR-0084), as `ssh host command`
//! runs one, relayed as a terminal is (ADR-0054): the client opens `Exec` naming the node and
//! the command; the hub asks the node over its `Link` with `OpenExec`; the node runs it and
//! dials `ExecStream` back, naming it; the hub joins the two. The command's stdin goes down
//! the node's stream, its stdout, stderr and exit come up it. The client going away ends the
//! node's stream, which kills the command.

use std::pin::Pin;

use saarthi_proto::control::v1::ExecUp;
use saarthi_proto::node::v1::{ExecIn, ExecOut};
use tokio::sync::mpsc;
use tokio_stream::Stream;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Status, Streaming};

use crate::node_service::Hub;

pub type ToClientStream = Pin<Box<dyn Stream<Item = Result<ExecOut, Status>> + Send>>;
pub type ToNodeStream = Pin<Box<dyn Stream<Item = Result<ExecIn, Status>> + Send>>;

/// Serves a client's `Exec`.
pub async fn open(hub: &Hub, client: &str, mut inbound: Streaming<ExecUp>) -> Result<ToClientStream, Status> {
    let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty stream"))?;
    hub.authz.check(client, "Exec", crate::authz::Res::Node(&first.node_id), serde_json::json!({}))?;
    if first.command.trim().is_empty() {
        return Err(Status::invalid_argument("the first message names the command"));
    }
    let (input, input_rx) = mpsc::channel(32);
    let (to_client, from_node) = mpsc::channel(64);
    // The client's stdin goes down the node's stream once it is open; until then it waits
    // here. The client going away drops `input`, which ends the node's stream.
    let early = first.r#in.clone().filter(|i| !i.stdin.is_empty() || i.eof);
    tokio::spawn(async move {
        if let Some(i) = early
            && input.send(Ok(i)).await.is_err()
        {
            return;
        }
        loop {
            match inbound.message().await {
                Ok(Some(m)) => {
                    if let Some(i) = m.r#in
                        && input.send(Ok(i)).await.is_err()
                    {
                        return;
                    }
                }
                Ok(None) | Err(_) => return,
            }
        }
    });
    hub.live.open_exec(&first.node_id, first.command.clone(), input_rx, to_client).await?;
    tracing::info!(%client, node_id = %first.node_id, "a command started");
    Ok(Box::pin(ReceiverStream::new(from_node)))
}

/// Serves a node's `ExecStream` for the node `node_id`.
pub async fn stream(hub: &Hub, node_id: &str, mut inbound: Streaming<ExecOut>) -> Result<ToNodeStream, Status> {
    let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty stream"))?;
    let Some(pending) = hub.live.take_exec(&first.id, node_id).await else {
        return Err(Status::not_found("no such command is waiting"));
    };
    let to_client = pending.to_client;
    // The node's stream down is the client's stdin until the command has ended and its exit
    // has gone to the client; then it closes, so the node lets go of its call.
    let (down, down_rx) = mpsc::channel(32);
    let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
    let mut input = pending.input;
    tokio::spawn(async move {
        loop {
            tokio::select! {
                m = input.recv() => match m {
                    Some(m) => if down.send(m).await.is_err() { return },
                    None => return,
                },
                _ = &mut stopped => return,
            }
        }
    });
    tokio::spawn(async move {
        let _stop = stop;
        let mut up = Some(first);
        loop {
            let m = match up.take() {
                Some(m) => m,
                None => match inbound.message().await {
                    Ok(Some(m)) => m,
                    Ok(None) => return,
                    Err(e) => {
                        let _ = to_client.send(Err(e)).await;
                        return;
                    }
                },
            };
            if m.stdout.is_empty() && m.stderr.is_empty() && !m.exited {
                continue;
            }
            let exited = m.exited;
            if to_client.send(Ok(ExecOut { id: String::new(), ..m })).await.is_err() || exited {
                return;
            }
        }
    });
    Ok(Box::pin(ReceiverStream::new(down_rx)))
}
