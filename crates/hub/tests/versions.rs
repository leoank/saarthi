//! Releases that are not of one age: the record a later hub wrote is refused by an earlier one in words that say what
//! to do, a later migration keeps what is there, and a node and a hub of which one is newer talk to each other,
//! whatever the other says that they do not know yet.

mod common;

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use common::{HubProc, app, start_node, until};
use saarthi_hub::db::Db;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{Event, Fact, Item, Role, fact};
use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::node_service_server::{NodeService, NodeServiceServer};
use saarthi_proto::node::v2::{self as node, hub_message, node_message};
use tokio::sync::{Mutex, mpsc};
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status, Streaming};

/// The first migration of the record, by which every hub since 0.30.0 made it: a change to it after that release would
/// be refused by every hub there is. Until 0.30.0 is out this goes with it; from then on what changes is a file more.
const FIRST: &str = "21f60aa354cd46eb";

#[tokio::test]
async fn a_later_migration_keeps_what_is_there_and_an_earlier_hub_says_what_to_do() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let db = Db::open(&path).await.unwrap();
    let (node, _) = db.register_node("mac", "0.30.0", 1).await.unwrap();
    let s = Session { id: "s_1".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
    db.store_session(&node, &s).await.unwrap();
    db.close().await;

    // As a hub of the release after would have it: today's migrations and one more.
    let later = dir.path().join("migrations");
    std::fs::create_dir(&later).unwrap();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations")).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), later.join(file.file_name())).unwrap();
    }
    let more = "ALTER TABLE sessions ADD COLUMN spent INTEGER NOT NULL DEFAULT 0;
                CREATE TABLE of_later (id TEXT PRIMARY KEY, account TEXT NOT NULL);";
    std::fs::write(later.join("9999_more.sql"), more).unwrap();
    let migrator = sqlx::migrate::Migrator::new(later).await.unwrap();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display())).await.unwrap();
    migrator.run(&pool).await.unwrap();
    let kept: (String, i64) = sqlx::query_as("SELECT id, spent FROM sessions").fetch_one(&pool).await.unwrap();
    assert_eq!(kept, ("s_1".into(), 0));
    pool.close().await;

    let why = format!("{:#}", Db::open(&path).await.err().expect("a record of a newer hub"));
    assert!(why.contains("a newer hub") && why.contains("hub.db"), "{why}");
}

#[test]
fn the_first_migration_is_as_it_was_released() {
    use sha2::{Digest, Sha256};
    let is: String = Sha256::digest(include_str!("../migrations/0001_record.sql"))
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(is, FIRST, "see FIRST");
}

/// What a newer node says that this hub does not know is passed over, and the rest is taken.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_node_is_understood_as_far_as_the_hub_goes() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let mut link = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (tx, rx) = mpsc::channel(8);
    let say = async |body| tx.send(node::NodeMessage { body }).await.unwrap();
    let s = Session {
        id: "s_1".into(),
        harness: "claude-code".into(),
        harness_session: "own".into(),
        started_ms: 1,
        ..Default::default()
    };
    let register = node::Register { version: "0.31.0".into(), sessions: vec![s], ..Default::default() };
    say(Some(node_message::Body::Register(register))).await;
    let mut request = Request::new(ReceiverStream::new(rx));
    request.metadata_mut().insert("authorization", "Bearer t-node".parse().unwrap());
    let mut from_hub = link.link(request).await.unwrap().into_inner();
    let Some(hub_message::Body::Registered(r)) = from_hub.next().await.unwrap().unwrap().body else {
        panic!("not registered")
    };
    assert_eq!(r.version, env!("CARGO_PKG_VERSION"));
    // A message, and a fact, of kinds that came after this hub.
    say(None).await;
    let item = Item { id: "i".into(), role: Role::Assistant.into(), text: "Here.".into(), ..Default::default() };
    let facts = vec![Fact { body: None }, Fact { body: Some(fact::Body::Item(item)) }];
    let event = Event { session: "s_1".into(), time_ms: 5, facts, ..Default::default() };
    say(Some(node_message::Body::Event(node::Arrival { seq: 1, event: Some(event), ..Default::default() }))).await;
    let Some(hub_message::Body::Ack(ack)) = from_hub.next().await.unwrap().unwrap().body else { panic!("no ack") };
    assert_eq!(ack.seq, 1);
    until(&app(&addr).session("s_1"), |s| s.last_reply == "Here.").await;
    hub.stop();
}

