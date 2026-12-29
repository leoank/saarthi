//! The daemon-facing `Link` stream: authenticate by token, register, then store what the node
//! sends and ack every event once it is stored. Pending requests and sessions are also
//! published to watching clients; commands from clients go out on the same stream
//! (`Live::command`) and their results come back here.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use saarthi_harness::wire;
use saarthi_proto::control::v1::{PendingClosedOnNode, PendingOnNode, Update, update};
use saarthi_proto::event::v1::{PendingClosed, PendingRequest, Session};
use saarthi_proto::event::v2;
use saarthi_proto::ids::is_id;
use saarthi_proto::node::v2 as node;
use saarthi_proto::node::v2::node_service_server::NodeService;
use saarthi_proto::node::v2::{
    Account, AccountReply, AccountRequest, Ack, ClaudeApiRequest, HubMessage, NodeMessage, Registered, SessionName,
    SessionTranscriptPart, SessionTranscriptRequest, TunnelUp, hub_message, node_message::Body,
};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status, Streaming};

use crate::accounts::Accounts;
use crate::db::{Db, Told};

use crate::live::{Live, Offers, Serving, ToNode};
use crate::notify::Notifier;
use crate::record::{Arrival, Stored, is_its_own_fault};
use crate::tokens::{Holder, Tokens};
use crate::who::Who;

/// The hub's state, shared by the node and the control service.
#[derive(Clone)]
pub struct Hub {
    pub db: Db,
    pub node_tokens: Arc<Tokens>,
    pub client_tokens: Arc<Tokens>,
    /// Of the apps, by their ids; every one was invited.
    pub app_tokens: Arc<Tokens>,
    /// The accounts of the `--accounts` file and the admin page (ADR-0039).
    pub accounts: Arc<Accounts>,
    pub servers: crate::servers::Servers,
    pub asks_servers: reqwest::Client,
    /// Relays nodes' Claude API requests under those tokens (ADR-0051).
    pub claude_api: Arc<crate::claude_api::ClaudeApi>,
    /// What went through the accounts that have a quota, and who has room (ADR-0111).
    pub quotas: Arc<crate::quotas::Quotas>,
    pub live: Arc<Live>,
    /// Push to registered phones and to the ntfy topic, if one is configured.
    pub notifier: Arc<Notifier>,
    /// Who may do what (ADR-0081).
    pub authz: Arc<crate::authz::Authz>,
    /// The admin page's origin (`--admin-origin`), which enrolment links begin with; none
    /// when the hub serves no admin page.
    pub admin_origin: Option<String>,
    /// Who calls the hub, for the admin page (phase PHS-20261126-f3e51h item 19).
    pub activity: Arc<crate::activity::Activity>,
    /// The key accounts added from the admin page are sealed under
    /// (`--secrets-key-file`, ADR-0082); without it the page takes none.
    pub secrets_key: Option<Arc<crate::people::SecretsKey>>,
    /// Held while it is changed who may what, a policy, a person, a token or an account, from what is looked at for it
    /// to what is in force: what the hub holds itself to is not of another change than what its record says.
    pub(crate) changing: Arc<tokio::sync::Mutex<()>>,
    /// What its invites say, and who tries their codes.
    pub(crate) invites: Arc<crate::invites::Invites>,
    /// What clients asked for under ids of their own and is being done.
    pub(crate) once: Arc<crate::control::Once>,
    /// What sessions start now, for how many of theirs live.
    pub(crate) starting: Arc<crate::line::Starting>,
}

#[tonic::async_trait]
impl NodeService for Hub {
    type LinkStream = Pin<Box<dyn Stream<Item = Result<HubMessage, Status>> + Send>>;

    async fn link(&self, request: Request<Streaming<NodeMessage>>) -> Result<Response<Self::LinkStream>, Status> {
        let node = self.its_node(&request)?;
        let (tx, rx) = mpsc::channel(256);
        let hub = self.clone();
        // Set when the link came over one of the hub's tailnets (ADR-0048).
        let remote = request.extensions().get::<saarthi_tailnet::Remote>().cloned();
        let inbound = request.into_inner();
        tokio::spawn(async move {
            if let Err(e) = serve_node(&hub, &node, remote, inbound, &tx).await {
                if let Some(refused) = e.downcast_ref::<Status>().filter(|s| s.code() == tonic::Code::AlreadyExists) {
                    let _ = tx.send(Err(refused.clone())).await;
                    return;
                }
                tracing::warn!(node = %node.name, error = %format!("{e:#}"), "node link ended");
                let _ = tx.send(Err(Status::internal("the hub could not record the stream"))).await;
            }
        });
        Ok(Response::new(Box::pin(ReceiverStream::new(rx))))
    }

