//! A prompt sent to a hub that refuses it, answers late or goes away before it answers (ADR-0089).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use saarthi_core::Hub as Core;
use saarthi_proto::control::v2::{HelloRequest, HelloResponse, SendRequest, SendResponse};
use tokio::sync::{mpsc, watch};
use tonic::codegen::{BoxFuture, http};
use tonic::{Request, Response, Status};

use super::actions::{arrived, send, went};
use super::loads::Loaded;
use super::state::{Key, State};
use super::watch::Open;

/// How the hub does with a prompt.
#[derive(Clone, Copy)]
enum Hub {
    Refuses,
    Late,
    Dies,
}

#[derive(Clone)]
struct Stub(Hub, Came);

/// The ids that the prompts it was sent went by.
type Came = watch::Sender<Vec<String>>;

impl tower::Service<http::Request<tonic::body::Body>> for Stub {
    type Response = http::Response<tonic::body::Body>;
    type Error = std::convert::Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: http::Request<tonic::body::Body>) -> Self::Future {
        let Stub(how, came) = self.clone();
        if req.uri().path().ends_with("/Hello") {
            let hello = tower::service_fn(async |_: Request<HelloRequest>| Ok(Response::new(HelloResponse::default())));
            let codec = tonic_prost::ProstCodec::<HelloResponse, HelloRequest>::default();
            return Box::pin(async move { Ok(tonic::server::Grpc::new(codec).unary(hello, req).await) });
        }
        let answer = tower::service_fn(move |r: Request<SendRequest>| {
            let came = came.clone();
            async move {
                came.send_modify(|all| all.push(r.into_inner().request_id));
                match how {
                    Hub::Refuses => Err(Status::failed_precondition("it waits for an answer")),
                    Hub::Late => {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        Ok(SendResponse::default())
                    }
                    Hub::Dies => std::future::pending::<Result<_, Status>>().await,
                }
                .map(Response::new)
            }
        });
        let codec = tonic_prost::ProstCodec::<SendResponse, SendRequest>::default();
        Box::pin(async move { Ok(tonic::server::Grpc::new(codec).unary(answer, req).await) })
    }
}

struct Try {
    state: State,
    client: Arc<Core>,
    /// How what was sent went.
    answers: (mpsc::UnboundedSender<Loaded>, mpsc::UnboundedReceiver<Loaded>),
    hub: Option<tokio::runtime::Runtime>,
    at: SocketAddr,
    came: Came,
}

/// A hub on a runtime of its own, so that it can go away with its connections, and where it is.
async fn serve(at: SocketAddr, stub: Stub) -> (tokio::runtime::Runtime, SocketAddr) {
    let hub = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let (is_tx, is) = tokio::sync::oneshot::channel();
    hub.spawn(async move {
        let l = tokio::net::TcpListener::bind(at).await.unwrap();
        is_tx.send(l.local_addr().unwrap()).unwrap();
        let conns = tokio_stream::wrappers::TcpListenerStream::new(l);
        tonic::transport::Server::builder().serve_with_incoming(stub, conns).await.unwrap();
    });
    (hub, is.await.unwrap())
}

/// A session open at a hub that does so with a prompt.
async fn open(how: Hub) -> Try {
    let came = Came::default();
    let (hub, at) = serve("127.0.0.1:0".parse().unwrap(), Stub(how, came.clone())).await;
    let address = format!("http://{at}");
    let client = crate::route::Route { address, via: crate::route::Via::Direct }.core_hub("t".into()).await.unwrap();
    let mut state = State::new("h");
    let session = saarthi_core::SessionInfo { node_id: "a".into(), id: "s1".into(), ..Default::default() };
    state.apply(saarthi_core::Change::Session { session });
    state.open("a", "s1", 1);
    Try { state, client, answers: mpsc::unbounded_channel(), hub: Some(hub), at, came }
}

impl Drop for Try {
    fn drop(&mut self) {
        self.hub_goes();
    }
}

impl Try {
    /// Sends `text`, and types `since` once the hub has it.
    async fn sends(&mut self, text: &str, since: &str) {
        self.state.paste(text);
        let before = self.came.borrow().len();
        let a = self.state.key(Key::Enter).unwrap();
        send(&self.client, &mut self.state, a, &self.answers.0);
        assert_eq!(self.state.boxed().text, "", "free at once");
        self.came.subscribe().wait_for(|came| came.len() > before).await.unwrap();
        self.state.paste(since);
    }

    fn hub_goes(&mut self) {
        if let Some(hub) = self.hub.take() {
            hub.shutdown_background();
        }
    }

    async fn answered(&mut self) {
        let Some(Loaded::Went { action, got, .. }) = self.answers.1.recv().await else { panic!() };
        went(&Open::default(), &mut self.state, action, got);
    }
}

#[tokio::test]
async fn a_prompt_that_is_refused_stands_in_the_box_again() {
    let mut t = open(Hub::Refuses).await;
    t.sends("fix it", "and test").await;
    t.answered().await;
    let b = t.state.boxed();
    assert_eq!((b.text.as_str(), b.why.as_deref()), ("fix it\nand test", Some("it waits for an answer")));
}

#[tokio::test]
async fn a_prompt_that_is_answered_late_leaves_what_was_typed_since() {
    let mut t = open(Hub::Late).await;
    t.sends("fix it", "and test").await;
    assert_eq!(t.state.key(Key::Enter), None, "the last is on its way");
    t.answered().await;
    assert_eq!((t.state.boxed().text.as_str(), t.state.boxed().why), ("and test", None));
}

#[tokio::test]
async fn a_prompt_whose_answer_was_lost_with_the_hub_goes_again_as_the_same_when_that_is_back() {
    let mut t = open(Hub::Dies).await;
    t.sends("fix it", "").await;
    t.hub_goes();
    // Its port is free once its runtime is down.
    tokio::time::sleep(Duration::from_millis(200)).await;
    t.hub = Some(serve(t.at, Stub(Hub::Late, t.came.clone())).await.0);
    t.answered().await;
    let came = t.came.borrow().clone();
    assert!(came.len() == 2 && came[0] == came[1], "{came:?}");
    assert_eq!((t.state.boxed().text.as_str(), t.state.boxed().why), ("", None));
}

#[tokio::test]
async fn a_prompt_of_which_nobody_said_anything_stands_in_the_box_until_the_session_shows_it() {
    let mut t = open(Hub::Dies).await;
    t.state.paste("fix it");
    let a = t.state.key(Key::Enter).unwrap();
    went(&Open::default(), &mut t.state, a, Err(super::actions::NO_ANSWER.into()));
    let b = t.state.boxed();
    assert_eq!(b.text, "fix it");
    assert!(b.why.unwrap().contains("may have arrived"));

    let o = saarthi_core::opened::OpenedSession::new("s1".into(), false, None);
    let said = |id: &str, time_ms, text: &str| saarthi_core::Item {
        id: id.into(),
        seq: id.parse().unwrap(),
        time_ms,
        role: saarthi_core::Role::User,
        text: text.into(),
        ..Default::default()
    };
    let now = saarthi_node::outbox::now_ms();
    o.view().push(vec![said("1", now - 60_000, "fix it")]);
    arrived(&o, &mut t.state);
    assert_eq!(t.state.boxed().text, "fix it", "one of before");
    o.view().push(vec![said("2", now, "fix it")]);
    arrived(&o, &mut t.state);
    assert_eq!((t.state.boxed().text.as_str(), t.state.boxed().why), ("", None));
}
