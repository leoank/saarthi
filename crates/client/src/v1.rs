//! The client of `saarthi.control.v1`, which `saarthi ctl`, the TUI and the phone's core use until they
//! have moved to what the crate has beside it. Then this file goes.
//!
//! ```no_run
//! use saarthi_client::{Client, control::*};
//!
//! # async fn run() -> Result<(), saarthi_client::Error> {
//! let mut hub = Client::connect("http://hub:7700", "the app's token").await?;
//! let node_id = hub.node_id("ghost001").await?;
//! let spawned = hub
//!     .spawn(SpawnRequest { node_id: node_id.clone(), cwd: "/srv/reports".into(), prompt: "go".into(), ..Default::default() })
//!     .await?
//!     .into_inner();
//! let turn = hub.collect_turn(&node_id, &spawned.session_id, 0).await?;
//! println!("{}: {}", turn.end, turn.reply);
//! # Ok(())
//! # }
//! ```

use std::time::Duration;

use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::{AwaitTurnRequest, AwaitTurnResponse, ListNodesRequest};
use tonic::metadata::{Ascii, MetadataValue};
use tonic::service::interceptor::InterceptedService;
use tonic::transport::{Channel, Endpoint};

use crate::proto;
/// The control service's messages.
pub use saarthi_proto::control::v1 as control;
/// Sessions, events and requests, as the hub reports them.
pub use saarthi_proto::event::v1 as event;

/// The generated client, with the token on every call: every RPC of the control service.
pub type Control = ControlServiceClient<InterceptedService<Channel, Bearer>>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the hub address {address:?}: {source}")]
    Address { address: String, source: tonic::transport::Error },
    #[error("connecting to {address}: {source}")]
    Connect { address: String, source: tonic::transport::Error },
    #[error("the token is not valid in a header")]
    Token,
    #[error("no node named {0:?}")]
    NoNode(String),
    #[error(transparent)]
    Status(#[from] tonic::Status),
}

/// Puts `authorization: Bearer <token>` on every request.
#[derive(Clone)]
pub struct Bearer(Option<MetadataValue<Ascii>>);

impl tonic::service::Interceptor for Bearer {
    fn call(&mut self, mut request: tonic::Request<()>) -> Result<tonic::Request<()>, tonic::Status> {
        if let Some(bearer) = &self.0 {
            request.metadata_mut().insert("authorization", bearer.clone());
        }
        Ok(request)
    }
}

/// A connection to the hub as one client. It derefs to [`Control`], so every RPC is a method
/// (`hub.list_sessions(ListSessionsRequest::default())`); cloning it shares the connection.
#[derive(Clone)]
pub struct Client {
    control: Control,
}

impl std::ops::Deref for Client {
    type Target = Control;
    fn deref(&self) -> &Control {
        &self.control
    }
}

impl std::ops::DerefMut for Client {
    fn deref_mut(&mut self) -> &mut Control {
        &mut self.control
    }
}

/// The endpoint at `address` (`http://host:port`), as the phone uses it: a connect gives up
/// after 6 s, and HTTP/2 pings notice a dead link within half a minute, ending its streams
/// with an error to reconnect on.
pub fn endpoint(address: &str) -> Result<Endpoint, Error> {
    let address = address.trim();
    Ok(Endpoint::from_shared(address.to_string())
        .map_err(|source| Error::Address { address: address.into(), source })?
        .connect_timeout(Duration::from_secs(6))
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .http2_keep_alive_interval(Duration::from_secs(15))
        .keep_alive_timeout(Duration::from_secs(10))
        .keep_alive_while_idle(true))
}

impl Client {
    /// Connects to the hub at `address` (`http://host:port`) with a client token.
    pub async fn connect(address: &str, token: &str) -> Result<Self, Error> {
        let channel = endpoint(address)?
            .connect()
            .await
            .map_err(|source| Error::Connect { address: address.trim().into(), source })?;
        Self::with_channel(channel, token)
    }

    /// A client over a channel made otherwise, such as through a tailnet identity.
    pub fn with_channel(channel: Channel, token: &str) -> Result<Self, Error> {
        let bearer = format!("Bearer {}", token.trim()).parse().map_err(|_| Error::Token)?;
        Ok(Self::with(channel, Some(bearer)))
    }

    /// A client with no token, over a machine's own socket.
    pub fn of_the_machine(channel: Channel) -> Self {
        Self::with(channel, None)
    }

    fn with(channel: Channel, bearer: Option<MetadataValue<Ascii>>) -> Self {
        let control = ControlServiceClient::with_interceptor(channel, Bearer(bearer));
        Self { control: control.max_decoding_message_size(proto::MESSAGE_MOST) }
    }

    /// A node's hub id from its name, or its id.
    pub async fn node_id(&mut self, node: &str) -> Result<String, Error> {
        let nodes = self.list_nodes(ListNodesRequest {}).await?.into_inner().nodes;
        nodes
            .into_iter()
            .find(|n| n.id == node || n.name == node)
            .map(|n| n.id)
            .ok_or_else(|| Error::NoNode(node.into()))
    }

    /// Waits as long as it takes for the first turn end after `after_seq` (0 for the turn after
    /// the session's latest prompt), asking again each time the hub's wait times out. The
    /// answer's `seq` is the `after_seq` for the next turn.
    pub async fn collect_turn(
        &mut self,
        node_id: &str,
        session_id: &str,
        after_seq: u64,
    ) -> Result<AwaitTurnResponse, Error> {
        let mut after_seq = after_seq;
        loop {
            let ask =
                AwaitTurnRequest { node_id: node_id.into(), session_id: session_id.into(), after_seq, timeout_s: 0 };
            let r = self.control.await_turn(ask).await?.into_inner();
            if r.done {
                return Ok(r);
            }
            after_seq = r.seq;
        }
    }
}