    /// For a session started at the node's own terminal (ADR-0046): the token named, or the
    /// node's default without a name; none for its own login. The name only: the node
    /// relays the session's requests through `ClaudeApi` (ADR-0051).
    async fn account(&self, request: Request<AccountRequest>) -> Result<Response<AccountReply>, Status> {
        let node = self.its_node(&request)?.name;
        let name = match request.into_inner().name {
            Some(name) => name,
            None => {
                let internal = |e: anyhow::Error| Status::internal(format!("{e:#}"));
                match self.db.node_id(&node).await.map_err(internal)? {
                    Some(id) => self.db.default_account(&id, crate::db::CLAUDE).await.map_err(internal)?,
                    None => String::new(),
                }
            }
        };
        if name.is_empty() {
            return Ok(Response::new(AccountReply { account: None, model: String::new() }));
        }
        // Which accounts this node may run under (phase item 9). Another is not there for it.
        let node_id = self.registered(&node).await?;
        let none = || Status::not_found(format!("the hub has no account named {name}"));
        self.accounts.has(&name).then_some(()).ok_or_else(none)?;
        let may =
            self.authz.check_node(&node_id, "GetAccount", crate::authz::Res::Account(&name), serde_json::json!({}));
        // To a machine whose person knows of it that is a refusal, which says what to change.
        let person = Who::Person(self.authz.owner_of(&format!("nodeid:{node_id}")));
        may.map_err(|e| if self.views_account(&person, &name) { e } else { none() })?;
        // A terminal's is Claude Code (`saarthi run`).
        if let Some(server) = self.server_of(&name) {
            let why = format!("the account {name} is at {}, which Claude Code does not speak with", server.name);
            return Err(Status::failed_precondition(why));
        }
        let model = self.db.account_model(&name).await.map_err(|e| Status::internal(format!("{e:#}")))?;
        tracing::info!(%node, account = %name, %model, "named an account for a terminal session");
        Ok(Response::new(AccountReply { account: Some(Account { name, ..Default::default() }), model }))
    }

    type ClaudeApiStream = crate::claude_api::ResponseStream;

    async fn claude_api(
        &self,
        request: Request<Streaming<ClaudeApiRequest>>,
    ) -> Result<Response<Self::ClaudeApiStream>, Status> {
        let node = self.its_node(&request)?.name;
        crate::claude_api::relay(self, &node, request.into_inner()).await.map(Response::new)
    }

    type TunnelStream = crate::tunnel::ToNodeStream;

    async fn tunnel(&self, request: Request<Streaming<TunnelUp>>) -> Result<Response<Self::TunnelStream>, Status> {
        let node = self.its_node(&request)?.name;
        let node_id = self.registered(&node).await?;
        crate::tunnel::stream(self, &node_id, request.into_inner()).await.map(Response::new)
    }

    type SessionTranscriptStream = ReceiverStream<Result<SessionTranscriptPart, Status>>;

    async fn session_transcript(
        &self,
        request: Request<SessionTranscriptRequest>,
    ) -> Result<Response<Self::SessionTranscriptStream>, Status> {
        /// Rows read at a time, and roughly the most a part carries; a line longer than
        /// that goes in a part of its own.
        const PAGE: usize = 500;
        const PART_BYTES: usize = 2 << 20;
        let node = self.its_node(&request)?.name;
        let internal = |e: anyhow::Error| Status::internal(format!("{e:#}"));
        let node_id = self
            .db
            .node_id(&node)
            .await
            .map_err(internal)?
            .ok_or_else(|| Status::failed_precondition("the node has not registered"))?;
        let session_id = request.into_inner().session_id;
        // Its own sessions' transcripts (phase item 9). A fork's is one from before its node is asked to
        // start it, and what it inherits is all that a node reads of another's.
        self.know_session(&node_id, &session_id).await?;
        if !self.authz.knows_session(&node_id, &session_id) {
            return Err(Status::not_found("no such session on this node"));
        }
        self.authz.check_node(
            &node_id,
            "GetTranscript",
            crate::authz::Res::Session { node: &node_id, id: &session_id },
            serde_json::json!({}),
        )?;
        let mut authors = self.db.authors(&session_id).await.map_err(internal)?.into_iter();
        let (tx, rx) = mpsc::channel(4);
        let db = self.db.clone();
        tokio::spawn(async move {
            let mut after = 0;
            let mut part = SessionTranscriptPart::default();
            let mut size = 0;
            let mut upto = 0;
            loop {
                let rows = match db.transcript(&session_id, after, PAGE).await {
                    Ok(rows) => rows,
                    Err(e) => {
                        let _ = tx.send(Err(Status::internal(format!("{e:#}")))).await;
                        return;
                    }
                };
                let done = rows.len() < PAGE;
                for (seq, line) in rows {
                    after = seq;
                    let mut author = None;
                    while seq > upto
                        && let Some((last, a)) = authors.next()
                    {
                        (upto, author) = (last, Some(a.place(&node_id)));
                    }
                    if (author.is_some() || size + line.len() > PART_BYTES) && !part.lines.is_empty() {
                        if tx.send(Ok(std::mem::take(&mut part))).await.is_err() {
                            return;
                        }
                        size = 0;
                    }
                    part.author = author.or(part.author);
                    size += line.len();
                    part.lines.push(line);
                }
                if done {
                    break;
                }
            }
            if !part.lines.is_empty() {
                let _ = tx.send(Ok(part)).await;
            }
        });
        Ok(Response::new(ReceiverStream::new(rx)))
    }
}

