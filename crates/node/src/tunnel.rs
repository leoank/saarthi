//! What a client opens on this machine (ADR-0052, ADR-0054, ADR-0084): on `OpenTunnel` the node dials
//! `Tunnel` back to the hub, naming it, and serves a shell (`terminal.rs`), a command (`exec.rs`) or a request
//! to a local service (`services.rs`) over it, until either side closes.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use saarthi_proto::node::v2::open_tunnel::What;
use saarthi_proto::node::v2::{OpenTunnel, TunnelUp, tunnel_down, tunnel_up};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;

use crate::hub_client::HubClient;
use crate::services::Services;

/// How long the hub has to close a tunnel after the last thing went up. Dropped at once, the call would be
/// cancelled before that went out.
const LINGER: Duration = Duration::from_secs(5);

/// The node's end of a tunnel.
pub struct Tunnel {
    pub up: Up,
    /// What the client sends; it ends when the client has gone.
    pub down: mpsc::Receiver<tunnel_down::Body>,
    /// Comes once the hub has taken the tunnel, and fails when it did not.
    pub open: oneshot::Receiver<()>,
}

/// To the client.
#[derive(Clone)]
pub struct Up(mpsc::Sender<TunnelUp>);

impl Up {
    /// `false` when there is nobody any more to say it to.
    pub async fn send(&self, body: tunnel_up::Body) -> bool {
        self.0.send(TunnelUp { body: Some(body) }).await.is_ok()
    }

    pub async fn failed(&self, why: impl Into<String>) {
        self.send(tunnel_up::Body::Failed(why.into())).await;
    }
}

/// Serves one `OpenTunnel`. `shell` is `--terminal`: none for no shells and no commands, empty for the owner's
/// login shell, else that program (tests use one). `holder` is the shell holder's socket.
pub async fn open(
    hub: Arc<HubClient>,
    open: OpenTunnel,
    services: Arc<Services>,
    shell: Option<String>,
    holder: PathBuf,
) {
    let id = open.id;
    let (up, up_rx) = mpsc::channel::<TunnelUp>(64);
    let (tx, down) = mpsc::channel(32);
    let (taken, is_open) = oneshot::channel();
    let _ = up.send(TunnelUp { body: Some(tunnel_up::Body::Id(id.clone())) }).await;
    let call = tokio::spawn({
        let id = id.clone();
        async move {
            let mut from_hub = match hub.tunnel(ReceiverStream::new(up_rx)).await {
                Ok(s) => s,
                Err(e) => return tracing::warn!(%id, error = %e, "the hub did not take a tunnel"),
            };
            let _ = taken.send(());
            let mut tx = Some(tx);
            // Read to its end, though nobody listens any more: the hub closes it.
            while let Ok(Some(m)) = from_hub.message().await {
                if let (Some(to), Some(body)) = (&tx, m.body)
                    && to.send(body).await.is_err()
                {
                    tx = None;
                }
            }
        }
    });
    let tunnel = Tunnel { up: Up(up), down, open: is_open };
    match open.what {
        Some(What::Service(head)) => crate::services::serve(&services, head, tunnel).await,
        None => tunnel.up.failed("this node does not know what it is asked to open: update saarthi-node there").await,
        Some(_) if shell.is_none() => {
            tunnel.up.failed("this node offers no terminal: it runs without --terminal").await;
        }
        Some(What::Terminal(t)) => crate::terminal::serve(&id, t, shell.unwrap_or_default(), holder, tunnel).await,
        Some(What::Exec(e)) => crate::exec::serve(&id, &e.command, tunnel).await,
    }
    let abort = call.abort_handle();
    if tokio::time::timeout(LINGER, call).await.is_err() {
        abort.abort();
    }
}
