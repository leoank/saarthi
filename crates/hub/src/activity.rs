//! Who calls the hub (phase PHS-20261126-f3e51h item 19): a layer on both gRPC services
//! finds it from the credential, for whatever is done for them after it, and notes each
//! call a known token makes, by its client or node, with the method, where it
//! came from and whether its answer is still open (a stream). It keeps that in memory and
//! writes it, with the calls per hour, to the database every minute; the admin page reads it.
//! It also ends what a token has open when the token is revoked (ADR-0082): a watch, a
//! node's link; and goes on with what a client asked for when that hangs up.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use anyhow::Result;
use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};

use saarthi_proto::control::v1::update;
use tokio::sync::broadcast::error::RecvError;

use crate::db::Db;
use crate::live::News;
use crate::node_service::Hub;
use crate::people::Kind;
use crate::tokens::Holder;
use crate::who::Who;

const HOUR_MS: i64 = 3_600_000;
/// How long the calls per hour are kept.
pub const KEPT_MS: i64 = 30 * 24 * HOUR_MS;

/// Where a call came from: a tailnet peer, or an address on the host's network.
#[derive(Clone)]
pub(crate) enum From {
    Unknown,
    Tcp(std::net::IpAddr),
    Tailnet(saarthi_tailnet::Remote),
}

struct Seen {
    last_ms: i64,
    call: String,
    from: From,
    open: u32,
    /// Changed since it was last written.
    dirty: bool,
}

#[derive(Default)]
struct State {
    seen: HashMap<String, Seen>,
    /// Calls not yet written, by principal and hour.
    hours: HashMap<(String, i64), i64>,
}

pub struct Activity {
    db: Db,
    state: Mutex<State>,
    /// Who the tailnet says holds an address, asked once per address.
    peers: tokio::sync::Mutex<HashMap<String, String>>,
    /// The ids of the tokens revoked while the hub runs, which open calls watch for theirs.
    revoked: tokio::sync::watch::Sender<HashSet<String>>,
}

impl From {
    fn of<B>(request: &http::Request<B>) -> Self {
        if let Some(remote) = request.extensions().get::<saarthi_tailnet::Remote>() {
            return Self::Tailnet(remote.clone());
        }
        let tcp = request.extensions().get::<tonic::transport::server::TcpConnectInfo>();
        tcp.and_then(|c| c.remote_addr()).map_or(Self::Unknown, |a| Self::Tcp(a.ip()))
    }
}

impl Activity {
    pub fn new(db: Db) -> Arc<Self> {
        Arc::new(Self {
            db,
            state: Mutex::default(),
            peers: Default::default(),
            revoked: tokio::sync::watch::Sender::new(HashSet::new()),
        })
    }

    /// Ends every call open under the token with this id.
    pub fn revoke(&self, id: &str) {
        self.revoked.send_modify(|ids| {
            ids.insert(id.to_string());
        });
    }

