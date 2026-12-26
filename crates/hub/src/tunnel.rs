//! What a client opens on a node: a shell (ADR-0054), a command (ADR-0084), or a request to one of its local
//! services (ADR-0052, ADR-0057). All three go one way: the hub asks the node over its `Link` with
//! `OpenTunnel`, saying what; the node starts on it and dials `Tunnel` back, naming it; the hub joins the two.
//! What the client sends goes down the node's stream, what the node has comes up it. Either side closing
//! ends both: the client's going away closes the node's, which ends the command and leaves the shell to its holder.

use std::pin::Pin;
use std::task::{Context, Poll};

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Unsure, exec_down, terminal_down};
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::open_tunnel::What;
use saarthi_proto::node::v2::{TunnelDown, TunnelUp, tunnel_down, tunnel_up};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};
use tonic::{Status, Streaming};

use crate::authz::Res;
use crate::node_service::Hub;
use crate::who::Who;

pub type ToNodeStream = ReceiverStream<Result<TunnelDown, Status>>;

/// Headers that belong to one hop, or that the node sets itself.
fn passes(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

/// The last thing said of what was opened: nothing goes down any more, and the node may let go of its call.
fn last(m: &tunnel_up::Body) -> bool {
    use tunnel_up::Body::*;
    match m {
        Terminal(t) => matches!(t.body, Some(terminal_down::Body::Ended(_))),
        Exec(e) => matches!(e.body, Some(exec_down::Body::Exited(_))),
        Failed(_) => true,
        Id(_) | Service(_) => false,
    }
}

/// What the node says of what was opened, for as long as the client listens and may.
pub struct Opened {
    from_node: ReceiverStream<Result<tunnel_up::Body, Status>>,
    watch: tokio::task::AbortHandle,
}

impl Stream for Opened {
    type Item = Result<tunnel_up::Body, Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.from_node).poll_next(cx)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.watch.abort();
    }
}

/// Opens something on `node` for a client. `down` is what the client sends after it; what waits there until
/// the node is there goes to it then.
pub async fn open(
    hub: &Hub,
    client: &Who,
    node: &str,
    mut what: What,
    mut down: impl Stream<Item = Result<tunnel_down::Body, Status>> + Send + Unpin + 'static,
) -> Result<Opened, Status> {
    let refused = |why: &str| Err(Status::invalid_argument(why));
    let action = match &mut what {
        What::Terminal(_) => "Terminal",
        What::Exec(_) => "Exec",
        What::Service(_) => "ServiceRequest",
    };
    hub.authz.check(client, action, Res::Node(node), serde_json::json!({}))?;
    match &mut what {
        What::Terminal(t) if t.size.is_none_or(|s| s.cols == 0 || s.rows == 0) => {
            return refused("the first message carries the window size");
        }
        What::Exec(e) if e.command.trim().is_empty() => return refused("the first message names the command"),
        What::Service(s) if !s.path.starts_with('/') => return refused("the path must start with /"),
        What::Service(s) => s.headers.retain(|h| passes(&h.name)),
        _ => {}
    }
    let more = !matches!(&what, What::Service(s) if !s.has_body);
    let (tx, rx) = mpsc::channel(32);
    let news = hub.live.subscribe();
    let (from_node, to_client) = hub.away(node, hub.live.open_tunnel(node, what, rx).await).await?;
    let lost = hub.clone().until_lost(news, client.clone(), action, node.into(), String::new());
    let watch = tokio::spawn(async move {
        let refused = lost.await;
        // It ends with that, and so does what was opened.
        if let Some(to_client) = to_client.upgrade() {
            let _ = to_client.send(Err(refused)).await;
        }
    })
    .abort_handle();
    tracing::info!(%client, %node, action, "opened on a node");
    if more {
        // The client going away drops `tx`, which ends the node's stream.
        tokio::spawn(async move {
            while let Some(m) = down.next().await {
                let gone = m.is_err();
                if tx.send(m.map(|m| TunnelDown { body: Some(m) })).await.is_err() || gone {
                    return;
                }
            }
        });
    }
    Ok(Opened { from_node: ReceiverStream::new(from_node), watch })
}

/// Serves a node's `Tunnel` for the node `node_id`.
pub async fn stream(hub: &Hub, node_id: &str, mut inbound: Streaming<TunnelUp>) -> Result<ToNodeStream, Status> {
    let Some(tunnel_up::Body::Id(id)) = inbound.message().await?.and_then(|m| m.body) else {
        return Err(Status::invalid_argument("the first message names the tunnel"));
    };
    let Some(waiting) = hub.live.take_tunnel(&id, node_id).await else {
        return Err(Status::not_found("nobody waits for this"));
    };
    // The node's stream down is the client's until the last thing has gone up to the client; then it
    // closes, so the node lets go of its call.
    let (down, down_rx) = mpsc::channel(32);
    let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
    let mut from_client = waiting.down;
    tokio::spawn(async move {
        loop {
            tokio::select! {
                m = from_client.recv() => match m {
                    Some(m) => if down.send(m).await.is_err() { return },
                    None => return,
                },
                _ = &mut stopped => return,
            }
        }
    });
    let (to_client, exec) = (waiting.to_client, waiting.exec);
    tokio::spawn(async move {
        let _stop = stop;
        loop {
            let m = match inbound.message().await {
                Ok(Some(m)) => m.body,
                Ok(None) => {
                    if exec {
                        let lost = "how the command ended is not known: it may have run to its end";
                        let _ = to_client.send(Err(fail(lost, Why::Unsure(Unsure {})))).await;
                    }
                    return;
                }
                Err(e) => {
                    let _ = to_client.send(Err(e)).await;
                    return;
                }
            };
            let Some(m) = m else { continue };
            let last = last(&m);
            if to_client.send(Ok(m)).await.is_err() || last {
                return;
            }
        }
    });
    Ok(ReceiverStream::new(down_rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hop_headers_and_host_never_pass() {
        for h in ["Host", "Connection", "Transfer-Encoding", "upgrade"] {
            assert!(!passes(h), "{h}");
        }
        assert!(passes("range"));
        assert!(passes("accept"));
    }
}
