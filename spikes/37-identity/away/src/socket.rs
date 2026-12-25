//! The machine's socket: each call goes whole to the hub while it is there, with the machine's credential put in, and else
//! to the node.

use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body::Frame;
use saarthi_proto::control::v2::{Again, Unsure, failure::Why};
use saarthi_proto::failure::fail;
use tokio::sync::watch;
use tonic::Status;
use tonic::body::Body;
use tonic::transport::Channel;
use tower::ServiceExt;

/// What a socket carries, for the run to say.
#[derive(Default)]
pub struct Carried {
    pub to_hub: AtomicU32,
    pub to_node: AtomicU32,
    pub strangers: AtomicU32,
}

pub struct Router {
    pub up: watch::Receiver<bool>,
    pub hub: Channel,
    pub bearer: http::HeaderValue,
    pub node: tonic::service::Routes,
    pub carried: Arc<Carried>,
}

fn streams(path: &str) -> bool {
    ["/Events", "/Watch", "/Wait", "/Subscribe", "/Ask"].iter().any(|s| path.ends_with(s))
}

/// An answer that was cut: a stream is opened again, of anything else nobody knows whether it was done.
fn cut(stream: bool) -> Status {
    match stream {
        true => fail("the hub went or came back: open it again", Why::Again(Again {})),
        false => fail("the hub went before it answered: it may have been done", Why::Unsure(Unsure {})),
    }
}

/// An answer's body that ends as `cut` says when the side changes, or when the hub's own breaks.
struct Sided {
    body: Body,
    stream: bool,
    changed: Pin<Box<dyn Future<Output = ()> + Send>>,
    over: bool,
}

impl http_body::Body for Sided {
    type Data = Bytes;
    type Error = Status;
    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Status>>> {
        if self.over {
            return Poll::Ready(None);
        }
        let gone = match Pin::new(&mut self.body).poll_frame(cx) {
            Poll::Ready(Some(Err(_))) => true,
            Poll::Ready(other) => return Poll::Ready(other),
            Poll::Pending => self.stream && self.changed.as_mut().poll(cx).is_ready(),
        };
        if !gone {
            return Poll::Pending;
        }
        self.over = true;
        let mut trailers = http::HeaderMap::new();
        cut(self.stream).add_header(&mut trailers)?;
        Poll::Ready(Some(Ok(Frame::trailers(trailers))))
    }
}

impl Router {
    async fn call(&self, mut req: http::Request<Body>) -> http::Response<Body> {
        let stream = streams(req.uri().path());
        let mut side = self.up.clone();
        let up = *side.borrow_and_update();
        let changed = Box::pin(async move {
            let _ = side.changed().await;
        });
        let answer = if up {
            self.carried.to_hub.fetch_add(1, Ordering::Relaxed);
            // One that brings a credential, an app's, keeps it; what only a node may say is not taken from a caller.
            req.headers_mut().entry(http::header::AUTHORIZATION).or_insert(self.bearer.clone());
            req.headers_mut().remove("saarthi-session");
            match self.hub.clone().oneshot(req).await {
                Ok(r) => r,
                Err(_) => cut(stream).into_http(),
            }
        } else {
            self.carried.to_node.fetch_add(1, Ordering::Relaxed);
            if req.headers().contains_key(http::header::AUTHORIZATION) {
                return Status::unauthenticated("the hub is away, and only it knows this credential").into_http();
            }
            self.node.clone().oneshot(req).await.unwrap()
        };
        answer.map(|body| Body::new(Sided { body, stream, changed, over: false }))
    }

    pub async fn serve(self, path: &Path) {
        let listener = saarthi_node::sockets::bind_private(path).unwrap();
        let this = Arc::new(self);
        while let Ok((stream, _)) = listener.accept().await {
            // SAFETY: getuid only reads.
            if stream.peer_cred().map(|c| c.uid()).ok() != Some(std::fs::metadata(path).map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap()) {
                this.carried.strangers.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let this = this.clone();
            tokio::spawn(async move {
                let answer = hyper::service::service_fn(move |req: http::Request<hyper::body::Incoming>| {
                    let this = this.clone();
                    async move { Ok::<_, std::convert::Infallible>(this.call(req.map(Body::new)).await) }
                });
                let io = hyper_util::rt::TokioIo::new(stream);
                let _ = hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new()).serve_connection(io, answer).await;
            });
        }
    }
}