    /// Ready once the token with this id is revoked.
    fn revoked(&self, id: String) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let mut rx = self.revoked.subscribe();
        Box::pin(async move {
            loop {
                if rx.borrow_and_update().contains(&id) {
                    return;
                }
                if rx.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
            }
        })
    }

    fn start(&self, principal: &str, call: &str, from: From, now_ms: i64) {
        let mut s = self.state.lock().unwrap();
        let seen = s.seen.entry(principal.to_string()).or_insert(Seen {
            last_ms: 0,
            call: String::new(),
            from: From::Unknown,
            open: 0,
            dirty: true,
        });
        seen.last_ms = now_ms;
        seen.call = call.to_string();
        if !matches!(from, From::Unknown) {
            seen.from = from;
        }
        seen.open += 1;
        seen.dirty = true;
        *s.hours.entry((principal.to_string(), now_ms - now_ms % HOUR_MS)).or_default() += 1;
    }

    fn end(&self, principal: &str) {
        if let Some(seen) = self.state.lock().unwrap().seen.get_mut(principal) {
            seen.open = seen.open.saturating_sub(1);
        }
    }

    /// Calls each principal has open now: its streams, and any call still being answered.
    pub fn open(&self) -> HashMap<String, u32> {
        self.state.lock().unwrap().seen.iter().map(|(p, s)| (p.clone(), s.open)).collect()
    }

    /// Writes what changed since the last time, and forgets calls older than [`KEPT_MS`].
    pub async fn flush(&self, now_ms: i64) -> Result<()> {
        let (seen, hours) = {
            let mut s = self.state.lock().unwrap();
            let seen: Vec<(String, i64, String, From)> = s
                .seen
                .iter_mut()
                .filter(|(_, v)| v.dirty)
                .map(|(p, v)| {
                    v.dirty = false;
                    (p.clone(), v.last_ms, v.call.clone(), v.from.clone())
                })
                .collect();
            (seen, std::mem::take(&mut s.hours))
        };
        let mut rows = Vec::with_capacity(seen.len());
        for (principal, last_ms, call, from) in seen {
            rows.push((principal, last_ms, call, self.address(&from).await));
        }
        let mut tx = self.db.pool.begin().await?;
        for (principal, last_ms, call, address) in rows {
            sqlx::query(
                "INSERT INTO activity (principal, last_ms, last_call, address) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (principal) DO UPDATE SET last_ms = excluded.last_ms, last_call = excluded.last_call,
                   address = CASE excluded.address WHEN '' THEN activity.address ELSE excluded.address END",
            )
            .bind(principal)
            .bind(last_ms)
            .bind(call)
            .bind(address)
            .execute(&mut *tx)
            .await?;
        }
        for ((principal, hour_ms), count) in hours {
            sqlx::query(
                "INSERT INTO calls (principal, hour_ms, count) VALUES (?1, ?2, ?3)
                 ON CONFLICT (principal, hour_ms) DO UPDATE SET count = calls.count + excluded.count",
            )
            .bind(principal)
            .bind(hour_ms)
            .bind(count)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM calls WHERE hour_ms < ?1").bind(now_ms - KEPT_MS).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// `host (login) on <tailnet>` for a tailnet peer, the IP address for the host's network.
    pub(crate) async fn address(&self, from: &From) -> String {
        match from {
            From::Unknown => String::new(),
            From::Tcp(ip) => ip.to_string(),
            From::Tailnet(remote) => {
                let mut peers = self.peers.lock().await;
                if !peers.contains_key(&remote.addr) {
                    let who = remote.peer().await.map(|p| p.to_string()).unwrap_or_else(|| remote.addr.clone());
                    peers.insert(remote.addr.clone(), who);
                }
                format!("{} on {}", peers[&remote.addr], remote.tailnet_name())
            }
        }
    }

    /// Each principal's last call (`principal`, ms, method, address), from the database.
    pub async fn last_calls(&self) -> Result<Vec<(String, i64, String, String)>> {
        Ok(sqlx::query_as("SELECT principal, last_ms, last_call, address FROM activity")
            .fetch_all(&self.db.pool)
            .await?)
    }

    /// Calls per hour since `since_ms`: (`principal`, hour, count).
    pub async fn calls_since(&self, since_ms: i64) -> Result<Vec<(String, i64, i64)>> {
        Ok(sqlx::query_as("SELECT principal, hour_ms, count FROM calls WHERE hour_ms >= ?1 ORDER BY hour_ms")
            .bind(since_ms)
            .fetch_all(&self.db.pool)
            .await?)
    }
}

/// What the paths of the calls that nodes make begin with. Those say themselves what they tell a node that the hub does
/// not know.
const NODES: &str = "/saarthi.node.";

/// For which session of its a machine calls.
const SESSION: &str = "saarthi-session";

/// What an app calls the node of its own that calls.
const NODE: &str = "saarthi-node";

/// The node that a call is of, for what is done for it.
#[derive(Clone)]
pub(crate) struct ItsNode(pub Holder);

const V2: &str = "/saarthi.control.v2.";

/// What a client is told whose credential the hub does not know.
pub(crate) fn unknown_client() -> tonic::Status {
    tonic::Status::unauthenticated("unknown client token")
}

/// The calls that nobody is known by yet, as whoever makes them is to join (ADR-0109).
const OPEN: [&str; 2] = ["/saarthi.control.v2.Hub/Invited", "/saarthi.control.v2.Hub/Redeem"];

/// The layer before every call, for `tonic::transport::Server::builder().layer(..)`: it finds who calls, once, notes the
/// call and hands [`Who`] on with it. A client that the hub does not know comes no further, but to take an invite.
#[derive(Clone)]
pub struct Layer(pub Hub);

impl Hub {
    /// What somebody is told whose credential was good once. Nobody else learns that there was one: it takes the
    /// credential itself.
    pub(crate) fn let_out(&self, auth: &str) -> Option<tonic::Status> {
        let person = [&self.client_tokens, &self.node_tokens, &self.app_tokens].iter().find_map(|t| t.once_of(auth))?;
        let owner = self.authz.owner();
        let words = match self.authz.is_person(&person) {
            true => format!(
                "this way in to the hub was revoked: {person} can invite it anew on the hub's page, or ask {owner}"
            ),
            false => format!("{person} is no more on this hub: ask {owner} for an invite"),
        };
        Some(tonic::Status::unauthenticated(words))
    }
}

impl Layer {
    /// Who calls, for a call whose token the hub knows: as it is noted, `node:<name>` or `client:<name>`, the token
    /// and, of a client, for what is done for it.
    fn caller<B>(&self, request: &http::Request<B>) -> Option<(String, Holder, Option<Who>)> {
        let auth = request.headers().get("authorization")?.to_str().ok()?;
        if request.uri().path().starts_with(NODES) {
            let holder = self.node(request.headers())?;
            return Some((format!("node:{}", holder.name), holder, None));
        }
        let v2 = request.uri().path().starts_with(V2);
        // A call for a session that no machine of its makes is not whoever else's it is by the credential: they may more.
        if v2 && request.headers().contains_key(SESSION) {
            return None;
        }
        let of = |h: &Holder| (h.name.clone(), h.person.clone(), h.id.clone());
        if let Some(holder) = self.0.client_tokens.holder(auth) {
            let (name, person, token) = of(&holder);
            let who = Who::Client { name, person, token };
            return Some((who.launcher(), holder, Some(who)));
        }
        // What came after 0.30 has the calls of today alone.
        if !v2 {
            return None;
        }
        let holder = self.0.app_tokens.holder(auth)?;
        let (id, person, token) = of(&holder);
        let who = Who::App { id, person, token };
        Some((who.launcher(), holder, Some(who)))
    }
}

impl Layer {
    /// The node whose credential this is; or a node of an app's own, by the app's credential and the name that the app gives
    /// it (ADR-0110, 3).
    fn node(&self, headers: &http::HeaderMap) -> Option<Holder> {
        let auth = headers.get("authorization")?.to_str().ok()?;
        self.0.node_tokens.holder(auth).or_else(|| {
            let app = self.0.app_tokens.holder(auth).filter(|app| self.0.authz.links_nodes(&app.name))?;
            let name = headers.get(NODE)?.to_str().ok().filter(|name| crate::people::valid_name(name))?;
            Some(Holder { app: format!("app:{}", app.name), name: format!("{}/{name}", app.name), ..app })
        })
    }

    /// Why somebody comes no further.
    fn unknown<B>(&self, request: &http::Request<B>) -> tonic::Status {
        let auth = request.headers().get("authorization").and_then(|a| a.to_str().ok()).unwrap_or_default();
        if self.0.client_tokens.holder(auth).is_some() {
            return tonic::Status::permission_denied(
                "this names a session (`saarthi-session`), which is a machine's to do, with its own credential: a client's calls are its person's",
            );
        }
        match self.0.app_tokens.holder(auth) {
            Some(_) if request.headers().contains_key(SESSION) => tonic::Status::permission_denied(
                "this comes from a session on a node of an app's own, and the app has no such node now",
            ),
            Some(_) => tonic::Status::permission_denied(
                "an app calls saarthi.control.v2, and no older one: `saarthi`, but not `saarthi ctl`",
            ),
            // By its form alone: whether there is such an invite is told to nobody here.
            None if auth.strip_prefix("Bearer ").is_some_and(|token| token.starts_with(crate::invites::CODE)) => {
                tonic::Status::unauthenticated(
                    "this is an invite's code, and no token: join with the invite's link, or make a token on the hub's page (it begins with sc_)",
                )
            }
            None => self.0.let_out(auth).unwrap_or_else(unknown_client),
        }
    }

    /// The machine and the session that it says it calls for. That is a machine's to say, and nobody else's: of whoever
    /// brings another credential it is not read.
    fn of_a_session<B>(&self, request: &http::Request<B>) -> Option<(Holder, String)> {
        let session = request.headers().get(SESSION).filter(|_| request.uri().path().starts_with(V2))?;
        Some((self.node(request.headers())?, session.to_str().ok()?.to_string()))
    }
}

impl<S> tower_layer::Layer<S> for Layer {
    type Service = Noted<S>;
    fn layer(&self, inner: S) -> Noted<S> {
        Noted { inner, layer: self.clone() }
    }
}

#[derive(Clone)]
pub struct Noted<S> {
    inner: S,
    layer: Layer,
}

/// The client's calls that wait for something to happen, and are given up with whoever waits.
const WAITS: [&str; 3] = ["AwaitTurn", "Wait", "Ask"];

/// Whether a call is carried out to its end though its caller hangs up. What it writes down it tells of, and holds
/// the hub to, after that: cut in between, a session had labels that nobody was told of, and a token was revoked in the
/// record and let in. A node's own calls end with it, as an answer that is paid for by the word.
fn is_done_wholly(path: &str) -> bool {
    path.starts_with("/saarthi.control.") && path.rsplit('/').next().is_some_and(|call| !WAITS.contains(&call))
}

type Answer<E> = Pin<Box<dyn Future<Output = Result<http::Response<tonic::body::Body>, E>> + Send>>;

impl<S, B> tower_service::Service<http::Request<B>> for Noted<S>
where
    S: tower_service::Service<http::Request<B>, Response = http::Response<tonic::body::Body>> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    B: Send + 'static,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = S::Error;
    type Future = Answer<S::Error>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut request: http::Request<B>) -> Self::Future {
        let from = From::of(&request);
        if OPEN.contains(&request.uri().path()) {
            request.extensions_mut().insert(from);
            return Box::pin(to_its_end(self.inner.call(request)));
        }
        // The one that is ready to be called; what is left in its place is made ready for the next.
        let next = self.inner.clone();
        let inner = std::mem::replace(&mut self.inner, next);
        let hub = self.layer.0.clone();
        if let Some((holder, session)) = self.layer.of_a_session(&request) {
            return Box::pin(async move {
                let over = hub.is_over(session.clone());
                match hub.calls_as(&holder, &session).await {
                    Ok(who) => {
                        request.extensions_mut().insert(who);
                        noted(hub, inner, request, from, format!("node:{}", holder.name), holder, Kind::Node, over)
                            .await
                    }
                    Err(status) => Ok(status.into_http()),
                }
            });
        }
        let Some((principal, holder, who)) = self.layer.caller(&request) else {
            return match request.uri().path().starts_with(NODES) {
                true => Box::pin({
                    let mut inner = inner;
                    inner.call(request)
                }),
                false => Box::pin(std::future::ready(Ok(self.layer.unknown(&request).into_http()))),
            };
        };
        let kind = if who.is_some() { Kind::Client } else { Kind::Node };
        match who {
            Some(who) => drop(request.extensions_mut().insert(who)),
            None => drop(request.extensions_mut().insert(ItsNode(holder.clone()))),
        }
        noted(hub, inner, request, from, principal, holder, kind, Box::pin(std::future::pending()))
    }
}

