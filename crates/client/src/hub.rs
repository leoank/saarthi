use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use saarthi_proto::MESSAGE_MOST;
use saarthi_proto::control::v2::{
    Allow, Answers, CountRequest, CountResponse, Deny, Filter, HelloRequest, HelloResponse, ListNodesRequest,
    ListRequest, ListRequestsRequest, ModelsRequest, ModelsResponse, Node, OpenRequest, Picks, REVISION,
    ResolveRequest, Session as Record, accounts_client, admin_client, hub_client, labels_client, nodes_client,
    notifications_client, quotas_client, requests_client, resolve_request, sessions_client, stats_client, watch_client,
};
use tokio::time::{Instant, sleep, timeout};
use tonic::metadata::{Ascii, MetadataValue};
use tonic::service::interceptor::InterceptedService;
use tonic::transport::Channel;
use tonic::{Request, Response, Status};

use crate::{Failure, On, Session, Start, Watch, endpoint, machines_socket, over_socket, watch};

/// The hub answers any call within 20 seconds, but for those that say how long they wait.
pub(crate) const ANSWERS_IN: Duration = Duration::from_secs(25);

/// How long a call that found no hub waits before the next try: at first, and at most.
const FIRST: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_secs(5);

/// The same at most for what is followed, for which there is no hurry.
const FOLLOWED: Duration = Duration::from_secs(15);

/// How often a token's file is looked at while the hub does not know what it holds.
const LOOKS: Duration = Duration::from_secs(5);

/// Who this program is to the hub.
#[derive(Clone)]
pub enum Token {
    Text(String),
    /// In a file, which is read again when the hub does not know what it held. So a token is changed without
    /// starting the program anew.
    File(PathBuf),
    /// None, for a machine's own socket.
    None,
}

impl From<&str> for Token {
    fn from(token: &str) -> Self {
        Self::Text(token.into())
    }
}

impl From<String> for Token {
    fn from(token: String) -> Self {
        Self::Text(token)
    }
}

impl From<PathBuf> for Token {
    fn from(file: PathBuf) -> Self {
        Self::File(file)
    }
}

/// The token as it goes with every call.
struct Known {
    token: Token,
    header: RwLock<Option<MetadataValue<Ascii>>>,
}

impl Known {
    /// Reads the token; whether it is another than before.
    fn read(&self) -> Result<bool, Failure> {
        let unauthenticated = |message: String| Failure::Unauthenticated { message };
        let text = match &self.token {
            Token::None => return Ok(false),
            Token::Text(text) => text.clone(),
            // Without the path: people put the token itself there.
            Token::File(file) => std::fs::read_to_string(file)
                .map_err(|e| unauthenticated(format!("the file with the token cannot be read: {e}")))?,
        };
        let header: MetadataValue<Ascii> = format!("Bearer {}", text.trim())
            .parse()
            .map_err(|_| unauthenticated("the token has characters that no token has".into()))?;
        let mut now = self.header.write().expect("not poisoned");
        let other = now.as_ref() != Some(&header);
        *now = Some(header);
        Ok(other)
    }
}

/// Puts the token on a call.
#[derive(Clone)]
pub struct Named(Arc<Known>);

impl tonic::service::Interceptor for Named {
    fn call(&mut self, mut request: Request<()>) -> Result<Request<()>, Status> {
        if let Some(header) = self.0.header.read().expect("not poisoned").clone() {
            request.metadata_mut().insert("authorization", header);
        }
        Ok(request)
    }
}

/// What the generated clients speak over.
pub type Wire = InterceptedService<Channel, Named>;

/// The generated clients of `saarthi.control.v2`, a service each, with this program's token on every call.
#[derive(Clone)]
pub struct Calls(Wire);

macro_rules! services {
    ($($name:ident: $module:ident::$Client:ident,)*) => {
        impl Calls {
            $(pub fn $name(&self) -> $module::$Client<Wire> {
                $module::$Client::new(self.0.clone()).max_decoding_message_size(MESSAGE_MOST)
            })*
        }
    };
}

services! {
    hub: hub_client::HubClient,
    sessions: sessions_client::SessionsClient,
    requests: requests_client::RequestsClient,
    watch: watch_client::WatchClient,
    nodes: nodes_client::NodesClient,
    accounts: accounts_client::AccountsClient,
    quotas: quotas_client::QuotasClient,
    stats: stats_client::StatsClient,
    labels: labels_client::LabelsClient,
    notifications: notifications_client::NotificationsClient,
    admin: admin_client::AdminClient,
}

/// A connection to the hub as one client. Cloning it shares the connection, which is made again by itself.
#[derive(Clone)]
pub struct Hub {
    wire: Wire,
    known: Arc<Known>,
    patience: Duration,
}

