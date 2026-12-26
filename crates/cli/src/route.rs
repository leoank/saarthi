//! How `saarthi`'s commands reach the hub (ADR-0085): by default through the CLI's own
//! identity on the hub's tailnet, held by `saarthi agent`; with `--direct`, over this
//! machine's own network, as before.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use hyper_util::rt::TokioIo;
use saarthi_client::{Client, Token};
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
    /// This machine's node, by its own socket (ADR-0109).
    Socket(PathBuf),
}

impl Route {
    /// The way in a word.
    pub fn way(&self) -> &'static str {
        match self.via {
            Via::Direct => "network",
            Via::Agent(_) => "tailnet",
            Via::Socket(_) => "machine",
        }
    }

    /// A gRPC channel to the hub.
    pub async fn channel(&self) -> Result<Channel> {
        if let Via::Socket(path) = &self.via {
            let mut there = tokio::net::UnixStream::connect(path).await;
            // Under `saarthi run` a program may be up a moment before the node has its session's socket.
            for _ in 0..20 {
                if !matches!(&there, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                there = tokio::net::UnixStream::connect(path).await;
            }
            there.with_context(|| {
                format!(
                    "no node of this machine answers on {}: the session whose socket it is has ended, or the node does not \
                     run. Nothing was done",
                    path.display()
                )
            })?;
            return Ok(saarthi_client::over_socket(path));
        }
        let endpoint = saarthi_client::endpoint(&self.address)?;
        let how = match self.via {
            Via::Socket(_) => unreachable!("above"),
            Via::Direct => "directly",
            Via::Agent(_) => "through the tailnet (--direct for this machine's network)",
        };
        let reaching = || format!("reaching the hub at {} {how}", self.address);
        let channel = match &self.via {
            Via::Socket(_) => unreachable!("above"),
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
    pub async fn client(&self, token: &Token) -> Result<Client> {
        let channel = self.channel().await?;
        Ok(match token {
            Token::None => Client::of_the_machine(channel),
            Token::Text(token) => Client::with_channel(channel, token)?,
            Token::File(file) => Client::with_channel(channel, &read(file)?)?,
        })
    }

    /// The core's hub, as the TUI uses it.
    pub async fn core_hub(&self, token: Token) -> Result<Arc<saarthi_core::Hub>> {
        Ok(saarthi_core::Hub::over(self.channel().await?, token).await?)
    }
}

/// The token that a file has.
fn read(file: &Path) -> Result<String> {
    let token = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    Ok(token.trim().to_string())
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