impl Hub {
    /// The server of somebody's own that an account is at, if it is not Anthropic's.
    pub(crate) fn server_of(&self, account: &str) -> Option<&crate::servers::Server> {
        self.servers.get(&self.accounts.provider(account)?)
    }

    /// The account that a node says a session runs under, unless it is one that the node may not use: by its word alone the
    /// session would be counted, and its windows told, as another person's.
    fn of_its_own(&self, node_id: &str, account: String) -> String {
        let used = crate::authz::Res::Account(&account);
        if !self.accounts.has(&account) || self.authz.node_may(node_id, "UseAccount", used) {
            return account;
        }
        tracing::warn!(%node_id, %account, "a node says that a session runs under an account that it may not use");
        String::new()
    }

    /// The node that calls, as the layer before every call found it.
    fn its_node<T>(&self, request: &Request<T>) -> Result<Holder, Status> {
        let its = request.extensions().get::<crate::activity::ItsNode>().cloned();
        if let Some(its) = its {
            return Ok(its.0);
        }
        let auth = request.metadata().get("authorization").and_then(|a| a.to_str().ok()).unwrap_or_default();
        Err(match self.app_tokens.holder(auth) {
            Some(_) => {
                Status::unauthenticated("this app may run no node of its own: its grant has to say so (`own_node`)")
            }
            None => self.let_out(auth).unwrap_or_else(|| Status::unauthenticated("unknown node token")),
        })
    }

    fn tokens_name(&self, auth: &str) -> Option<String> {
        self.node_tokens.name_for(auth)
    }

    /// The hub's id for the node its token names, once it has registered.
    pub(crate) async fn registered(&self, node: &str) -> Result<String, Status> {
        self.db
            .node_id(node)
            .await
            .map_err(|e| Status::internal(format!("{e:#}")))?
            .ok_or_else(|| Status::failed_precondition("the node has not registered"))
    }
}

/// Answers a node of 0.29 or before, which speaks to a service this hub does not have: such a node logs what
/// it is told, tries again, and keeps what it has to say.
#[derive(Clone)]
pub(crate) struct Before030(pub(crate) Hub);

impl tonic::server::NamedService for Before030 {
    const NAME: &'static str = "saarthi.node.v1.NodeService";
}

impl tower_service::Service<http::Request<tonic::body::Body>> for Before030 {
    type Response = http::Response<tonic::body::Body>;
    type Error = std::convert::Infallible;
    type Future = std::future::Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: http::Request<tonic::body::Body>) -> Self::Future {
        let auth = request.headers().get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default();
        if let Some(node) = self.0.tokens_name(auth) {
            tracing::warn!(%node, "refused a node of 0.29 or before: it links once it is upgraded");
        }
        let why = "this hub is of 0.30 or later and takes no node of 0.29 or before: upgrade saarthi-node here";
        std::future::ready(Ok(Status::unimplemented(why).into_http()))
    }
}