/// Connects to the hub and has it say who this client is. The hub is the one at `$SAARTHI_HUB`, with the token in the file
/// `$SAARTHI_TOKEN_FILE`. Where that is not set it is the hub of this machine's node, through the socket
/// `$SAARTHI_SOCKET` or else the node's own: as the owner of the machine, who does no admin work there, or as the client
/// whose token `$SAARTHI_TOKEN_FILE` has. A token that is given and not good is never made up for by the machine's.
/// In a session that a node runs, that socket is the session's own, and the client is the session.
pub async fn connect() -> Result<Hub, Failure> {
    let var = |name: &str| std::env::var_os(name);
    let invalid = |message: String| Failure::Invalid { message };
    let token = var("SAARTHI_TOKEN_FILE").map(PathBuf::from);
    if let Some(hub) = var("SAARTHI_HUB") {
        let token = token.ok_or_else(|| invalid("set SAARTHI_TOKEN_FILE too, with SAARTHI_HUB".into()))?;
        return connect_to(&hub.to_string_lossy(), token).await;
    }
    let socket = match var("SAARTHI_SOCKET") {
        Some(socket) => PathBuf::from(socket),
        None => machines_socket().ok_or_else(|| {
            invalid(
                "no node of this machine answers: set SAARTHI_HUB and SAARTHI_TOKEN_FILE, or use `connect_to`".into(),
            )
        })?,
    };
    greeted(Hub::over(over_socket(&socket), token.map_or(Token::None, Token::File))).await
}

/// Connects to the hub at `address`, `http://<host>:<port>`, and has it say who this client is.
///
/// ```no_run
/// # async fn of() -> Result<(), saarthi_client::Failure> {
/// let file = std::path::PathBuf::from("/run/secrets/reports-token");
/// let hub = saarthi_client::connect_to("http://hub:7700", file).await?;
/// println!("{}", hub.hello().await?.you.unwrap_or_default().launcher); // client:reports
/// # Ok(())
/// # }
/// ```
pub async fn connect_to(address: &str, token: impl Into<Token>) -> Result<Hub, Failure> {
    greeted(Hub::at(address, token)?).await
}

async fn greeted(hub: Hub) -> Result<Hub, Failure> {
    // Once: whoever connects is told at once that there is no hub.
    let calls = hub.calls()?;
    let said = timeout(ANSWERS_IN, calls.hub().hello(hello())).await.map_err(|_| no_answer())??;
    understood(said.into_inner())?;
    Ok(hub)
}

fn hello() -> HelloRequest {
    HelloRequest { client: format!("saarthi-client {}", env!("CARGO_PKG_VERSION")), revision: REVISION }
}

fn understood(hello: HelloResponse) -> Result<HelloResponse, Failure> {
    if hello.oldest > REVISION {
        let message = format!("the hub ({}) is newer than this program: update the program", hello.version);
        return Err(Failure::Outdated { message });
    }
    Ok(hello)
}

fn no_answer() -> Failure {
    Failure::Unsure { message: "the hub did not answer in time".into(), request_id: None }
}

/// Whether and how a call is made again whose answer did not come.
#[derive(Clone)]
pub(crate) enum Twice {
    /// It changes nothing, or comes to the same twice.
    Freely,
    /// By its id it is done once.
    ById(String),
    /// Only when the first was never sent.
    Never,
}

impl Hub {
    /// The hub at `address`, for a program that runs for long and may begin before the hub does: it is connected to by
    /// the first call. Within a tokio runtime.
    pub fn at(address: &str, token: impl Into<Token>) -> Result<Self, Failure> {
        // Without what was said: people put the token there.
        let bad = |_| Failure::Invalid { message: "a hub's address is http://<host>:<port>".into() };
        Ok(Self::over(endpoint(address).map_err(bad)?.connect_lazy(), token))
    }

    /// The hub over a channel made otherwise, as through a tailnet identity of the program's own;
    /// [`endpoint`](crate::endpoint) gives one that notices a dead link.
    pub fn over(channel: Channel, token: impl Into<Token>) -> Self {
        let known = Arc::new(Known { token: token.into(), header: RwLock::new(None) });
        let wire = InterceptedService::new(channel, Named(known.clone()));
        Self { wire, known, patience: Duration::from_secs(30) }
    }

    /// The same hub, whose calls fail when it has not answered for that long. A call whose machine is still at it, as a
    /// fork of a long conversation, goes on for as long as the hub says so.
    pub fn patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// Makes a call that may be made twice, as one that reads, or sets what is then so, and makes it again when no
    /// answer comes.
    pub async fn ask<R: Clone, T, F>(&self, request: R, call: impl Fn(Calls, R) -> F) -> Result<T, Failure>
    where
        F: Future<Output = Result<Response<T>, Status>>,
    {
        self.call(Twice::Freely, request, call).await
    }

