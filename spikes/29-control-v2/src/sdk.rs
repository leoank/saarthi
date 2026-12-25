//! `saarthi-client` as section 4 of the plan has it, as far as the example and yajna's driver need: what C3
//! builds in `crates/client`. Each call answers again by itself after an answer that was lost, each stream
//! goes on where it was.

use std::collections::{BTreeMap, HashMap};
use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_stream::stream;
use saarthi_proto::control::v2::{failure::Why, *};
use saarthi_proto::event::v2::{self, Event, Item, fact::Body};
use tokio::sync::watch as signal;
use tokio_stream::Stream;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status, service::interceptor::InterceptedService};

use crate::failure::why;

const PAUSE: Duration = Duration::from_millis(50);
const AT_MOST: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Bearer(Option<MetadataValue<Ascii>>);

impl tonic::service::Interceptor for Bearer {
    fn call(&mut self, mut r: Request<()>) -> Result<Request<()>, Status> {
        self.0.clone().map(|token| r.metadata_mut().insert("authorization", token));
        Ok(r)
    }
}

type Wire = InterceptedService<Channel, Bearer>;

#[derive(Clone)]
pub struct Hub {
    wire: Wire,
}

/// The local socket needs no token; a hub's address does. (`$SAARTHI_SOCKET`, the socket and a file: C3, D3.)
pub async fn connect() -> Result<Hub, Status> {
    connect_to(&std::env::var("SAARTHI_HUB").unwrap_or_default(), None).await
}

pub async fn connect_to(address: &str, token: Option<&str>) -> Result<Hub, Status> {
    let failed = |e: tonic::transport::Error| Status::unavailable(format!("connecting to {address}: {e}"));
    let channel = Endpoint::from_shared(address.to_string()).map_err(failed)?.connect().await.map_err(failed)?;
    let token = token.map(|t| format!("Bearer {}", t.trim()).parse());
    let token = token.transpose().map_err(|_| Status::unauthenticated("the token is not valid in a header"))?;
    Ok(Hub { wire: InterceptedService::new(channel, Bearer(token)) })
}

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Whether the same call may be made again at once.
fn again(s: &Status) -> bool {
    matches!(why(s), Some(Why::Again(_)))
}

impl Hub {
    pub fn sessions(&self) -> sessions_client::SessionsClient<Wire> {
        sessions_client::SessionsClient::new(self.wire.clone())
    }

    pub fn start(&self, on: On) -> Start {
        let On { node, cwd } = on;
        Start { hub: self.clone(), ask: StartRequest { request_id: id(), node, cwd, ..Default::default() } }
    }

    pub fn session(&self, id: &str) -> Session {
        Session { hub: self.clone(), id: id.into(), at: Default::default() }
    }

    pub async fn hello(&self) -> Result<HelloResponse, Status> {
        let ask = HelloRequest { client: "sketch".into(), revision: 1 };
        Ok(hub_client::HubClient::new(self.wire.clone()).hello(ask).await?.into_inner())
    }

    pub async fn nodes(&self) -> Result<Vec<Node>, Status> {
        let mut nodes = nodes_client::NodesClient::new(self.wire.clone());
        Ok(nodes.list(ListNodesRequest {}).await?.into_inner().nodes)
    }

    pub async fn list(&self, filter: Filter) -> Result<Vec<saarthi_proto::control::v2::Session>, Status> {
        let (mut out, mut page) = (Vec::new(), String::new());
        loop {
            let ask = ListRequest { filter: Some(filter.clone()), page, limit: 0 };
            let got = self.sessions().list(ask).await?.into_inner();
            out.extend(got.found.into_iter().filter_map(|f| f.session));
            page = got.next;
            if page.is_empty() {
                return Ok(out);
            }
        }
    }

    pub async fn requests(&self) -> Result<Vec<Asked>, Status> {
        let mut requests = requests_client::RequestsClient::new(self.wire.clone());
        let got = requests.list(ListRequestsRequest::default()).await?.into_inner().requests;
        Ok(got.into_iter().map(|request| Asked { hub: self.clone(), request }).collect())
    }

    async fn resolve(&self, id: &str, decision: resolve_request::Decision) -> Result<(), Status> {
        let ask = ResolveRequest { which: Some(resolve_request::Which::Request(id.into())), decision: Some(decision) };
        requests_client::RequestsClient::new(self.wire.clone()).resolve(ask).await.map(|_| ())
    }

    pub async fn allow(&self, request: &str) -> Result<(), Status> {
        self.resolve(request, resolve_request::Decision::Allow(Allow {})).await
    }