async fn serve_node(
    hub: &Hub,
    of: &Holder,
    remote: Option<saarthi_tailnet::Remote>,
    mut inbound: Streaming<NodeMessage>,
    tx: &ToNode,
) -> Result<()> {
    let (db, name) = (&hub.db, of.name.as_str());
    let Some(Body::Register(mut register)) = inbound.message().await?.and_then(|m| m.body) else {
        bail!("the first message was not a registration");
    };
    if register.name != name {
        tracing::info!(node = %name, claimed = %register.name, "node registered under another name than its token's");
    }
    // A machine that links again takes the place of its older link. An app's is another program, which has to hear of it.
    let an_apps = of.app.starts_with("app:");
    if an_apps && hub.live.is_served_to_another(name, &register.instance).await {
        let why =
            "another node of this app is linked under this name: is it running twice? Give each a name of its own";
        return Err(Status::already_exists(why).into());
    }
    let ((stop, stopped), (going, over)) = (oneshot::channel(), oneshot::channel());
    let going = Arc::new(going);
    hub.live.serve(name, Serving { stop, over, instance: std::mem::take(&mut register.instance) }).await;
    let (node_id, last_seq) = db.register_node(name, &register.version, now_ms()).await?;
    // Whose it is comes from the hub's token file, never from the node (phase item 16).
    let app = match an_apps {
        true => of.app.clone(),
        false => hub.node_tokens.app_of(name).map(|a| format!("client:{a}")).unwrap_or_default(),
    };
    if an_apps {
        hub.authz.own_node(name, &of.person);
        hub.authz.embed_node(&node_id, &of.app);
    }
    db.set_node_app(&node_id, &app).await?;
    let profiles: Vec<(String, bool)> = register.profiles.iter().map(|p| (p.name.clone(), p.sandboxed)).collect();
    hub.authz.name_node(&node_id, name);
    hub.authz.set_node(&node_id, &profiles)?;
    let (tailnet, peer) = match &remote {
        Some(r) => {
            let peer = r.peer().await.map(|p| p.to_string()).unwrap_or_default();
            tracing::info!(node = %name, tailnet = %r.tailnet_name(), %peer, "node linked over a tailnet");
            (r.tailnet_name().to_string(), peer)
        }
        None => (String::new(), String::new()),
    };
    db.set_node_tailnet(&node_id, &tailnet, &peer).await?;
    if saarthi_proto::repository::is_dir(&register.home) {
        db.set_home(&node_id, register.home.trim_end_matches('/')).await?;
    }
    let mut names = Vec::new();
    for s in &mut register.sessions {
        s.account = hub.of_its_own(&node_id, std::mem::take(&mut s.account));
        let taken = async {
            let name = rename(db, &node_id, s).await?;
            db.store_session(&node_id, s).await?;
            anyhow::Ok(name)
        };
        names.extend(passed_over(taken.await, "a session's state", &s.id)?.flatten());
    }
    let mut renamed: Renamed = names.iter().map(|(old, name)| (old.clone(), name.id.clone())).collect();
    register.pending.iter_mut().for_each(|p| renamed.apply(&mut p.session_id));
    // A session the hub has as live that the node no longer has ended while it was away (a
    // reboot, a wiped disk, a crash): it ends now, quietly, so it can be resumed. The node
    // reads its session registry before it registers, so a running session is reported.
    let reported: std::collections::HashSet<&str> = register.sessions.iter().map(|s| s.id.as_str()).collect();
    let mut gone_sessions = Vec::new();
    for mut session in
        db.sessions(&crate::db::Filter { node: node_id.clone(), ended: Some(false), ..Default::default() }).await?
    {
        if !reported.contains(session.id.as_str()) {
            session.ended_ms = Some(now_ms());
            db.store_session(&node_id, &session).await?;
            for s in db.end_turns(&node_id, &session.id, now_ms()).await? {
                tell(hub, s).await?;
            }
            gone_sessions.push(session);
        }
    }
    if !gone_sessions.is_empty() {
        tracing::info!(node = %name, ended = gone_sessions.len(), "ended sessions the node no longer has");
    }
    // The node's list of held requests is the truth: those it no longer holds are over.
    let gone = db.requests_gone(&node_id, &register.pending).await?;
    send(
        tx,
        hub_message::Body::Registered(Registered {
            node_id: node_id.clone(),
            last_seq,
            names: names.into_iter().map(|(_, name)| name).collect(),
            version: env!("CARGO_PKG_VERSION").into(),
        }),
    )
    .await?;
    db.hears(&node_id, Some(now_ms()));
    let offers = Offers {
        spawn_roots: register.spawn_roots,
        profiles: register.profiles,
        harnesses: register.harnesses,
        services: register.services,
        terminal: register.terminal,
    };
    let link = hub.live.link(&node_id, tx.clone(), offers).await;
    tracing::info!(node = %name, %node_id, last_seq, sessions = register.sessions.len(),
        pending = register.pending.len(), "node registered");
    if let Some(who) = saarthi_proto::release::behind(env!("CARGO_PKG_VERSION"), &register.version) {
        tracing::warn!(node = %name, version = %register.version, "a node of another release, whose news does not work until {who} is upgraded");
    }
    hub.show_node(&node_id).await?;
    for s in register.sessions.into_iter().chain(gone_sessions) {
        publish_session(hub, &node_id, &s.id).await?;
    }
    for request in register.pending {
        asked(hub, &node_id, name, request).await?;
    }
    for (pending_id, session) in gone {
        let how = register.closed.iter().find(|c| c.pending_id == pending_id).cloned();
        let gone = how.unwrap_or(PendingClosed { pending_id, ..Default::default() });
        closed(hub, &node_id, &session, &gone).await?;
        publish(hub, update::Body::PendingClosed(PendingClosedOnNode { node_id: node_id.clone(), closed: Some(gone) }));
    }

    let outcome = tokio::select! {
        outcome = serve_link(hub, &node_id, name, &going, &mut inbound, tx, &mut renamed) => outcome,
        newer = stopped => match newer {
            // The node is back on another stream.
            Ok(()) => return Ok(()),
            Err(_) => Ok(()),
        },
    };
    db.touch_node(&node_id, now_ms()).await?;
    if hub.live.unlink(&node_id, link).await {
        db.hears(&node_id, None);
        hub.show_node(&node_id).await?;
    }
    tracing::info!(node = %name, "node disconnected");
    outcome
}