    /// Makes a call that may not be made twice, as one with no `request_id` that does something. It is made again only
    /// when it was never sent, and is [`Failure::Unsure`] when no answer came.
    pub async fn act<R: Clone, T, F>(&self, request: R, call: impl Fn(Calls, R) -> F) -> Result<T, Failure>
    where
        F: Future<Output = Result<Response<T>, Status>>,
    {
        self.call(Twice::Never, request, call).await
    }

    /// The generated clients, to make a call or open a stream without any of the care.
    pub fn calls(&self) -> Result<Calls, Failure> {
        if self.known.header.read().expect("not poisoned").is_none() {
            self.known.read()?;
        }
        Ok(Calls(self.wire.clone()))
    }

    pub(crate) async fn call<R: Clone, T, F>(
        &self,
        twice: Twice,
        request: R,
        call: impl Fn(Calls, R) -> F,
    ) -> Result<T, Failure>
    where
        F: Future<Output = Result<Response<T>, Status>>,
    {
        let mut pause = self.pause();
        let mut sent = None;
        loop {
            let within = pause.left().min(ANSWERS_IN);
            let failure = match timeout(within, call(self.calls()?, request.clone())).await {
                Ok(Ok(answer)) => return Ok(answer.into_inner()),
                Ok(Err(e)) => Failure::from(e),
                Err(_) => no_answer(),
            };
            let failure = match (failure, &twice) {
                (failure @ Failure::Unsure { .. }, Twice::Never) => return Err(failure),
                (failure, Twice::Freely) => failure.of_reading(),
                (Failure::Unsure { message, .. }, Twice::ById(id)) => {
                    sent.insert(Failure::Unsure { message, request_id: Some(id.clone()) }).clone()
                }
                // It was sent, and may have been done, though the hub is not there any more.
                (Failure::Unreached { message }, _) => sent.clone().unwrap_or(Failure::Unreached { message }),
                (failure, _) => failure,
            };
            self.passes(failure, &mut pause).await?;
        }
    }

    pub(crate) fn pause(&self) -> Pause {
        Pause { next: FIRST, longest: LONGEST, until: Some(Instant::now() + self.patience) }
    }

    /// Waits a while before what failed is asked for again, or gives the failure back when that would change nothing,
    /// or the time for it is over.
    pub(crate) async fn passes(&self, failure: Failure, pause: &mut Pause) -> Result<(), Failure> {
        match failure {
            Failure::Unauthenticated { .. } if self.known.read()? => Ok(()),
            Failure::Unreached { .. } | Failure::Unsure { .. } | Failure::Again { .. } => match pause.wait().await {
                true => Ok(()),
                false => Err(failure),
            },
            _ => Err(failure),
        }
    }

    /// Returns when the token's file has another than the one the hub does not know; never for one that is in none.
    pub(crate) async fn renewed(&self) -> bool {
        while let Token::File(_) = self.known.token {
            sleep(LOOKS).await;
            if self.known.read().unwrap_or_default() {
                return true;
            }
        }
        false
    }

    /// Who answers, by its version, and who this client is to it. Fails when one of the two is too old for the other.
    pub async fn hello(&self) -> Result<HelloResponse, Failure> {
        understood(self.ask(hello(), |c, r| async move { c.hub().hello(r).await }).await?)
    }

    /// The machines this client may see, connected or not.
    pub async fn nodes(&self) -> Result<Vec<Node>, Failure> {
        Ok(self.ask(ListNodesRequest {}, |c, r| async move { c.nodes().list(r).await }).await?.nodes)
    }

    /// Starts a session there, when it is awaited.
    pub fn start(&self, on: On) -> Start {
        Start::new(self.clone(), on)
    }

    /// The session of this id, to go on with. [`Session::wait`] is then for the turn after its latest prompt.
    pub fn session(&self, id: impl Into<String>) -> Session {
        Session::new(self.clone(), id.into(), None)
    }

    /// The sessions that `filter` keeps, live and ended, newest first; with a `text`, best first.
    pub async fn sessions(&self, filter: Filter) -> Result<Vec<Record>, Failure> {
        let (mut all, mut page) = (Vec::new(), String::new());
        loop {
            let ask = ListRequest { filter: Some(filter.clone()), page, limit: 200 };
            let got = self.ask(ask, |c, r| async move { c.sessions().list(r).await }).await?;
            all.extend(got.found.into_iter().filter_map(|f| f.session));
            page = got.next;
            if page.is_empty() {
                return Ok(all);
            }
        }
    }

