//! What only saarthi needs of a tailnet identity, over sandhi's crate: tonic's connector, and
//! connections that tell tonic who called.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use hyper_util::rt::TokioIo;
pub use sandhi_tailnet::{AuthKey, Options, Peer, Remote, Tailnet};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::UnixStream;
use tokio_stream::{Stream, StreamExt};
use tonic::transport::Uri;
use tonic::transport::server::Connected;

/// Connections accepted on `port`, for tonic's `serve_with_incoming`.
pub fn incoming(tailnet: &Arc<Tailnet>, port: u16) -> io::Result<impl Stream<Item = io::Result<Conn>> + use<>> {
    let accepted = tailnet.incoming(port).map_err(|e| io::Error::other(format!("{e:#}")))?;
    Ok(accepted.map(|c| c.map(Conn)))
}

/// A connector for tonic's `Endpoint::connect_with_connector`: dials the endpoint's host and
/// port on `tailnet`.
pub fn connector(
    tailnet: &Arc<Tailnet>,
) -> impl tower::Service<
    Uri,
    Response = TokioIo<UnixStream>,
    Error = io::Error,
    Future = impl Future<Output = io::Result<TokioIo<UnixStream>>> + Send,
> + Clone
+ Send
+ 'static {
    let tailnet = tailnet.clone();
    tower::service_fn(move |uri: Uri| {
        let tailnet = tailnet.clone();
        async move {
            let host = uri.host().ok_or_else(|| io::Error::other("no host in the address"))?;
            let port = uri.port_u16().unwrap_or(80);
            Ok(TokioIo::new(tailnet.dial(&format!("{host}:{port}")).await?))
        }
    })
}

/// sandhi's connection, whose caller tonic puts in each request's extensions.
pub struct Conn(sandhi_tailnet::Conn);

impl Connected for Conn {
    type ConnectInfo = Remote;
    fn connect_info(&self) -> Remote {
        self.0.remote().clone()
    }
}

impl AsyncRead for Conn {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Conn {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}