    pub async fn deny(&self, request: &str, message: &str) -> Result<(), Status> {
        self.resolve(request, resolve_request::Decision::Deny(Deny { message: message.into() })).await
    }

    pub fn watch(&self, filter: Filter) -> Watched {
        let hub = self.clone();
        watched(move || std::future::ready(Ok(hub.clone())), filter)
    }
}

/// Where a session starts.
pub struct On {
    node: String,
    cwd: String,
}

impl On {
    pub fn node(node: &str) -> Self {
        Self { node: node.into(), cwd: String::new() }
    }
    pub fn dir(self, cwd: &str) -> Self {
        Self { cwd: cwd.into(), ..self }
    }
}

/// A start, made when it is awaited.
pub struct Start {
    hub: Hub,
    pub ask: StartRequest,
}

impl Start {
    pub fn prompt(mut self, text: &str) -> Self {
        self.ask.prompt = text.into();
        self
    }
    pub fn label(mut self, key: &str, value: &str) -> Self {
        self.ask.labels.insert(key.into(), value.into());
        self
    }
    pub fn model(mut self, model: &str) -> Self {
        self.ask.model = model.into();
        self
    }
    pub fn mode(mut self, mode: &str) -> Self {
        self.ask.mode = mode.into();
        self
    }
    pub fn bounds(mut self, bounds: Bounds) -> Self {
        self.ask.bounds = Some(bounds);
        self
    }
}

impl IntoFuture for Start {
    type Output = Result<Session, Status>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            loop {
                match self.hub.sessions().start(self.ask.clone()).await.map(|r| r.into_inner()) {
                    // The machine is still at it: the same call waits for the rest.
                    Ok(s) if s.starting => {}
                    Ok(s) => return Ok(Session { hub: self.hub, id: s.session, at: Arc::new(Mutex::new(s.cursor)) }),
                    // By its id it is started once, however often it is asked for.
                    Err(e) if matches!(why(&e), Some(Why::Unsure(_) | Why::Again(_))) => {}
                    Err(e) => return Err(e),
                }
                tokio::time::sleep(PAUSE).await;
            }
        })
    }
}

/// A session, and where whoever holds this is in its turns.
#[derive(Clone)]
pub struct Session {
    hub: Hub,
    pub id: String,
    at: Arc<Mutex<Option<Cursor>>>,
}

#[derive(Debug)]
pub struct Turn {
    pub end: v2::Reason,
    pub reply: String,
    pub error: String,
}

impl Session {
    /// The end of the next turn.
    pub async fn wait(&self) -> Result<Turn, Status> {
        loop {
            let after = self.at.lock().unwrap().clone();
            let ask = WaitRequest { session: self.id.clone(), after, ..Default::default() };
            let got = match self.hub.sessions().wait(ask).await {
                Err(e) if again(&e) => continue,
                got => got?.into_inner(),
            };
            *self.at.lock().unwrap() = got.cursor;
            if let Some(wait_response::What::Turn(turn)) = got.what {
                let e = turn.ended.unwrap_or_default();
                return Ok(Turn { end: e.reason(), reply: e.reply, error: e.error });
            }
        }
    }

    pub async fn send(&self, text: &str) -> Result<(), Status> {
        let ask = SendRequest { request_id: id(), session: self.id.clone(), text: text.into(), ..Default::default() };
        *self.at.lock().unwrap() = self.hub.sessions().send(ask).await?.into_inner().cursor;
        Ok(())
    }

    pub async fn resume(&self, prompt: &str, model: &str) -> Result<Session, Status> {
        let (session, prompt, model) = (self.id.clone(), prompt.into(), model.into());
        let ask = ResumeRequest { request_id: id(), session, prompt, model, ..Default::default() };
        let s = self.hub.sessions().resume(ask).await?.into_inner();
        Ok(Session { hub: self.hub.clone(), id: s.session, at: Arc::new(Mutex::new(s.cursor)) })
    }

    pub async fn interrupt(&self) -> Result<(), Status> {
        self.hub.sessions().interrupt(InterruptRequest { session: self.id.clone() }).await.map(|_| ())
    }