type Out<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

/// A hub of a later release, which says two things that no node knows yet, and keeps what it is answered.
#[derive(Clone)]
struct Newer(mpsc::Sender<node::CommandResult>, Arc<Mutex<u32>>);

#[tonic::async_trait]
impl NodeService for Newer {
    type LinkStream = Out<node::HubMessage>;
    type ClaudeApiStream = Out<node::ClaudeApiResponse>;
    type TunnelStream = Out<node::TunnelDown>;
    type SessionTranscriptStream = Out<node::SessionTranscriptPart>;

    async fn link(&self, request: Request<Streaming<node::NodeMessage>>) -> Result<Response<Self::LinkStream>, Status> {
        *self.1.lock().await += 1;
        let mut from_node = request.into_inner();
        let (tx, rx) = mpsc::channel(8);
        let answers = self.0.clone();
        tokio::spawn(async move {
            let registered = node::Registered { node_id: "n".into(), version: "0.31.0".into(), ..Default::default() };
            let command = node::Command { id: "c".into(), session_id: "s".into(), action: None, ..Default::default() };
            for body in
                [Some(hub_message::Body::Registered(registered)), None, Some(hub_message::Body::Command(command))]
            {
                tx.send(Ok(node::HubMessage { body })).await.unwrap();
            }
            while let Some(Ok(m)) = from_node.next().await {
                if let Some(node_message::Body::CommandResult(r)) = m.body {
                    answers.send(r).await.unwrap();
                }
            }
        });
        Ok(Response::new(Box::pin(ReceiverStream::new(rx))))
    }

    async fn account(&self, _: Request<node::AccountRequest>) -> Result<Response<node::AccountReply>, Status> {
        Err(Status::unimplemented(""))
    }
    async fn claude_api(
        &self,
        _: Request<Streaming<node::ClaudeApiRequest>>,
    ) -> Result<Response<Self::ClaudeApiStream>, Status> {
        Err(Status::unimplemented(""))
    }
    async fn tunnel(&self, _: Request<Streaming<node::TunnelUp>>) -> Result<Response<Self::TunnelStream>, Status> {
        Err(Status::unimplemented(""))
    }
    async fn session_transcript(
        &self,
        _: Request<node::SessionTranscriptRequest>,
    ) -> Result<Response<Self::SessionTranscriptStream>, Status> {
        Err(Status::unimplemented(""))
    }
}

/// What a newer hub says that a node does not know is no end of the link, and what it asks is refused as something this
/// node cannot, with who is to be upgraded.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_hub_is_answered_by_a_node_that_does_not_know_what_it_asks() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut answers) = mpsc::channel(8);
    let hub = Newer(tx, Default::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let serve = tonic::transport::Server::builder().add_service(NodeServiceServer::new(hub.clone()));
    tokio::spawn(serve.serve_with_incoming(TcpListenerStream::new(listener)));
    let _node = start_node(&addr, "t-node", dir.path(), Duration::from_secs(1)).await;
    let answer = tokio::time::timeout(Duration::from_secs(20), answers.recv()).await.expect("an answer").unwrap();
    assert!(!answer.ok && answer.error.contains("upgrade saarthi-node"), "{}", answer.error);
    assert!(matches!(answer.failure.unwrap().why, Some(Why::Unsupported(_))));
    assert_eq!(*hub.1.lock().await, 1, "it linked once and stayed");
}