/// Carries out the call of somebody who is known, notes it, and ends its answer when their credential is revoked, or they
/// are `over`.
#[allow(clippy::too_many_arguments)]
fn noted<S, B>(
    hub: Hub,
    mut inner: S,
    request: http::Request<B>,
    from: From,
    principal: String,
    holder: Holder,
    kind: Kind,
    over: Over,
) -> Answer<S::Error>
where
    S: tower_service::Service<http::Request<B>, Response = http::Response<tonic::body::Body>> + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    B: Send + 'static,
{
    let method = request.uri().path().rsplit('/').next().unwrap_or_default().to_string();
    let activity = hub.activity.clone();
    activity.start(&principal, &method, from, crate::node_service::now_ms());
    let revoked = activity.revoked(holder.id.clone());
    let open = Open { activity, principal };
    let wholly = is_done_wholly(request.uri().path());
    let answer: Answer<S::Error> = if holder.waits {
        Box::pin(async move {
            let taken = to_its_end(async move { hub.takes_over(kind, &holder.id).await }).await;
            match taken {
                Ok(()) => inner.call(request).await,
                Err(status) => Ok(status.into_http()),
            }
        })
    } else {
        Box::pin(inner.call(request))
    };
    let answer: Answer<S::Error> = if wholly { Box::pin(to_its_end(answer)) } else { answer };
    Box::pin(async move {
        let response = answer.await?;
        let revoked = Box::pin(async move {
            tokio::select! {
                () = revoked => {}
                () = over => {}
            }
        });
        Ok(response.map(|body| tonic::body::Body::new(Guarded { body, revoked, ended: false, _open: open })))
    })
}

