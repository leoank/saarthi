//! How `saarthi`'s commands reach the hub (ADR-0085): by default through the CLI's own
//! identity on the hub's tailnet, held by `saarthi agent`; with `--direct`, over this
//! machine's own network, as before.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use hyper_util::rt::TokioIo;
use saarthi_client::Client;
use tonic::transport::{Channel, Uri};

/// The hub's address and the way to it.
#[derive(Clone, Debug)]
pub struct Route {
    pub address: String,
    pub via: Via,
}

#[derive(Clone, Debug)]
pub enum Via {
    /// This machine's own network.
    Direct,
    /// The CLI's tailnet identity, in the agent; the auth key for its first join.
    Agent(Option<PathBuf>),
}

impl Route {
    /// A gRPC channel to the hub.
    pub async fn channel(&self) -> Result<Channel> {
        let endpoint = saarthi_client::endpoint(&self.address)?;
        let how = match self.via {
            Via::Direct => "directly",
            Via::Agent(_) => "through the tailnet (--direct for this machine's network)",
        };
        let reaching = || format!("reaching the hub at {} {how}", self.address);
        let channel = match &self.via {
            Via::Direct => endpoint.connect().await,
            Via::Agent(key) => {
                // The agent's first join takes longer than the endpoint gives a connection.
                crate::agent::up(key.as_deref()).await.with_context(reaching)?;
                let key = key.clone();
                let connector = tower::service_fn(move |uri: Uri| {
                    let key = key.clone();
                    async move {
                        let host =
                            uri.host().ok_or_else(|| std::io::Error::other("no host in the address"))?.to_string();
                        let port = uri.port_u16().unwrap_or(80);
                        crate::agent::dial(&format!("{host}:{port}"), key.as_deref()).await.map(TokioIo::new)
                    }
                });
                endpoint.connect_with_connector(connector).await
            }
        };
        channel.map_err(|e| anyhow::anyhow!("{}", chain(&e))).with_context(reaching)
    }

    /// The hub's control service, as `ctl` calls it.
    pub async fn client(&self, token: &str) -> Result<Client> {
        Ok(Client::with_channel(self.channel().await?, token)?)
    }

    /// The core's client, as the TUI's open sessions use it.
    pub async fn core_hub(&self, token: &str) -> Result<Arc<saarthi_core::Hub>> {
        Ok(saarthi_core::Hub::over(self.channel().await?, token.to_string()).await?)
    }
}

/// An error with its causes, which tonic's transport error keeps underneath.
fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        // A wrapper that only repeats what it wraps, as the agent's error in an io::Error.
        let why = c.to_string();
        if !s.ends_with(&why) {
            s.push_str(": ");
            s.push_str(&why);
        }
        cause = c.source();
    }
    s
}