async fn serve_link(
    hub: &Hub,
    node_id: &str,
    name: &str,
    going: &Arc<oneshot::Sender<()>>,
    inbound: &mut Streaming<NodeMessage>,
    tx: &ToNode,
    renamed: &mut Renamed,
) -> Result<()> {
    let mut next = None;
    loop {
        let msg = match next.take() {
            Some(msg) => msg,
            None => inbound.next().await,
        };
        let Some(msg) = msg else { return Ok(()) };
        match msg?.body {
            Some(Body::Event(e)) => {
                let mut events = vec![e];
                next = more_events(inbound, &mut events);
                store(hub, node_id, going, events, renamed, tx).await?;
            }
            Some(Body::CommandResult(r)) => hub.live.finish(node_id, r).await,
            Some(Body::Register(_)) => bail!("registered twice on one stream"),
            Some(other) => {
                passed_over(report(hub, node_id, name, other, renamed, tx).await, "what a node reported", name)?;
            }
            None => tracing::debug!(node = %name, "empty message"),
        }
    }
}

/// Takes what a node reports beside its events: a session's state, its health, a request.
async fn report(hub: &Hub, node_id: &str, name: &str, what: Body, renamed: &mut Renamed, tx: &ToNode) -> Result<()> {
    let db = &hub.db;
    match what {
        Body::Session(mut s) => {
            s.account = hub.of_its_own(node_id, s.account);
            if let Some((old, name)) = rename(db, node_id, &mut s).await? {
                renamed.0.insert(old, name.id.clone());
                send(tx, hub_message::Body::SessionName(name)).await?;
            }
            // A session deleted from a client stays deleted (ADR-0065).
            if db.is_deleted(node_id, &s.id) {
                return Ok(());
            }
            if db.store_session(node_id, &s).await? {
                hub.notifier.ended(name, node_id, &s);
            }
            publish_session(hub, node_id, &s.id).await?;
        }
        Body::Health(h) => {
            db.store_health(node_id, &h).await?;
            hub.notifier.health(name, node_id, &h).await;
        }
        Body::Harnesses(h) => {
            hub.live.offers_now(node_id, tx, h.names).await;
            hub.show_node(node_id).await?;
        }
        Body::Pending(mut p) => {
            renamed.apply(&mut p.session_id);
            if db.is_deleted(node_id, &p.session_id) {
                return Ok(());
            }
            asked(hub, node_id, name, p).await?;
        }
        Body::PendingClosed(c) => {
            if let Some(p) = db.open_pending(node_id, &c.pending_id).await? {
                closed(hub, node_id, &p.session_id, &c).await?;
            }
            if db.request(&c.pending_id).await?.is_some_and(|r| r.node == node_id) {
                publish(
                    hub,
                    update::Body::PendingClosed(PendingClosedOnNode { node_id: node_id.to_string(), closed: Some(c) }),
                );
            }
        }
        // Taken where they come.
        Body::Event(_) | Body::Register(_) | Body::CommandResult(_) => {}
    }
    Ok(())
}

/// The most events and bytes one transaction takes.
const BATCH: usize = 500;
const BATCH_BYTES: usize = 8 << 20;

/// What a stream gives next.
type Next = Option<Result<NodeMessage, Status>>;

/// Adds the events that have already come after the first, so that a backlog is stored a few hundred to a
/// commit; gives back the message after them, if there is one already.
fn more_events(inbound: &mut Streaming<NodeMessage>, events: &mut Vec<node::Arrival>) -> Option<Next> {
    let mut nobody = std::task::Context::from_waker(std::task::Waker::noop());
    let mut bytes = 0;
    while events.len() < BATCH && bytes < BATCH_BYTES {
        match Pin::new(&mut *inbound).poll_next(&mut nobody) {
            Poll::Ready(Some(Ok(NodeMessage { body: Some(Body::Event(e)) }))) => {
                bytes += e.record.as_ref().map_or(0, |r| r.body.len());
                events.push(e);
            }
            Poll::Ready(other) => return Some(other),
            Poll::Pending => break,
        }
    }
    None
}

