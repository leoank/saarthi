//! The hub, for everything the node asks of it beside the link: one connection for all of it, kept and
//! made again after a failure, and the node's token on every call.

use std::sync::Arc;

use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::{AccountReply, AccountRequest, Author, SessionTranscriptRequest, TunnelDown, TunnelUp};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::Channel;
use tonic::{Request, Response, Status, Streaming};

use crate::link::HubAddr;

/// How long a session's transcript may take to come from the hub, which waits a minute longer for what
/// the node does with it (`CARRY_TIMEOUT` in its `live.rs`).
const FETCH_WAIT: std::time::Duration = std::time::Duration::from_secs(3 * 60);

pub struct HubClient {
    pub(crate) addr: HubAddr,
    token: String,
    channel: tokio::sync::Mutex<Option<Channel>>,
}

/// An answer as it came, or the hub's or the network's reason for a person.
type Answer<T> = Result<T, String>;

impl HubClient {
    /// The hub's node service at `addr`, `http://host:port`, and this node's token there.
    pub fn new(addr: HubAddr, token: String) -> Arc<Self> {
        Arc::new(Self { addr, token, channel: Default::default() })
    }

    /// `message` as a request of this node's.
    pub(crate) fn authed<T>(&self, message: T) -> Answer<Request<T>> {
        let mut request = Request::new(message);
        let bearer = format!("Bearer {}", self.token)
            .parse()
            .map_err(|_| "the node token is not valid in a header".to_string())?;
        request.metadata_mut().insert("authorization", bearer);
        Ok(request)
    }

    pub(crate) async fn client(&self) -> Answer<NodeServiceClient<Channel>> {
        let mut kept = self.channel.lock().await;
        if kept.is_none() {
            *kept = Some(self.addr.dial().await.map_err(|e| format!("{e:#}"))?);
        }
        let channel = kept.clone().expect("just made");
        Ok(NodeServiceClient::new(channel).max_decoding_message_size(16 << 20))
    }

    /// Drops the connection, so that the next call makes one.
    pub(crate) async fn forget(&self) {
        *self.channel.lock().await = None;
    }

    async fn answer<T>(&self, answer: Result<Response<T>, Status>) -> Answer<T> {
        match answer {
            Ok(r) => Ok(r.into_inner()),
            Err(status) => {
                if status.code() == tonic::Code::Unavailable {
                    self.forget().await;
                }
                Err(crate::link::of_an_old_hub(&status).unwrap_or(status.message()).to_string())
            }
        }
    }

    /// Dials back to the hub for what a client opened (ADR-0052): `up` starts with its id; what the client
    /// sends is returned.
    pub async fn tunnel(&self, up: ReceiverStream<TunnelUp>) -> Answer<Streaming<TunnelDown>> {
        self.answer(self.client().await?.tunnel(self.authed(up)?).await).await
    }

    /// The Claude account a session started at this machine's terminal runs under (ADR-0046): `name`, or
    /// the node's default without one, with the account's default model (ADR-0079). No token is the
    /// node's own login.
    pub async fn account(&self, name: Option<String>) -> Answer<AccountReply> {
        let request = self.authed(AccountRequest { name })?;
        self.answer(self.client().await?.account(request).await).await
    }

    /// Writes the lines the hub has of one of this node's sessions to `out`, in order, and says who wrote
    /// them, with where in it each one's begin.
    pub async fn transcript_of(
        &self,
        session_id: &str,
        out: &mut (impl AsyncWrite + Unpin),
    ) -> Answer<Vec<(u64, Author)>> {
        let fetched = tokio::time::timeout(FETCH_WAIT, self.fetch_transcript(session_id, out)).await;
        fetched.unwrap_or_else(|_| Err(format!("it was not all here after {} s", FETCH_WAIT.as_secs())))
    }

    async fn fetch_transcript(
        &self,
        session_id: &str,
        out: &mut (impl AsyncWrite + Unpin),
    ) -> Answer<Vec<(u64, Author)>> {
        let request = SessionTranscriptRequest { session_id: session_id.into() };
        // A transcript line can be large (a screenshot, a whole file): no part limit here.
        let mut client = self.client().await?.max_decoding_message_size(usize::MAX);
        let mut stream = self.answer(client.session_transcript(self.authed(request)?).await).await?;
        let (mut authors, mut size) = (Vec::new(), 0);
        while let Some(part) = stream.message().await.map_err(|s| s.message().to_string())? {
            authors.extend(part.author.map(|a| (size, a)));
            for line in part.lines {
                size += line.len() as u64 + 1;
                out.write_all((line + "\n").as_bytes()).await.map_err(|e| e.to_string())?;
            }
        }
        out.flush().await.map_err(|e| e.to_string())?;
        Ok(authors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hub that has no such service answers without a word.
    #[tokio::test]
    async fn what_an_older_hub_does_not_know_is_refused_in_words() {
        let app = axum::Router::new().fallback(async || [("content-type", "application/grpc"), ("grpc-status", "12")]);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        let why = HubClient::new(HubAddr::direct(addr), "t".into()).account(None).await.unwrap_err();
        assert!(why.contains("upgrade the hub"), "{why:?}");
    }
}
