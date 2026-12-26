//! The machine's own socket (ADR-0109, 8 and 10): `<state>/run/control.sock`, by which whatever runs as this user calls
//! the hub as the client that came with the machine. A call is carried whole and not read. It takes the calls of
//! [`CARRIED`] and no other, whoever's credential comes with them: no admin's, and nothing of invites.
//!
//! While the hub is away the node answers by itself ([`crate::local`]). What is followed ends with `Again` when the side
//! changes, so that it is opened again at the other; any other call is finished where it was begun, or broken off with its
//! connection, and is then `Unsure`.

use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue, Response};
use saarthi_proto::control::v2::{Again, Away, Refused, failure::Why};
use saarthi_proto::failure::fail;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::watch;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnixListenerStream;
use tonic::Status;
use tonic::service::Routes;
use tower::ServiceExt;

use crate::hub_client::HubClient;
use crate::local::{self, Local};
use crate::outbox::Hub;

/// Where it is in the state directory. Its directory has nothing in it but sockets that no sandbox may have.
pub const PATH: &str = "run/control.sock";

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
            "StopTask",
            "Get",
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
    local: Routes,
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
            tracing::warn!(uid, "somebody else knocked at this machine's own socket");
            return None;
        }
        Some(Ok::<_, io::Error>(c))
    };
    let calls = axum::Router::new().fallback(carry).with_state(Arc::new(Carrier { hub, link, local: local.routes() }));
    let served = tonic::transport::Server::builder()
        .add_routes(Routes::from(calls))
        .serve_with_incoming(UnixListenerStream::new(listener).then(known).filter_map(|c| c));
    if let Err(e) = served.await {
        tracing::error!(error = %e, "this machine's own socket is gone");
    }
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
    async fn answer(&self, mut request: Request, here: bool) -> Result<Response<Body>, Status> {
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
        let away = |why: String| fail(why, Why::Away(Away { hub: true, node: String::new() }));
        let client =
            self.hub.machines_client().map_err(|e| away(format!("{e}: `saarthi join`, with an invite's link")))?;
        if !here {
            if request.headers().contains_key(AUTHORIZATION) {
                return Err(local::away("only it knows this credential. Without one you are this machine's user"));
            }
            if !local::answers(path) {
                return Err(local::away(local::its_own(path)));
            }
            let answer = self.local.clone().oneshot(request).await;
            return Ok(answer.unwrap_or_else(|never| match never {}).map(Body::new));
        }
        let headers = request.headers_mut();
        // A node's to say, of its sessions (ADR-0110).
        headers.remove("saarthi-session");
        // Whoever brings a credential is that one, and never the machine's owner instead.
        if !headers.contains_key(AUTHORIZATION) {
            let client = client.ok_or_else(|| {
                Status::unauthenticated("this machine joined without a client of its own: give a token")
            })?;
            let bearer = HeaderValue::from_str(&format!("Bearer {client}"));
            let mut bearer = bearer.map_err(|_| Status::unauthenticated("the machine's client is no credential"))?;
            bearer.set_sensitive(true);
            headers.insert(AUTHORIZATION, bearer);
        }
        let channel = self.hub.for_its_clients().await.map_err(away)?;
        match channel.oneshot(request.map(tonic::body::Body::new)).await {
            Ok(answer) => Ok(answer.map(Body::new)),
            Err(e) => {
                self.hub.forget_its_clients().await;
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