/// Stores events, tells whoever listens and says so to the node, in that order: what is stored is told of
/// though the link goes meanwhile, as the node that sends it again is told that the hub has it. `over`
/// keeps the node's next link waiting until then.
async fn store(
    hub: &Hub,
    node_id: &str,
    over: &Arc<oneshot::Sender<()>>,
    events: Vec<node::Arrival>,
    renamed: &Renamed,
    tx: &ToNode,
) -> Result<()> {
    let last = events.last().map_or(0, |e| e.seq);
    for a in &events {
        if let (Some(begun), Some(event)) = (&a.begun, &a.event) {
            let mut id = event.session.clone();
            renamed.apply(&mut id);
            passed_over(begun_there(hub, node_id, &id, begun).await, "how a session was begun", &id)?;
        }
    }
    let arrival = |a: node::Arrival| {
        let mut event = a.event.unwrap_or_default();
        renamed.apply(&mut event.session);
        Arrival { link_seq: a.seq, event, record: a.record }
    };
    let events = events.into_iter().map(arrival).collect();
    let (of, node_id, over) = (hub.clone(), node_id.to_string(), over.clone());
    let seq = tokio::spawn(async move {
        let _over = over;
        let (stored, seq) = of.db.take_in(&node_id, events).await?;
        for s in stored {
            let over: Vec<PendingClosed> = s.closed().map(wire::pending_closed).collect();
            if let Err(e) = tell(&of, s).await {
                tracing::warn!(error = %format!("{e:#}"), "an event is stored, and not everybody was told of it");
            }
            // Of one that ended while the hub was away.
            for closed in over {
                let closed = PendingClosedOnNode { node_id: node_id.clone(), closed: Some(closed) };
                publish(&of, update::Body::PendingClosed(closed));
            }
        }
        anyhow::Ok(seq)
    })
    .await??;
    send(tx, hub_message::Body::Ack(Ack { seq })).await?;
    if seq < last {
        bail!("the hub could not store all of it");
    }
    Ok(())
}

/// Takes in how a session was begun that somebody at the machine started while the hub was away. By whom is the hub's word:
/// it was asked for over the machine's own socket, so by the client that came with the machine, as it is when the hub is
/// there. What was known of it by then, or said of it since, is left as it is.
async fn begun_there(hub: &Hub, node_id: &str, id: &str, begun: &node::Begun) -> Result<()> {
    let node::Begun { mut labels, bounds, lent, profile, permission_mode } = begun.clone();
    if let Err(e) = crate::control::check_labels(&labels) {
        tracing::warn!(session = %id, error = %e.message(), "labels that a node gave a session are left out");
        labels.clear();
    }
    let node = hub.db.node(node_id).await?.map(|n| n.name).unwrap_or_default();
    let holders = hub.node_tokens.holders();
    let person = holders.iter().find(|(_, h)| h.name == node).map(|(_, h)| h.person.clone());
    let own = |h: &crate::tokens::Holder| h.machine && h.name == node && Some(&h.person) == person.as_ref();
    let by = match hub.client_tokens.holders().iter().any(|(_, h)| own(h)) {
        true => format!("client:{node}"),
        false => format!("node:{node}"),
    };
    let held = crate::db::Held { bounds: bounds.unwrap_or_default(), lent };
    let how = Session { profile, permission_mode, ..Default::default() };
    let decides = hub.db.decides(&person.unwrap_or_else(|| hub.authz.owner().into()));
    if hub.db.begun_there(node_id, id, (&by, decides), &labels, &held, &how).await? == Told::After {
        publish_session(hub, node_id, id).await?;
    }
    Ok(())
}

/// What could not be done with one message of a node's, by its own fault: said, and passed over, as the node would send
/// the same again.
fn passed_over<T>(done: Result<T>, what: &str, of: &str) -> Result<Option<T>> {
    match done {
        Err(e) if is_its_own_fault(&e) => {
            tracing::error!(%of, error = %format!("{e:#}"), "{what} could not be taken and is passed over");
            Ok(None)
        }
        done => done.map(Some),
    }
}

