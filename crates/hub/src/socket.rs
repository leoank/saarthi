//! The hub's own socket (ADR-0109, 6): by it the first credential of a hub is made, and the way back in is found by
//! whoever has lost all of theirs. It takes one call, [`CALL`], from the hub's own user and root, and those could write
//! the hub's record as well.

use std::convert::Infallible;
use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context as Poller, Poll};

use anyhow::{Context, Result, bail};
use saarthi_proto::control::v2::admin_client::AdminClient;
use saarthi_proto::control::v2::admin_server::AdminServer;
use tokio::net::{UnixListener, UnixStream};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnixListenerStream;
use tonic::Status;
use tonic::transport::{Channel, Endpoint};

use crate::activity::to_its_end;
use crate::node_service::Hub;
use crate::who::Who;

/// All that the socket carries.
const CALL: &str = "/saarthi.control.v2.Admin/Invite";

/// Where the socket of the hub is that keeps its record at `db`.
pub fn path(db: &Path) -> PathBuf {
    db.with_file_name("hub.sock")
}

/// Serves it until the task is dropped.
pub async fn serve(path: &Path, hub: Hub) -> Result<()> {
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        bail!("another hub answers on {}", path.display());
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).with_context(|| format!("listening on {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let own = UnixStream::pair()?.0.peer_cred()?.uid();
    let known = move |c: std::io::Result<UnixStream>| {
        let c = c.ok()?;
        let uid = c.peer_cred().ok()?.uid();
        if uid != own && uid != 0 {
            tracing::warn!(uid, "somebody else knocked at the hub's own socket");
            return None;
        }
        Some(Ok::<_, std::io::Error>(c))
    };
    let served = tonic::transport::Server::builder().layer(OnlyInvites).add_service(AdminServer::new(hub));
    served.serve_with_incoming(UnixListenerStream::new(listener).filter_map(known)).await?;
    Ok(())
}

/// A client of it, for `saarthi-hub invite`.
pub async fn client(path: &Path) -> Result<AdminClient<Channel>> {
    let at = path.to_path_buf();
    let channel = Endpoint::from_static("http://hub").connect_with_connector(To(at)).await;
    let why = "is the hub running, and is this its user or root?";
    Ok(AdminClient::new(channel.with_context(|| format!("no hub answers on {}: {why}", path.display()))?))
}

#[derive(Clone)]
struct To(PathBuf);

impl tower_service::Service<http::Uri> for To {
    type Response = hyper_util::rt::TokioIo<UnixStream>;
    type Error = std::io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _: &mut Poller<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: http::Uri) -> Self::Future {
        let path = self.0.clone();
        Box::pin(async move { UnixStream::connect(path).await.map(hyper_util::rt::TokioIo::new) })
    }
}

#[derive(Clone)]
struct OnlyInvites;

impl<S> tower_layer::Layer<S> for OnlyInvites {
    type Service = Inviting<S>;
    fn layer(&self, inner: S) -> Inviting<S> {
        Inviting(inner)
    }
}

#[derive(Clone)]
struct Inviting<S>(S);

impl<S, B> tower_service::Service<http::Request<B>> for Inviting<S>
where
    S: tower_service::Service<http::Request<B>, Response = http::Response<tonic::body::Body>, Error = Infallible>,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Poller<'_>) -> Poll<Result<(), Infallible>> {
        self.0.poll_ready(cx)
    }

    fn call(&mut self, mut request: http::Request<B>) -> Self::Future {
        if request.uri().path() != CALL {
            let no = Status::permission_denied("the hub's own socket makes invites, and nothing else");
            return Box::pin(std::future::ready(Ok(no.into_http())));
        }
        request.extensions_mut().insert(Who::Socket);
        Box::pin(to_its_end(self.0.call(request)))
    }
}
