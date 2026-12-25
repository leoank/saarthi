//! A prompt sent to a hub that refuses it, answers late or goes away before it answers (ADR-0089).

use std::sync::Arc;
use std::time::Duration;

use saarthi_proto::control::v1::*;
use tokio::sync::{Notify, mpsc};
use tonic::codegen::{BoxFuture, http};
use tonic::{Request, Response, Status};

use super::actions::{arrived, send, went};
use super::loads::Loaded;
use super::state::{Key, State};
use super::watch::Open;
use crate::ctl::Client;

/// How the hub does with a prompt.
#[derive(Clone, Copy)]
enum Hub {
    Refuses,
    Late,
    Dies,
}

#[derive(Clone)]
struct Stub(Hub, Arc<Notify>);

impl tower::Service<http::Request<tonic::body::Body>> for Stub {
    type Response = http::Response<tonic::body::Body>;
    type Error = std::convert::Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, _: &mut std::task::Context<'_>) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: http::Request<tonic::body::Body>) -> Self::Future {
        let Stub(how, came) = self.clone();
        let answer = tower::service_fn(move |_: Request<PromptRequest>| {
            let came = came.clone();
            async move {
                came.notify_one();
                match how {
                    Hub::Refuses => {
                        Ok(CommandResponse { error: "it waits for an answer".into(), ..Default::default() })
                    }
                    Hub::Late => {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        Ok(CommandResponse { ok: true, ..Default::default() })
                    }
                    Hub::Dies => std::future::pending::<Result<_, Status>>().await,
                }
                .map(Response::new)
            }
        });
        let codec = tonic_prost::ProstCodec::<CommandResponse, PromptRequest>::default();
        Box::pin(async move { Ok(tonic::server::Grpc::new(codec).unary(answer, req).await) })
    }
}

struct Try {
    state: State,
    client: Client,
    /// How what was sent went.
    answers: (mpsc::UnboundedSender<Loaded>, mpsc::UnboundedReceiver<Loaded>),
    hub: Option<tokio::runtime::Runtime>,
    came: Arc<Notify>,
}

/// A session open at a hub that does so with a prompt.
async fn open(how: Hub) -> Try {
    let came = Arc::new(Notify::new());
    // On a runtime of its own, so that it can go away with its connections.
    let hub = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let (at_tx, at) = tokio::sync::oneshot::channel();
    let stub = Stub(how, came.clone());
    hub.spawn(async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        at_tx.send(l.local_addr().unwrap()).unwrap();
        let conns = tokio_stream::wrappers::TcpListenerStream::new(l);
        tonic::transport::Server::builder().serve_with_incoming(stub, conns).await.unwrap();
    });
    let address = format!("http://{}", at.await.unwrap());
    let client = crate::route::Route { address, via: crate::route::Via::Direct }.client("t").await.unwrap();
    let mut state = State::new("h");
    let live = saarthi_proto::event::v1::Session { node_id: "a".into(), id: "s1".into(), ..Default::default() };
    state.sessions.insert(("a".into(), "s1".into()), live);
    state.open("a", "s1", 1);
    Try { state, client, answers: mpsc::unbounded_channel(), hub: Some(hub), came }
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
        let a = self.state.key(Key::Enter).unwrap();
        send(&self.client, &mut self.state, a, &self.answers.0);
        assert_eq!(self.state.boxed().text, "", "free at once");
        self.came.notified().await;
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
async fn a_prompt_whose_answer_is_lost_stands_in_the_box_until_the_session_shows_it() {
    let mut t = open(Hub::Dies).await;
    t.sends("fix it", "").await;
    t.hub_goes();
    tokio::time::timeout(Duration::from_secs(10), t.answered()).await.expect("said once the link is gone");
    let b = t.state.boxed();
    assert_eq!(b.text, "fix it");
    assert!(b.why.unwrap().contains("may have arrived"));

    let o = saarthi_core::opened::OpenedSession::new("a".into(), "s1".into(), false, None);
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
