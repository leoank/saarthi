//! The machine's own socket (ADR-0109, 8 and 10): `<state>/run/control.sock`, by which whatever runs as this user calls
//! the hub as the client that came with the machine. A call is carried whole and not read. It takes the calls of
//! [`CARRIED`] and no other, whoever's credential comes with them: no admin's, and nothing of invites.
//!
//! While the hub is away the node answers by itself ([`crate::local`]). What is followed ends with `Again` when the side
//! changes, so that it is opened again at the other; any other call is finished where it was begun, or broken off with its
//! connection, and is then `Unsure`.
//!
//! And each session's (ADR-0110, 4): what comes over it goes to the hub as that session, by the node's credential and the id
//! that the node knows it by, whatever the call says of itself. With the hub away it is refused.

use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue, Response};
use saarthi_proto::control::v2::hub_client::HubClient as HubCalls;
use saarthi_proto::control::v2::{Again, Away, HelloRequest, Refused, Unsupported, failure::Why};
use saarthi_proto::failure::fail;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, watch};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnixListenerStream;
use tonic::service::Routes;
use tonic::{Code, Status};
use tower::ServiceExt;

use crate::claude_api::{Whose, host_socket_dir};
use crate::hub_client::{HubClient, Kept};
use crate::local::{self, Local};
use crate::outbox::Hub;

/// Where it is in the state directory. Its directory has nothing in it but sockets that no sandbox may have.
pub const PATH: &str = "run/control.sock";

/// The variable that names a session's own to it, and to `saarthi` whichever socket it is to go by.
pub const VARIABLE: &str = "SAARTHI_SOCKET";

/// What would go before it (ADR-0109, 11), and is its person's: a session has them only where it is given them.
pub const OTHER_WAYS: [&str; 3] = ["SAARTHI_HUB", "SAARTHI_TOKEN_FILE", "SAARTHI_DIRECT"];

/// Of which session a call says that it is. A node's to say.
const SESSION: &str = "saarthi-session";

/// What it carries, a service with its calls. A call that comes new has to be put here, or in the test's list of what is
/// not carried.
const CARRIED: &[(&str, &[&str])] = &[
    ("saarthi.control.v2.Hub", &["Hello"]),
    (
        "saarthi.control.v2.Sessions",
        &[
            "Start",
            "Resume",
            "Send",
            "Unqueue",
            "Interrupt",
            "Kill",
            "SetModel",
            "SetMode",
            "SetAccount",
            "TaskOutput",
            "Tasks",
            "StopTask",
            "Commands",
            "Get",
            "Count",
            "List",
            "Events",
            "Wait",
            "SetLabels",
            "Delete",
            "GetDraft",
            "SetDraft",
            "Ask",
        ],
    ),
    ("saarthi.control.v2.Requests", &["List", "Resolve"]),
    ("saarthi.control.v2.Watch", &["Watch"]),
    ("saarthi.control.v2.Nodes", &["List", "Health", "Set", "Shells", "KillShell", "Terminal", "Exec", "Service"]),
    ("saarthi.control.v2.Accounts", &["List", "Set", "Models"]),
    ("saarthi.control.v2.Quotas", &["List"]),
    ("saarthi.control.v2.Stats", &["Query"]),
    ("saarthi.control.v2.Labels", &["Rules", "Values"]),
    ("saarthi.control.v2.Notifications", &["Subscribe", "RegisterPush"]),
    // As `saarthi ctl`, `connect` and `cp` speak still.
    (
        "saarthi.control.v1.ControlService",
        &[
            "ListNodes",
            "ListSessions",
            "ListPending",
            "Watch",
            "StreamSession",
            "AwaitTurn",
            "GetHealth",
            "Resolve",
            "AnswerQuestion",
            "Prompt",
            "Interrupt",
            "Unqueue",
            "SessionAbout",
            "SetModel",
            "SetPermissionMode",
            "SwitchAccount",
            "TaskOutput",
            "StopTask",
            "DeleteSession",
            "Kill",
            "Spawn",
            "Resume",
            "Fork",
            "SetLabels",
            "GetDraft",
            "SetDraft",
            "ListLabelRules",
            "Stats",
            "History",
            "Search",
            "SetKeepAwake",
            "ListClaudeTokens",
            "SetClaudeTokenExpiry",
            "SetDefaultClaudeToken",
            "SetClaudeTokenModel",
            "ListModels",
            "RegisterPush",
            "Notifications",
            "ServiceRequest",
            "Terminal",
            "ListShells",
            "KillShell",
            "Exec",
        ],
    ),
];