    /// How many sessions `filter` keeps, and how many with another choice in it, by the keys of `labels` too (by none:
    /// `project`). None at a hub before 0.32, which does not count.
    pub async fn count(&self, filter: Filter, labels: &[&str]) -> Result<Option<CountResponse>, Failure> {
        let labels = labels.iter().map(|key| key.to_string()).collect();
        let ask = CountRequest { filter: Some(filter), labels };
        match self.ask(ask, |c, r| async move { c.sessions().count(r).await }).await {
            Ok(counts) => Ok(Some(counts)),
            Err(Failure::Outdated { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The models that there are to pick from: of an account, for a start on a machine, or of a session. A hub before 0.32
    /// knows an account's alone, and is not asked for another, as it would give an account's for it.
    pub async fn models(&self, of: ModelsRequest) -> Result<ModelsResponse, Failure> {
        let accounts = of.node.is_empty() && of.harness.is_empty() && of.session.is_empty();
        if !accounts && self.hello().await?.revision < 4 {
            let unlisted = "the hub is of before 0.32, and cannot say which models there are".into();
            return Ok(ModelsResponse { unlisted, ..Default::default() });
        }
        self.ask(of, |c, r| async move { c.accounts().models(r).await }).await
    }

    /// What waits for a person on the sessions that `filter` keeps: calls held for a decision, and questions.
    pub async fn requests(&self, filter: Filter) -> Result<Vec<OpenRequest>, Failure> {
        let ask = ListRequestsRequest { filter: Some(filter) };
        Ok(self.ask(ask, |c, r| async move { c.requests().list(r).await }).await?.requests)
    }

    /// Lets a held call go on.
    pub async fn allow(&self, request: &str) -> Result<(), Failure> {
        self.decide(request, resolve_request::Decision::Allow(Allow {})).await
    }

    /// Refuses a held call, or a question. The agent reads the message.
    pub async fn deny(&self, request: &str, message: &str) -> Result<(), Failure> {
        self.decide(request, resolve_request::Decision::Deny(Deny { message: message.into() })).await
    }

    /// Answers a question: for the text of each, what was chosen of its options, or words of one's own.
    pub async fn answer<Q: Into<String>, A: Into<String>>(
        &self,
        request: &str,
        answers: impl IntoIterator<Item = (Q, Vec<A>)>,
    ) -> Result<(), Failure> {
        self.decide(request, crate::hub::answers(answers)).await
    }

    pub(crate) async fn decide(&self, request: &str, decision: resolve_request::Decision) -> Result<(), Failure> {
        let how = match &decision {
            resolve_request::Decision::Allow(_) => "allow",
            resolve_request::Decision::Deny(_) => "deny",
            resolve_request::Decision::Answers(_) => "answers",
            resolve_request::Decision::Withdraw(_) => "withdrawn",
        };
        let ask =
            ResolveRequest { which: Some(resolve_request::Which::Request(request.into())), decision: Some(decision) };
        let tries = AtomicU32::new(0);
        let made = self.ask(ask, |c, r| {
            tries.fetch_add(1, Relaxed);
            async move { c.requests().resolve(r).await }
        });
        match made.await {
            // The first try was taken, and its answer was lost.
            Err(Failure::Closed { closed, .. })
                if tries.into_inner() > 1
                    && closed.decision == how
                    && closed.by == self.hello().await?.you.unwrap_or_default().launcher =>
            {
                Ok(())
            }
            made => made.map(|_| ()),
        }
    }

    /// Watches the machines, and the sessions that `filter` keeps with what is open on them, from now on and for as
    /// long as it is held.
    pub fn watch(&self, filter: Filter) -> Watch {
        watch::begin(self.clone(), filter)
    }
}

pub(crate) fn answers<Q: Into<String>, A: Into<String>>(
    all: impl IntoIterator<Item = (Q, Vec<A>)>,
) -> resolve_request::Decision {
    let picks = |(q, values): (Q, Vec<A>)| (q.into(), Picks { values: values.into_iter().map(Into::into).collect() });
    resolve_request::Decision::Answers(Answers { answers: all.into_iter().map(picks).collect() })
}

/// The waiting between two tries, longer each time.
pub(crate) struct Pause {
    next: Duration,
    longest: Duration,
    until: Option<Instant>,
}

impl Pause {
    /// For what goes on as long as somebody holds it.
    pub fn endless() -> Self {
        Self { next: FIRST, longest: FOLLOWED, until: None }
    }

    /// The hub was heard: the next try is a first one.
    pub fn heard(&mut self) {
        self.next = FIRST;
    }

    fn left(&self) -> Duration {
        self.until.map_or(Duration::MAX, |until| until.saturating_duration_since(Instant::now()))
    }

    /// Whether there is to be another try, after the wait for it.
    pub async fn wait(&mut self) -> bool {
        if self.next >= self.left() {
            return false;
        }
        sleep(self.next).await;
        self.next = (self.next * 2).min(self.longest);
        true
    }
}