/// Ready once whoever calls is no more.
type Over = Pin<Box<dyn Future<Output = ()> + Send>>;

impl Hub {
    /// Whom a machine calls for by `saarthi-session`: a session of its own that runs, as the record has it now.
    async fn calls_as(&self, holder: &Holder, id: &str) -> Result<Who, tonic::Status> {
        let none = || tonic::Status::permission_denied("no session by this id runs on this machine");
        let known = self.db.sessions_of(&[id.to_string()]).await.map_err(crate::control::internal)?.pop();
        let s = known.map(|k| k.session).filter(|s| s.ended_ms.is_none()).ok_or_else(none)?;
        if self.node_name(&s.node_id).await? != holder.name {
            return Err(none());
        }
        // What it may rests on how it runs.
        self.authz.set_session(&s.node_id, &s).map_err(crate::control::internal)?;
        let line = self.authz.line(&s.node_id, &s);
        Ok(Who::Session { id: s.id, node: s.node_id, person: line.person, app: line.app, first: line.launcher })
    }

    /// Ready once a session has ended, or is gone.
    fn is_over(&self, id: String) -> Over {
        let (hub, mut news) = (self.clone(), self.live.subscribe());
        Box::pin(async move {
            loop {
                match news.recv().await {
                    Ok(News::Gone(gone)) if gone == id => return,
                    Ok(News::Is(u)) => {
                        if matches!(&u.body, Some(update::Body::Session(s)) if s.id == id && s.ended_ms.is_some()) {
                            return;
                        }
                    }
                    Ok(_) => {}
                    // It may have been among what was missed.
                    Err(RecvError::Lagged(_)) => {
                        let now = hub.db.sessions_of(std::slice::from_ref(&id)).await;
                        if now.is_ok_and(|k| k.first().is_none_or(|k| k.session.ended_ms.is_some())) {
                            return;
                        }
                    }
                    Err(RecvError::Closed) => return std::future::pending().await,
                }
            }
        })
    }
}