/// Tells of an event just stored: a turn's end to the phone, what a list shows to the watchers, an
/// account's windows to its record, and the event to the session's streams.
pub(crate) async fn tell(hub: &Hub, s: Stored) -> Result<()> {
    // The streams first: nothing here is to keep an event from them.
    let s = Arc::new(s);
    hub.live.publish_event(s.clone());
    let (node_id, id) = (s.node_id.as_str(), s.event.session.as_str());
    if s.turn_began_ms.is_some() {
        hub.notifier.finished(id, now_ms()).await?;
    }
    if let Some(windows) = s.windows() {
        token_usage(hub, node_id, id, windows, s.event.time_ms).await?;
    }
    let its = s.facts().any(|b| matches!(b, v2::fact::Body::State(s) if s.checkout.is_some()));
    if its {
        hub.db.label_by_rules(id).await?;
    }
    if s.shown {
        publish_session(hub, node_id, id).await?;
    }
    Ok(())
}

/// How often what only time changes is looked at.
pub const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// Says what comes of agents and of finished turns as time passes and nothing else happens, until the hub stops.
/// What goes wrong in one look is said, and is looked at again in the next.
pub async fn look_after_agents(hub: Hub, every: std::time::Duration) {
    let (said, mut every) = (Arc::new(tokio::sync::Mutex::new(HashMap::new())), tokio::time::interval(every));
    loop {
        every.tick().await;
        let (hub, said) = (hub.clone(), said.clone());
        // In a task of its own, so that a fault of the hub's own code ends this look and not the looking.
        let look = tokio::spawn(async move {
            let now = now_ms();
            if let Err(e) = hub.close_overdue(now).await {
                tracing::error!(error = %e.message(), "questions of apps' could not be looked at");
            }
            let silent = tell_of_silence(&hub, &mut *said.lock().await, now).await;
            hub.notifier.look(now).await.and(silent)
        });
        match look.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!(error = %format!("{e:#}"), "what became of agents could not be looked at"),
            Err(e) => tracing::error!(error = %e, "looking at what became of agents broke off"),
        }
    }
}

/// Tells of each agent at work that has not been heard of for long, once it comes to that; `said` has what was
/// said of each session's. That it is heard of again comes with what it says.
pub async fn tell_of_silence(hub: &Hub, said: &mut HashMap<String, Vec<String>>, now_ms: i64) -> Result<()> {
    let (mut were, mut are) = (said.clone(), HashMap::new());
    for (node_id, id, busy) in hub.db.fall_silent(now_ms).await? {
        let silent: Vec<String> = busy.into_iter().filter(|(_, (_, silent))| *silent).map(|(id, _)| id).collect();
        let was = were.remove(&id);
        if was.as_ref().is_some_and(|w| silent.iter().any(|a| !w.contains(a))) {
            let mut agents = hub.db.agents(&id).await?;
            agents.retain(|a| silent.contains(&a.id));
            if hub.db.session(&node_id, &id).await?.is_some() {
                let event = v2::Event { session: id.clone(), ..Default::default() };
                hub.live.publish_event(Arc::new(Stored {
                    node_id: node_id.clone(),
                    event,
                    agents,
                    ..Default::default()
                }));
                publish_session(hub, &node_id, &id).await?;
            }
        }
        are.insert(id, silent);
    }
    *said = are;
    Ok(())
}

/// What a node called its sessions before it was told otherwise: messages under those names may
/// still be on their way.
#[derive(Default)]
struct Renamed(HashMap<String, String>);

impl Renamed {
    fn apply(&self, id: &mut String) {
        if let Some(known) = self.0.get(id) {
            id.clone_from(known);
        }
    }
}

impl FromIterator<(String, String)> for Renamed {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(names: T) -> Self {
        Self(names.into_iter().collect())
    }
}

/// Gives a session the id the hub has for it; when that is not what its node calls it, what that was
/// and what to tell the node.
async fn rename(db: &Db, node_id: &str, s: &mut Session) -> Result<Option<(String, SessionName)>> {
    if !s.harness_session.is_empty() && !is_id(&s.harness_session) {
        tracing::warn!(session = ?s.id, "what its harness calls a session is no id, and is left out");
        s.harness_session.clear();
    }
    let id = db.session_id(node_id, s).await?;
    if id == s.id {
        return Ok(None);
    }
    let name = SessionName { harness_session: s.harness_session.clone(), id: id.clone() };
    Ok(Some((std::mem::replace(&mut s.id, id), name)))
}

/// Keeps a request a node holds, as a fact of its session, and tells of it once: one made while the node
/// links comes with its registration and again by itself.
async fn asked(hub: &Hub, node_id: &str, name: &str, p: PendingRequest) -> Result<()> {
    if said(hub, node_id, &p.session_id, p.created_ms, v2::fact::Body::Request(wire::request(&p))).await? {
        let of = hub.db.sessions_of(std::slice::from_ref(&p.session_id)).await?;
        let harness = of.first().map(|k| k.session.harness.as_str()).unwrap_or_default();
        let by = match harness {
            "" | "claude-code" => "Claude",
            "pi" => "Pi",
            "codex" => "Codex",
            other => other,
        };
        hub.notifier.pending(name, node_id, harness, &p, by);
        publish(hub, update::Body::Pending(PendingOnNode { node_id: node_id.to_string(), request: Some(p) }));
    }
    Ok(())
}

