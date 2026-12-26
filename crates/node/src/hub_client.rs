//! The hub, for everything the node asks of it beside the link: one connection for all of it, kept and
//! made again after a failure, and the node's token on every call.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::{AccountReply, AccountRequest, Author, SessionTranscriptRequest, TunnelDown, TunnelUp};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::Channel;
use tonic::{Request, Response, Status, Streaming};

use crate::identity::Identity;
use crate::link::HubAddr;

/// How long a session's transcript may take to come from the hub, which waits a minute longer for what
/// the node does with it (`CARRY_TIMEOUT` in its `live.rs`).
const FETCH_WAIT: std::time::Duration = std::time::Duration::from_secs(3 * 60);

pub struct HubClient {
    /// Of this start of the node.
    instance: String,
    /// Why the hub took it last not, when it is there.
    refusal: Mutex<String>,
    /// Where it is and who this node is there; none before the machine has joined one.
    at: RwLock<Option<At>>,
    identity: Option<Source>,
    /// What the hub calls this node; empty until it has said so.
    node: Mutex<String>,
    channel: Kept,
    /// For what comes over the machine's own socket: a client that reads slowly holds up its own connection and not the
    /// requests of the sessions.
    clients: Kept,
}

/// A connection, and by which of the machine's identities it was made.
type Kept = tokio::sync::Mutex<Option<(u64, Channel)>>;

#[derive(Clone)]
struct At {
    addr: HubAddr,
    token: String,
    /// The secret of the client that came with the machine.
    client: Option<String>,
    /// The name that the machine joined by, and whose it is.
    name: Option<String>,
    person: String,
    /// How often this was another.
    turn: u64,
}

/// Where the identity of the machine is read, and how its hub is reached by it.
struct Source {
    file: PathBuf,
    road: Box<dyn Fn(&Identity) -> HubAddr + Send + Sync>,
    /// As it was read last, or why it could not be.
    last: Mutex<Result<Option<Identity>, String>>,
}

/// Whether a credential is an app's, and not a node's.
pub(crate) fn is_an_apps(token: &str) -> bool {
    token.starts_with("sa_")
}

/// An answer as it came, or the hub's or the network's reason for a person.
type Answer<T> = Result<T, String>;

impl HubClient {
    /// The hub's node service at `addr`, `http://host:port`, and this node's token there.
    pub fn new(addr: HubAddr, token: String) -> Arc<Self> {
        Self::called(addr, token, None)
    }

    /// The same for a node of an app's own, which the app's credential links by the `name` that the app gives it (ADR-0110).
    pub(crate) fn called(addr: HubAddr, token: String, name: Option<String>) -> Arc<Self> {
        let at = Some(At { addr, token, client: None, name, person: String::new(), turn: 0 });
        Arc::new(Self {
            instance: uuid::Uuid::new_v4().simple().to_string(),
            refusal: Default::default(),
            at: RwLock::new(at),
            identity: None,
            node: Default::default(),
            channel: Default::default(),
            clients: Default::default(),
        })
    }

    /// The hub that this machine's identity names, once there is one: it is read again by [`Self::look`]. `road` is how the
    /// hub is reached by it.
    pub fn of_the_machine(file: PathBuf, road: impl Fn(&Identity) -> HubAddr + Send + Sync + 'static) -> Arc<Self> {
        let identity = Some(Source { file, road: Box::new(road), last: Mutex::new(Ok(None)) });
        let this = Self {
            instance: uuid::Uuid::new_v4().simple().to_string(),
            refusal: Default::default(),
            at: Default::default(),
            identity,
            node: Default::default(),
            channel: Default::default(),
            clients: Default::default(),
        };
        this.look();
        Arc::new(this)
    }

