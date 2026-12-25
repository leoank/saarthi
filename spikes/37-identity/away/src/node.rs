//! A node of `saarthi-node`'s own parts, put together as the hub's tests do it, but that what it says to the hub is
//! read on its way: the second reader that ADR-0103 asks of the outbox.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_node::control::Controls;
use saarthi_node::{hooks, hub_client::HubClient, link, outbox::Outbox, pending::Pending, sessions::Sessions, spawner::Spawner};
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::Event;
use saarthi_proto::node::v2::{Arrival, NodeMessage, node_message::Body};
use tokio::sync::{broadcast, mpsc};

pub struct Node {
    pub outbox: Outbox,
    pub sessions: Arc<Sessions>,
    pub pending: Arc<Pending>,
    pub spawner: Arc<Spawner>,
    pub controls: Controls,
    /// Every event it said of a session, by the id that everybody calls it, with its number on the link.
    pub journal: Mutex<HashMap<String, Vec<(u64, Event)>>>,
    /// Each session as it was last said.
    pub last: Mutex<HashMap<String, Session>>,
    pub said: broadcast::Sender<()>,
}

pub async fn start(hub: &str, token: &str, config: &Path, claude: &str, root: &Path, state: &Path) -> Arc<Node> {
    let (outbox, mut rx) = Outbox::new(1024);
    outbox.remember_in(state.join("transcripts-acked.json"));
    let sessions = Arc::new(Sessions::new(config.into(), outbox.clone(), Duration::from_millis(50), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let hub = HubClient::new(link::HubAddr::direct(hub), token.into());
    let wrappers = saarthi_node::wrapper::Wrappers::new(sessions.clone(), pending.clone(), Some(hub.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let block = hooks::settings(listener.local_addr().unwrap(), 600);
    let roots = [root.to_path_buf()];
    let spawner = Spawner::new(claude.into(), "/bin/sh".into(), &roots, Some(block), Default::default(), sessions.clone(), Some(hub.clone()));
    let cfg = link::Config {
        hub,
        name: "machine".into(),
        buffer_cap: 100_000,
        unacked: Some(state.join("unacked")),
        terminal: None,
        shells: state.join("shells.sock"),
    };
    let parts = link::Parts {
        sessions: sessions.clone(),
        pending: pending.clone(),
        wrappers: wrappers.clone(),
        spawner: spawner.clone(),
        keep_awake: Default::default(),
        services: Default::default(),
        queue: saarthi_node::queue::Queue::new(sessions.clone()),
        uploads: state.join("uploads"),
    };
    let controls = Controls { sessions: sessions.clone(), spawner: spawner.clone(), wrappers };
    let node = Arc::new(Node {
        outbox: outbox.clone(),
        sessions: sessions.clone(),
        pending: pending.clone(),
        spawner,
        controls,
        journal: Default::default(),
        last: Default::default(),
        said: broadcast::channel(1024).0,
    });
    // The tee: noted, then on to the link as it was.
    let (tx, to_link) = mpsc::channel::<NodeMessage>(1024);
    let noting = node.clone();
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            noting.note(&msg);
            if tx.send(msg).await.is_err() {
                return;
            }
        }
    });
    link::run_queue(&parts);
    tokio::spawn(link::run(cfg, to_link, parts));
    let hold = hooks::Hold {
        pending,
        duration: Duration::from_secs(300),
        wrapped_duration: Duration::from_secs(300),
        upload_roots: Vec::new(),
    };
    let app = hooks::router(outbox, sessions, Some(hold));
    tokio::spawn(async move { axum::serve(listener, app).await });
    node
}

impl Node {
    fn note(&self, msg: &NodeMessage) {
        let ids = self.outbox.ids();
        match &msg.body {
            Some(Body::Event(Arrival { event: Some(e), seq, .. })) => {
                let id = ids.id(&e.session);
                let event = Event { session: id.clone(), ..e.clone() };
                self.journal.lock().unwrap().entry(id).or_default().push((*seq, event));
            }
            Some(Body::Session(s)) => {
                let id = ids.id(&s.harness_session);
                self.last.lock().unwrap().insert(id.clone(), Session { id, ..s.clone() });
            }
            _ => {}
        }
        let _ = self.said.send(());
    }

    pub fn events(&self, id: &str) -> Vec<Event> {
        self.journal.lock().unwrap().get(id).map(|l| l.iter().map(|(_, e)| e.clone()).collect()).unwrap_or_default()
    }
}