/// Goes on with `f` when nobody waits for it any more.
pub(crate) async fn to_its_end<T: Send + 'static>(f: impl Future<Output = T> + Send + 'static) -> T {
    match tokio::spawn(f).await {
        Ok(done) => done,
        Err(e) => match e.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            // The hub is stopping.
            Err(_) => std::future::pending().await,
        },
    }
}

/// A call open until its answer's body is done with.
struct Open {
    activity: Arc<Activity>,
    principal: String,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.activity.end(&self.principal);
    }
}

struct Guarded {
    body: tonic::body::Body,
    /// Ready when the call's token is revoked: the answer ends there.
    revoked: Pin<Box<dyn Future<Output = ()> + Send>>,
    ended: bool,
    _open: Open,
}

impl Body for Guarded {
    type Data = Bytes;
    type Error = tonic::Status;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, tonic::Status>>> {
        if self.ended {
            return Poll::Ready(None);
        }
        if self.revoked.as_mut().poll(cx).is_ready() {
            self.ended = true;
            return Poll::Ready(Some(Err(tonic::Status::unauthenticated("the token was revoked"))));
        }
        Pin::new(&mut self.body).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.ended || self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_s_calls_are_done_wholly_but_for_those_that_wait() {
        for (path, wholly) in [
            ("/saarthi.control.v1.ControlService/SetLabels", true),
            ("/saarthi.control.v2.Admin/RevokeCredential", true),
            ("/saarthi.control.v1.ControlService/AwaitTurn", false),
            ("/saarthi.control.v2.Sessions/Wait", false),
            ("/saarthi.control.v2.Sessions/Ask", false),
            ("/saarthi.node.v2.NodeService/ClaudeApi", false),
        ] {
            assert_eq!(is_done_wholly(path), wholly, "{path}");
        }
    }

    #[tokio::test]
    async fn a_call_is_its_node_or_client_by_the_service_and_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let tokens = |line: &str| crate::tokens::Tokens::parse(line).unwrap();
        let db = dir.path().join("hub.db");
        let cfg = crate::config::Config::new(db, tokens("laptop t-node\n"), tokens("phone t-phone\n"));
        let layer = Layer(Hub::build(cfg).await.unwrap());
        let call = |path: &str, token: &str| {
            let r =
                http::Request::builder().uri(path).header("authorization", format!("Bearer {token}")).body(()).unwrap();
            layer.caller(&r).map(|(noted, holder, who)| (noted, holder.id, who.map(|w| w.launcher())))
        };
        let named = |p: &str, token: &str, who| {
            Some((p.to_string(), format!("file:{}", &crate::tokens::hash(token)[..16]), who))
        };
        assert_eq!(call("/saarthi.node.v2.NodeService/Link", "t-node"), named("node:laptop", "t-node", None));
        assert_eq!(
            call("/saarthi.control.v1.ControlService/Watch", "t-phone"),
            named("client:phone", "t-phone", Some("client:phone".to_string()))
        );
        // A token of the other kind, or none the hub knows, is nobody's call.
        assert_eq!(call("/saarthi.control.v1.ControlService/Watch", "t-node"), None);
        assert_eq!(call("/saarthi.node.v2.NodeService/Link", "t-phone"), None);
        assert_eq!(call("/saarthi.control.v1.ControlService/Watch", "nope"), None);
    }