    /// Reads the machine's identity again; whether it is another now. One that cannot be read changes nothing.
    pub(crate) fn look(&self) -> bool {
        let Some(source) = &self.identity else { return false };
        let read = Identity::node(&source.file).map_err(|e| format!("{e:#}"));
        let mut last = source.last.lock().expect("not poisoned");
        if *last == read {
            return false;
        }
        *last = read.clone();
        match read {
            Err(e) => {
                tracing::error!(error = %e, "who this machine is cannot be read");
                false
            }
            Ok(found) => {
                match &found {
                    Some(own) => tracing::info!(file = %source.file.display(), identity = ?own, "who this machine is"),
                    None => tracing::warn!("this machine has joined no hub: `saarthi join`, with an invite's link"),
                }
                let mut at = self.at.write().expect("not poisoned");
                let turn = at.as_ref().map_or(1, |a| a.turn + 1);
                *at = found.map(|own| At {
                    addr: (source.road)(&own),
                    name: Some(own.name).filter(|n| !n.is_empty()),
                    token: own.node.unwrap_or_default(),
                    client: own.client,
                    person: own.person,
                    turn,
                });
                true
            }
        }
    }

    fn at(&self) -> Answer<At> {
        self.at.read().expect("not poisoned").clone().ok_or_else(|| "this machine has joined no hub".into())
    }

    /// Whether there is a hub to reach.
    pub(crate) fn is_known(&self) -> bool {
        self.at().is_ok()
    }

    /// The name that the machine joined by.
    pub(crate) fn name(&self) -> Option<String> {
        self.at().ok()?.name
    }

    pub(crate) fn instance(&self) -> String {
        self.instance.clone()
    }

    pub(crate) fn refuses(&self, why: &str) {
        *self.refusal.lock().expect("not poisoned") = why.into();
    }

    pub(crate) fn refusal(&self) -> String {
        self.refusal.lock().expect("not poisoned").clone()
    }

    /// The credential, for what else the app does with the hub.
    pub(crate) fn token(&self) -> Answer<String> {
        Ok(self.at()?.token)
    }

    /// Whose machine it is.
    pub(crate) fn person(&self) -> String {
        self.at().map(|at| at.person).unwrap_or_default()
    }

    pub(crate) fn calls_this_node(&self, id: &str) {
        *self.node.lock().expect("not poisoned") = id.into();
    }

    /// This node's id at the hub; its name, before the hub has said that.
    pub(crate) fn node(&self) -> String {
        let id = self.node.lock().expect("not poisoned").clone();
        if id.is_empty() { self.name().unwrap_or_default() } else { id }
    }

    pub(crate) async fn dial(&self) -> anyhow::Result<Channel> {
        self.at().map_err(anyhow::Error::msg)?.addr.dial().await
    }

    /// `message` as a request of this node's.
    pub(crate) fn authed<T>(&self, message: T) -> Answer<Request<T>> {
        let mut request = Request::new(message);
        let at = self.at()?;
        let bearer = format!("Bearer {}", at.token)
            .parse()
            .map_err(|_| "the node token is not valid in a header".to_string())?;
        request.metadata_mut().insert("authorization", bearer);
        if is_an_apps(&at.token) {
            let name = at.name.unwrap_or_default().parse().map_err(|_| "the node's name is not valid in a header")?;
            request.metadata_mut().insert("saarthi-node", name);
        }
        Ok(request)
    }

    pub(crate) async fn client(&self) -> Answer<NodeServiceClient<Channel>> {
        Ok(NodeServiceClient::new(self.connection(&self.channel).await?).max_decoding_message_size(16 << 20))
    }

    async fn connection(&self, kept: &Kept) -> Answer<Channel> {
        let mut kept = kept.lock().await;
        let at = self.at()?;
        if kept.as_ref().is_none_or(|(turn, _)| *turn != at.turn) {
            *kept = Some((at.turn, at.addr.dial().await.map_err(|e| format!("{e:#}"))?));
        }
        Ok(kept.clone().expect("just made").1)
    }

    /// The credential of the machine's own client, which its identity has or not; none before there is an identity.
    pub(crate) fn machines_client(&self) -> Answer<Option<String>> {
        Ok(self.at()?.client)
    }

    pub(crate) async fn for_its_clients(&self) -> Answer<Channel> {
        self.connection(&self.clients).await
    }

    pub(crate) async fn forget_its_clients(&self) {
        *self.clients.lock().await = None;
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