/// A call as a person reads it, `Admin.Invite`.
fn called(path: &str) -> String {
    path.rsplit_once('.').map_or(path, |(_, p)| p).replace('/', ".")
}

fn carried(path: &str) -> bool {
    let Some((service, call)) = path.strip_prefix('/').and_then(|p| p.split_once('/')) else { return false };
    CARRIED.iter().any(|(s, calls)| *s == service && calls.contains(&call))
}

/// Listens on it, for this user alone, in place of whatever was put there. The state directory's lock says that no other
/// node has it.
pub fn bind(state: &Path) -> io::Result<UnixListener> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let path = state.join(PATH);
    crate::sockets::fits(&path)?;
    let dir = path.parent().expect("in a directory");
    // Itself and not where it leads: a link would have the socket where a sandbox may be let in.
    if std::fs::symlink_metadata(dir).is_ok_and(|m| !m.is_dir()) {
        std::fs::remove_file(dir)?;
    }
    match std::fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?,
    }
    let listener = crate::sockets::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Those that are followed, or wait for what comes.
const FOLLOWS: [&str; 4] = [
    "/saarthi.control.v2.Watch/Watch",
    "/saarthi.control.v2.Sessions/Events",
    "/saarthi.control.v2.Sessions/Wait",
    "/saarthi.control.v2.Notifications/Subscribe",
];

struct Carrier {
    hub: Arc<HubClient>,
    link: watch::Receiver<Hub>,
    road: Kept,
    calls: As,
}

/// As whom a socket's calls are made.
enum As {
    /// The machine's client, or whoever's credential comes with one; without the hub the node answers.
    Machine(Routes),
    Session(Session),
}

struct Session {
    of: Whose,
    /// Gone with its socket: a connection may outlive that.
    lives: Weak<()>,
    /// As whom the hub took a call of it last.
    known: Mutex<String>,
}

fn is_here(hub: &Hub) -> bool {
    matches!(hub, Hub::Here)
}

/// Once the hub is away that was `here`, or here that was not.
async fn sides_change(mut link: watch::Receiver<Hub>, here: bool) {
    // A node that stops ends its calls with itself.
    if link.wait_for(|hub| is_here(hub) != here).await.is_err() {
        std::future::pending::<()>().await;
    }
}

fn again() -> Status {
    fail("another side of this machine's socket answers now: open it again from where you were", Why::Again(Again {}))
}

/// An answer that ends with [`again`] when the side changes.
struct Until {
    answer: Body,
    changes: Pin<Box<dyn Future<Output = ()> + Send>>,
    over: bool,
}

impl hyper::body::Body for Until {
    type Data = bytes::Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        if self.over {
            return Poll::Ready(None);
        }
        // What was said by then goes first.
        match Pin::new(&mut self.answer).poll_frame(cx) {
            Poll::Pending => {}
            ready => return ready,
        }
        std::task::ready!(self.changes.as_mut().poll(cx));
        self.over = true;
        let mut trailers = HeaderMap::new();
        let _ = again().add_header(&mut trailers);
        Poll::Ready(Some(Ok(hyper::body::Frame::trailers(trailers))))
    }
}

/// Serves it until the task is dropped.
pub(crate) async fn serve(listener: UnixListener, hub: Arc<HubClient>, link: watch::Receiver<Hub>, local: Local) {
    serve_as(listener, Carrier { hub, link, road: Default::default(), calls: As::Machine(local.routes()) }).await
}

/// A session's socket, for as long as it is held.
pub(crate) struct OfSession {
    path: PathBuf,
    task: tokio::task::JoinHandle<()>,
    _lives: Arc<()>,
}

impl OfSession {
    pub(crate) fn start(path: &Path, hub: Arc<HubClient>, link: watch::Receiver<Hub>, of: Whose) -> io::Result<Self> {
        let listener = crate::sockets::bind(path)?;
        let lives = Arc::new(());
        let calls = As::Session(Session { of, lives: Arc::downgrade(&lives), known: Default::default() });
        let task = tokio::spawn(serve_as(listener, Carrier { hub, link, road: Default::default(), calls }));
        Ok(Self { path: path.into(), task, _lives: lives })
    }
}