    /// What it did and does, whatever happens to the connection. `None` where what came before is to be
    /// dropped, as it says something else now.
    pub fn events(&self) -> impl Stream<Item = Option<Event>> + Send + use<> {
        let (hub, id) = (self.hub.clone(), self.id.clone());
        stream! {
            let mut at: Option<Cursor> = None;
            loop {
                let ask = EventsRequest { session: id.clone(), after: at.clone(), follow: true, ..Default::default() };
                if let Ok(got) = hub.sessions().events(ask).await {
                    let mut got = got.into_inner();
                    let mut first = true;
                    while let Ok(Some(e)) = got.message().await {
                        let at = at.get_or_insert_default();
                        if std::mem::take(&mut first) {
                            let goes_on = e.seq > 0 && e.seq == at.seq || !e.from_record.is_empty() && e.from_record == at.record;
                            if !goes_on && *at != Cursor::default() {
                                yield None;
                            }
                        }
                        if e.seq > 0 {
                            at.seq = e.seq;
                        }
                        if !e.from_record.is_empty() {
                            at.record.clone_from(&e.from_record);
                        }
                        yield Some(e);
                    }
                }
                tokio::time::sleep(PAUSE).await;
            }
        }
    }

    pub fn items(&self) -> Pin<Box<dyn Stream<Item = Item> + Send>> {
        let mut events = Box::pin(self.events());
        Box::pin(stream! {
            while let Some(e) = tokio_stream::StreamExt::next(&mut events).await {
                for f in e.into_iter().flat_map(|e| e.facts) {
                    if let Some(Body::Item(i)) = f.body {
                        yield i;
                    }
                }
            }
        })
    }
}

pub struct Asked {
    hub: Hub,
    pub request: OpenRequest,
}

impl Asked {
    pub async fn allow(&self) -> Result<(), Status> {
        self.hub.allow(&self.request.id).await
    }
}

/// The sessions this client launched.
pub fn mine() -> Filter {
    Filter { launched_by: "me".into(), ..Default::default() }
}

/// What a watch holds: everything there is, kept as it changes.
#[derive(Default, Clone)]
pub struct Seen {
    pub sessions: HashMap<String, saarthi_proto::control::v2::Session>,
    pub requests: BTreeMap<String, OpenRequest>,
    pub nodes: HashMap<String, Node>,
    /// Why nothing is heard now.
    pub away: Option<String>,
}

#[derive(Clone)]
pub struct Watched {
    seen: Arc<Mutex<Seen>>,
    changed: signal::Receiver<u64>,
}

impl Watched {
    pub fn get<T>(&self, f: impl FnOnce(&Seen) -> T) -> T {
        f(&self.seen.lock().unwrap())
    }

    /// Returns at the next change.
    pub async fn next(&mut self) -> bool {
        self.changed.changed().await.is_ok()
    }
}

/// A watch over a connection made by `connect`, and made again whenever it is lost.
pub fn watched<F>(connect: impl Fn() -> F + Send + Sync + 'static, filter: Filter) -> Watched
where
    F: Future<Output = Result<Hub, Status>> + Send + 'static,
{
    let seen = Arc::new(Mutex::new(Seen { away: Some("the hub has not answered yet".into()), ..Default::default() }));
    let (tx, changed) = signal::channel(0);
    let kept = Watched { seen: seen.clone(), changed };
    tokio::spawn(async move {
        let mut pause = PAUSE;
        while !tx.is_closed() {
            let ended = async {
                let mut wire = watch_client::WatchClient::new(connect().await?.wire);
                let mut updates = wire.watch(WatchRequest { filter: Some(filter.clone()) }).await?.into_inner();
                let mut now = Seen::default();
                let mut ready = false;
                while let Some(u) = updates.message().await? {
                    let mut held = seen.lock().unwrap();
                    // Until all is there the last whole view stands.
                    let at = if ready { &mut *held } else { &mut now };
                    match u.body {
                        Some(update::Body::Session(s)) => drop(at.sessions.insert(s.id.clone(), s)),
                        Some(update::Body::Left(id)) => drop(at.sessions.remove(&id)),
                        Some(update::Body::Request(r)) => drop(at.requests.insert(r.id.clone(), r)),
                        Some(update::Body::Closed(c)) => drop(at.requests.remove(&c.id)),
                        Some(update::Body::Node(n)) => drop(at.nodes.insert(n.id.clone(), n)),
                        Some(update::Body::Ready(_)) => (*held, ready) = (std::mem::take(&mut now), true),
                        _ => {}
                    }
                    drop(held);
                    if ready {
                        pause = PAUSE;
                        tx.send_modify(|n| *n += 1);
                    }
                }
                Err::<(), Status>(Status::unavailable("the hub closed the connection"))
            };
            let Err(e) = ended.await else { continue };
            if !again(&e) && seen.lock().unwrap().away.replace(e.message().into()).is_none() {
                tx.send_modify(|n| *n += 1);
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(AT_MOST);
        }
    });
    kept
}