async fn closed(hub: &Hub, node_id: &str, session: &str, closed: &PendingClosed) -> Result<bool> {
    said(hub, node_id, session, now_ms(), v2::fact::Body::Closed(wire::request_closed(closed))).await
}

/// Whether it was news.
async fn said(hub: &Hub, node_id: &str, id: &str, time_ms: i64, body: v2::fact::Body) -> Result<bool> {
    let stored = hub.db.said(node_id, id, time_ms, vec![v2::Fact { body: Some(body) }]).await?;
    let news = !stored.is_empty();
    for s in stored {
        tell(hub, s).await?;
    }
    Ok(news)
}

fn publish(hub: &Hub, body: update::Body) {
    hub.live.publish(Update { body: Some(body) });
}

/// A session to the clients watching, with its reply preview: as the record has it, and never as its node says it, as the
/// policies go by this. One that is not that node's there is none.
pub(crate) async fn publish_session(hub: &Hub, node_id: &str, id: &str) -> Result<()> {
    let Some(session) = hub.db.session(node_id, id).await? else { return Ok(()) };
    // Into the entity set before any watcher is asked whether it may see it.
    hub.authz.set_session(node_id, &session)?;
    publish(hub, update::Body::Session(session));
    Ok(())
}

/// A session's account windows (ADR-0042): recorded for the account the session runs
/// under, and alerted on as that account's, once whichever node reports them.
async fn token_usage(hub: &Hub, node_id: &str, id: &str, windows: &v2::Windows, time_ms: i64) -> Result<()> {
    let Some(session) = hub.db.session(node_id, id).await? else {
        return Ok(());
    };
    // Of an account that is shared with a machine's person the hub has them by what it relays ([`crate::claude_api`]), and
    // needs no word of that machine's.
    let whose = |key: &str| hub.authz.owner_of(key);
    if session.account.is_empty()
        || whose(&format!("account:{}", session.account)) != whose(&format!("nodeid:{node_id}"))
    {
        return Ok(());
    }
    let Some(w) = crate::accounts::windows(windows, time_ms) else {
        return Ok(());
    };
    hub.db.record_account_windows(&session.account, id, &w).await?;
    hub.notifier.token_usage(&session.account, node_id, &w).await;
    Ok(())
}

async fn send(tx: &mpsc::Sender<Result<HubMessage, Status>>, body: hub_message::Body) -> Result<()> {
    if tx.send(Ok(HubMessage { body: Some(body) })).await.is_err() {
        bail!("the node went away");
    }
    Ok(())
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::Accounts;
    use crate::config::Config;

    /// The hub reads an account's windows off each answer that it relays. A machine of somebody's with whom the account is
    /// shared would else tell its owner that it is used up.
    #[tokio::test]
    async fn how_much_of_an_account_is_used_only_its_owners_machines_say() {
        let dir = tempfile::tempdir().unwrap();
        let none = || Tokens::parse("").unwrap();
        let accounts = Accounts::parse("work t-work\n").unwrap();
        let cfg = Config { accounts, ..Config::new(dir.path().join("hub.db"), none(), none()) };
        let hub = Hub::build(cfg).await.unwrap();
        crate::people::onboard(&hub, "ana", "member", "x").await.unwrap();
        let said = async |node: &str, person: &str, used: f64| {
            let (id, _) = hub.db.register_node(node, "0", 1).await.unwrap();
            hub.authz.own_node(node, person);
            hub.authz.name_node(&id, node);
            let session = format!("s_{node}");
            let s = Session { id: session.clone(), harness: "h".into(), account: "work".into(), ..Default::default() };
            hub.db.store_session(&id, &s).await.unwrap();
            let window = v2::Window { name: "five_hour".into(), used_pct: Some(used), ..Default::default() };
            let windows = v2::Windows { windows: vec![window] };
            token_usage(&hub, &id, &session, &windows, now_ms()).await.unwrap();
            let all = hub.db.accounts(&["work".into()]).await.unwrap();
            all[0].windows.as_ref().and_then(|w| w.five_hour_pct)
        };
        assert_eq!(said("anabox", "ana", 100.0).await, None);
        assert_eq!(said("mac", crate::authz::OWNER, 40.0).await, Some(40.0));
    }
}