impl Drop for OfSession {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A name for the socket of a session on the host. It is no longer than a Claude API proxy's, whose directory it is in: that
/// is this user's alone, and no sandbox's.
pub(crate) fn name() -> String {
    format!("session-{}.sock", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

/// Whether a wrapper may have its session's socket there.
pub(crate) fn is_a_sessions(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    path.parent() == Some(&*host_socket_dir()) && name.starts_with("session-") && name.ends_with(".sock")
}

async fn serve_as(listener: UnixListener, carrier: Carrier) {
    // SAFETY: it only reads.
    let own = unsafe { libc::geteuid() };
    let known = move |c: io::Result<UnixStream>| async move {
        let Ok(c) = c else {
            // No descriptor is free, say: not asked again at once.
            tokio::time::sleep(Duration::from_millis(100)).await;
            return None;
        };
        let uid = c.peer_cred().ok()?.uid();
        if uid != own {
            tracing::warn!(uid, "somebody else knocked at a socket of this machine's user");
            return None;
        }
        Some(Ok::<_, io::Error>(c))
    };
    let calls = axum::Router::new().fallback(carry).with_state(Arc::new(carrier));
    let served = tonic::transport::Server::builder()
        .add_routes(Routes::from(calls))
        .serve_with_incoming(UnixListenerStream::new(listener).then(known).filter_map(|c| c));
    if let Err(e) = served.await {
        tracing::error!(error = %e, "a socket of this machine is gone");
    }
}

/// How long a session's first call waits until the node and the hub have heard of the session.
const KNOWN_IN: Duration = Duration::from_secs(8);

const V2: &str = "/saarthi.control.v2.";

fn away(why: String) -> Status {
    fail(why, Why::Away(Away { hub: true, node: String::new() }))
}

fn not_known(why: &str) -> Status {
    fail(format!("{why}. Nothing was done"), Why::Away(Away::default()))
}

fn bearer(credential: &str) -> Result<HeaderValue, Status> {
    let bearer = HeaderValue::from_str(&format!("Bearer {credential}"));
    let mut bearer = bearer.map_err(|_| Status::unauthenticated("this machine's is no credential"))?;
    bearer.set_sensitive(true);
    Ok(bearer)
}

async fn carry(State(carrier): State<Arc<Carrier>>, request: Request) -> Response<Body> {
    carrier.carry(request).await.unwrap_or_else(Status::into_http)
}

impl Carrier {
    async fn carry(&self, request: Request) -> Result<Response<Body>, Status> {
        let here = is_here(&self.link.borrow());
        if !FOLLOWS.contains(&request.uri().path()) {
            return self.answer(request, here).await;
        }
        let changes = sides_change(self.link.clone(), here);
        let mut changes: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(changes);
        let answer = tokio::select! {
            answer = self.answer(request, here) => answer?,
            () = &mut changes => return Err(again()),
        };
        Ok(answer.map(|answer| Body::new(Until { answer, changes, over: false })))
    }

    /// The hub's answer while it is `here`, and else the node's own.
    async fn answer(&self, request: Request, here: bool) -> Result<Response<Body>, Status> {
        match &self.calls {
            As::Machine(local) => self.as_the_machine(local, request, here).await,
            As::Session(session) => self.as_a_session(session, request, here).await,
        }
    }

    async fn as_a_session(
        &self,
        session: &Session,
        mut request: Request,
        here: bool,
    ) -> Result<Response<Body>, Status> {
        let path = request.uri().path();
        if !path.starts_with(V2) || !carried(path) {
            let what = called(path);
            let message = format!(
                "a session does not call {what}: it has `saarthi start`, `send`, `wait`, `show`, `ls` and `saarthi mcp`, for \
                 itself and the sessions that it started, and not `saarthi ctl`, nor what is an admin's"
            );
            let reason = "it comes over a session's own socket".into();
            return Err(fail(message, Why::Refused(Refused { action: what, resource: "Hub".into(), reason })));
        }
        if !here {
            return Err(local::away("what a session may do is the hub's to say. Nothing was done"));
        }
        let (id, node) = self.the_session(session).await?;
        let headers = request.headers_mut();
        headers.extend(node);
        headers.insert(SESSION, id);
        self.pass(request).await
    }

    /// As which session the hub takes a call now, and what says which node it is of. A program in it may be up before its node has heard of it, or the
    /// hub: that is waited for, as an MCP server asks once and is done without ever after.
    async fn the_session(&self, session: &Session) -> Result<(HeaderValue, HeaderMap), Status> {
        let soon = tokio::time::Instant::now() + KNOWN_IN;
        // All that the node's own calls have: of an app's node the credential alone would be the app.
        let node = self.hub.authed(()).map_err(away)?.into_parts().0.into_headers();
        let mut known = session.known.lock().await;
        loop {
            if session.lives.strong_count() == 0 {
                return Err(not_known("the session of this socket is over"));
            }
            let id = session.of.id().await;
            let header = HeaderValue::from_str(&id).map_err(|_| Status::internal("a session's id is no header"))?;
            if !id.is_empty() {
                if *known == id {
                    return Ok((header, node));
                }
                let mut hello = self.hub.authed(HelloRequest::default()).map_err(away)?;
                hello.metadata_mut().insert(SESSION, id.parse().map_err(|_| Status::internal("it was a header"))?);
                match HubCalls::new(self.hub.connection(&self.road).await.map_err(away)?).hello(hello).await {
                    Ok(_) => {
                        *known = id;
                        return Ok((header, node));
                    }
                    // It knows this node by its link.
                    Err(e) if matches!(e.code(), Code::Unauthenticated | Code::Unimplemented) => {
                        let message = "the hub is older than sessions that call it as themselves: it has to be upgraded. \
                                       Nothing was done, by nobody else either";
                        return Err(fail(message, Why::Unsupported(Unsupported { what: "session".into() })));
                    }
                    Err(e) if e.code() == Code::PermissionDenied => {}
                    Err(e) => {
                        *self.road.lock().await = None;
                        return Err(away(format!("the hub is not reached: {}", e.message())));
                    }
                }
            }
            if tokio::time::Instant::now() > soon {
                return Err(not_known("this session is not known at the hub yet: ask again in a moment"));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn as_the_machine(&self, local: &Routes, mut request: Request, here: bool) -> Result<Response<Body>, Status> {
        let path = request.uri().path();
        if !carried(path) {
            let what = called(path);
            let message = format!(
                "this machine's own socket does not carry {what}: what is an admin's, and invites, are done on the hub's \
                 page, by a client of your own (--hub, --token-file), or on the hub's machine with `saarthi-hub invite`"
            );
            let reason = "a program of any kind may call here".into();
            return Err(fail(message, Why::Refused(Refused { action: what, resource: "Hub".into(), reason })));
        }
        let client =
            self.hub.machines_client().map_err(|e| away(format!("{e}: `saarthi join`, with an invite's link")))?;
        if !here {
            if request.headers().contains_key(AUTHORIZATION) {
                return Err(local::away("only it knows this credential. Without one you are this machine's user"));
            }
            if !local::answers(path) {
                return Err(local::away(local::its_own(path)));
            }
            let answer = local.clone().oneshot(request).await;
            return Ok(answer.unwrap_or_else(|never| match never {}).map(Body::new));
        }
        let headers = request.headers_mut();
        // A node's to say, of its sessions (ADR-0110).
        headers.remove(SESSION);
        // Whoever brings a credential is that one, and never the machine's owner instead.
        if !headers.contains_key(AUTHORIZATION) {
            let client = client.ok_or_else(|| {
                Status::unauthenticated("this machine joined without a client of its own: give a token")
            })?;
            headers.insert(AUTHORIZATION, bearer(&client)?);
        }
        self.pass(request).await
    }

    async fn pass(&self, request: Request) -> Result<Response<Body>, Status> {
        let channel = self.hub.connection(&self.road).await.map_err(away)?;
        match channel.oneshot(request.map(tonic::body::Body::new)).await {
            Ok(answer) => Ok(answer.map(Body::new)),
            Err(e) => {
                *self.road.lock().await = None;
                let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(&e);
                while let Some(c) = cause {
                    if c.is::<tonic::ConnectError>() {
                        return Err(away(format!("the hub is not reached: {c}")));
                    }
                    cause = c.source();
                }
                Err(fail("the connection to the hub broke", Why::Unsure(Default::default())))
            }
        }
    }
}

/// Where the socket of the node with this state directory is.
pub fn path(state: &Path) -> PathBuf {
    state.join(PATH)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// What is not carried: an admin's, what makes or takes an invite, and rules that hold for everybody.
    const NOT: &[&str] = &[
        "v2.Hub/Invited",
        "v2.Hub/Redeem",
        "v2.Accounts/Share",
        // Its client may not either (ADR-0114).
        "v2.Nodes/LookAtFolder",
        "v2.Nodes/TrustFolder",
        "v2.Quotas/Set",
        "v2.Quotas/Remove",
        "v2.Labels/SetRule",
        "v2.Labels/DeleteRule",
        "v1.ControlService/SetLabelRule",
        "v1.ControlService/DeleteLabelRule",
        "v1.ControlService/ListPolicies",
        "v1.ControlService/SetPolicy",
        "v1.ControlService/DeletePolicy",
        "v1.ControlService/ListRefusals",
        "v1.ControlService/EnrolAdmin",
    ];

    #[test]
    fn every_call_there_is_is_carried_or_said_not_to_be() {
        let (mut calls, mut on) = (Vec::new(), 0);
        for v in ["v1", "v2"] {
            for file in std::fs::read_dir(format!("../proto/proto/saarthi/control/{v}")).unwrap() {
                let mut service = String::new();
                for line in std::fs::read_to_string(file.unwrap().path()).unwrap().lines() {
                    if let Some(s) = line.strip_prefix("service ") {
                        service = s.trim_end_matches(" {").into();
                    } else if let Some(c) = line.trim_start().strip_prefix("rpc ") {
                        calls.push(format!("{v}.{service}/{}", c.split_once('(').unwrap().0));
                    }
                }
            }
        }
        for call in &calls {
            let not = call.starts_with("v2.Admin/") || NOT.contains(&&**call);
            assert_ne!(carried(&format!("/saarthi.control.{call}")), not, "{call}");
            on += usize::from(!not);
        }
        assert_eq!(on, CARRIED.iter().map(|(_, c)| c.len()).sum::<usize>(), "a call is named that is not there");
        for odd in
            ["", "/", "saarthi.control.v2.Hub/Hello", "//saarthi.control.v2.Hub/Hello", "/saarthi.control.v2.Hub/hello"]
        {
            assert!(!carried(odd), "{odd}");
        }
        assert!(!carried("/saarthi.node.v2.NodeService/Link") && !carried("/saarthi.control.v2.Hub/Hello/../Redeem"));
    }

    #[tokio::test]
    async fn it_is_this_users_alone_whatever_was_put_in_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let (state, other) = (dir.path().join("state"), dir.path().join("other"));
        let mode = |p: &Path| std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
        let puts: [(&str, &dyn Fn()); 6] = [
            ("nothing", &|| ()),
            ("a link to another directory", &|| std::os::unix::fs::symlink(&other, state.join("run")).unwrap()),
            ("a file", &|| std::fs::write(state.join("run"), "x").unwrap()),
            ("an open directory with a link", &|| {
                std::fs::create_dir(state.join("run")).unwrap();
                std::fs::set_permissions(state.join("run"), PermissionsExt::from_mode(0o777)).unwrap();
                std::os::unix::fs::symlink(other.join("kept"), path(&state)).unwrap();
            }),
            ("a file as the socket", &|| {
                std::fs::create_dir(state.join("run")).unwrap();
                std::fs::write(path(&state), "x").unwrap();
            }),
            ("the socket of a node that was killed", &|| {
                std::fs::create_dir(state.join("run")).unwrap();
                drop(std::os::unix::net::UnixListener::bind(path(&state)).unwrap());
            }),
        ];
        for (what, put) in puts {
            let _ = std::fs::remove_dir_all(&state);
            let _ = std::fs::remove_dir_all(&other);
            std::fs::create_dir_all(&state).unwrap();
            std::fs::create_dir(&other).unwrap();
            std::fs::write(other.join("kept"), "kept").unwrap();
            std::fs::set_permissions(&other, PermissionsExt::from_mode(0o755)).unwrap();
            put();
            let _listener = bind(&state).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!((mode(&state.join("run")), mode(&path(&state))), (0o700, 0o600), "{what}");
            assert!(state.join("run").symlink_metadata().unwrap().is_dir(), "{what}");
            assert!(std::os::unix::net::UnixStream::connect(path(&state)).is_ok(), "{what}");
            assert_eq!(std::fs::read_to_string(other.join("kept")).unwrap(), "kept", "{what}");
            assert_eq!((mode(&other), std::fs::read_dir(&other).unwrap().count()), (0o755, 1), "{what}");
        }
        // What cannot be taken away is said, and nothing in it is.
        std::fs::remove_file(path(&state)).unwrap();
        std::fs::create_dir(path(&state)).unwrap();
        std::fs::write(path(&state).join("kept"), "kept").unwrap();
        assert!(bind(&state).is_err() && path(&state).join("kept").exists());
    }
}