    #[tokio::test]
    async fn calls_are_counted_by_the_hour_and_kept_a_month() {
        let dir = tempfile::tempdir().unwrap();
        let a = Activity::new(Db::open(&dir.path().join("hub.db")).await.unwrap());
        let day = 24 * HOUR_MS;
        a.start("client:phone", "Watch", From::Unknown, 40 * day);
        a.start("client:phone", "Prompt", From::Tcp([10, 0, 0, 2].into()), 40 * day + 10);
        a.end("client:phone");
        a.flush(40 * day).await.unwrap();
        a.start("client:phone", "Prompt", From::Unknown, 40 * day + 20);
        a.flush(40 * day).await.unwrap();
        assert_eq!(a.calls_since(0).await.unwrap(), [("client:phone".into(), 40 * day, 3)]);
        // The address an unknown one does not overwrite; one call still open.
        assert_eq!(
            a.last_calls().await.unwrap(),
            [("client:phone".into(), 40 * day + 20, "Prompt".into(), "10.0.0.2".into())]
        );
        assert_eq!(a.open()["client:phone"], 2);
        // A month on, the old hour is gone.
        a.flush(40 * day + KEPT_MS + HOUR_MS).await.unwrap();
        assert!(a.calls_since(0).await.unwrap().is_empty());
    }
}
