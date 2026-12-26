//! The core against a real hub and node on loopback, as the app uses it: connect, list,
//! follow a held request, answer it, read a session's conversation, go on over a hub that went and
//! came back, and see a refused command's reason.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_core::opened::{OpenedListener, OpenedSession, SentPrompt};
use saarthi_core::{Change, CoreError, Hub, HubState, StateListener};
use saarthi_hub::tokens::Tokens;
use saarthi_node::outbox::Outbox;
use saarthi_node::pending::Pending;
use saarthi_node::sessions::Sessions;
use saarthi_node::wrapper::Wrappers;

#[derive(Default)]
struct Changes(Mutex<Vec<Change>>);
impl StateListener for Changes {
    fn on_change(&self, change: Change) {
        self.0.lock().unwrap().push(change);
    }
}
impl Changes {
    async fn next<T>(&self, what: &str, is: impl Fn(&Change) -> Option<T>) -> T {
        until(what, || self.0.lock().unwrap().iter().find_map(&is)).await
    }
}

/// Counts an open session's changes (ADR-0083).
#[derive(Default)]
struct Opened(Mutex<u32>);
impl OpenedListener for Opened {
    fn on_changed(&self) {
        *self.0.lock().unwrap() += 1;
    }
    fn on_usage(&self, _totals: Vec<saarthi_core::ModelTotals>) {}
    fn on_context(&self, _context: saarthi_core::ContextUsage) {}
    fn on_queue(&self, _queued: Vec<saarthi_core::QueuedPrompt>) {}
    fn on_model(&self, _model: saarthi_core::ModelInUse) {}
    fn on_error(&self, message: String) {
        panic!("stream ended: {message}");
    }
}

/// A way to the hub that can be cut.
async fn way(to: std::net::SocketAddr) -> (std::net::SocketAddr, tokio::sync::watch::Sender<bool>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let (open, is) = tokio::sync::watch::channel(true);
    tokio::spawn(async move {
        while let Ok((mut from, _)) = l.accept().await {
            let mut is = is.clone();
            if !*is.borrow() {
                continue;
            }
            tokio::spawn(async move {
                let mut on = tokio::net::TcpStream::connect(to).await.unwrap();
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut from, &mut on) => {}
                    _ = is.wait_for(|open| !open) => {}
                }
            });
        }
    });
    (addr, open)
}

async fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(v) = f() {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never {what}");
}

/// A POST to the node's hook endpoint, as Claude Code makes it; returns the response body.
async fn post_hook(addr: std::net::SocketAddr, body: String) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "POST /hook HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut reply = String::new();
    s.read_to_string(&mut reply).await.unwrap();
    reply.split("\r\n\r\n").nth(1).unwrap_or_default().to_string()
}

/// Says a line of session s1, as the node's tailer does.
async fn say_line(outbox: &Outbox, raw: String) {
    use saarthi_harness::{Harness, claude::Claude, wire};
    let records = Claude.records().unwrap();
    let line = records.read(&raw, true).unwrap();
    let facts = wire::of_record(&line, &records.facts(&line, &mut Default::default()));
    outbox.record("s1", saarthi_node::transcript::line_record(&line), facts, 1, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_core_lists_watches_answers_and_streams() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let tokens = |text| Tokens::parse(text).unwrap();
    let cfg =
        saarthi_hub::config::Config::new(dir.path().join("hub.db"), tokens("mac t-node"), tokens("phone t-phone"));
    let hub = saarthi_hub::node_service::Hub::build(cfg).await.unwrap();
    tokio::spawn(saarthi_hub::serve(listener, hub));

    let (outbox, rx) = Outbox::new(256);
    outbox.ids().bind("s1", "s1");
    let sessions = Arc::new(Sessions::new(dir.path().into(), outbox.clone(), Duration::from_millis(20), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let hub_client = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let wrappers = Wrappers::new(sessions.clone(), pending.clone(), Some(hub_client.clone()));
    let cfg = saarthi_node::link::Config {
        hub: hub_client.clone(),
        name: "mac".into(),
        buffer_cap: 1000,
        unacked: None,
        asked: None,
        terminal: None,
        shells: Default::default(),
    };
    let spawner = saarthi_node::spawner::Spawner::new(
        "no claude here".into(),
        "/bin/sh".into(),
        &[],
        None,
        Default::default(),
        sessions.clone(),
        Some(hub_client),
    );
    let parts = saarthi_node::link::Parts {
        sessions: sessions.clone(),
        pending: pending.clone(),
        wrappers,
        spawner,
        keep_awake: Default::default(),
        services: Default::default(),
        queue: saarthi_node::queue::Queue::new(sessions.clone()),
        uploads: std::env::temp_dir().join("saarthi-test-uploads"),
    };
    tokio::spawn(saarthi_node::link::run(cfg, rx, parts));
    let hooks_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hooks = hooks_listener.local_addr().unwrap();
    let hold = saarthi_node::hooks::Hold {
        pending: pending.clone(),
        duration: Duration::from_secs(30),
        wrapped_duration: Duration::from_secs(30),
        upload_roots: Vec::new(),
    };
    let app = saarthi_node::hooks::router(outbox.clone(), sessions.clone(), Some(hold));
    tokio::spawn(async move { axum::serve(hooks_listener, app).await });

    // A wrong token fails at connect.
    let wrong = Hub::connect(format!("http://{addr}"), "nope".into()).await;
    assert!(matches!(wrong, Err(CoreError::Hub { .. })));
    let (addr, open_way) = way(addr).await;
    let core = Hub::connect(format!("http://{addr}"), "t-phone".into()).await.unwrap();

    // Everything there is, and then what changes.
    let changes = Arc::new(Changes::default());
    let state = HubState::follow(core.clone(), changes.clone()).await;
    state.ready().await.unwrap();
    let node_id = changes
        .next("the machine", |c| match c {
            Change::Node { node } if node.connected && node.name == "mac" => Some(node.id.clone()),
            _ => None,
        })
        .await;
    state.load_accounts().await.unwrap();
    changes
        .next("the accounts", |c| matches!(c, Change::Accounts { accounts } if accounts.is_empty()).then_some(()))
        .await;

    // A question arrives, with its questions parsed, and is answered.
    let question = serde_json::json!({"hook_event_name": "PermissionRequest", "session_id": "s1",
        "cwd": "/w", "tool_name": "AskUserQuestion", "tool_input": {"questions": [
            {"question": "Which db?", "header": "DB", "multiSelect": false,
             "options": [{"label": "sqlite", "description": "One file"}, {"label": "postgres"}]}]}});
    let hook = tokio::spawn(post_hook(hooks, question.to_string()));
    let held = changes
        .next("the question", |c| match c {
            Change::PendingOpened { pending } => Some(pending.clone()),
            _ => None,
        })
        .await;
    assert_eq!((held.summary.as_str(), held.question, &held.node_id), ("Which db?", true, &node_id));
    assert_eq!(held.questions[0].options, ["sqlite", "postgres"]);
    assert_eq!(held.questions[0].descriptions, ["One file", ""]);
    let sessions = core.sessions().await.unwrap();
    assert!(sessions[0].busy, "it waits in the middle of a turn");
    assert_eq!(core.pending(&sessions).await.unwrap(), std::slice::from_ref(&held));
    let answers = [("Which db?".to_string(), vec!["sqlite".to_string()])].into();
    core.answer(held.id.clone(), answers).await.unwrap();
    let reply: serde_json::Value = serde_json::from_str(&hook.await.unwrap()).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]["Which db?"], "sqlite");
    changes
        .next("its end", |c| matches!(c, Change::PendingClosed { pending_id } if *pending_id == held.id).then_some(()))
        .await;

    // A draft is told of with its machine.
    core.set_draft("s1".into(), "later".into()).await.unwrap();
    let typed = changes
        .next("the draft", |c| match c {
            Change::Draft { draft } => Some(draft.clone()),
            _ => None,
        })
        .await;
    assert_eq!((typed.text.as_str(), &typed.node_id, typed.by.as_str()), ("later", &node_id, "client:phone"));

    // The conversation: a transcript line stored before the stream, and one after.
    let line = |text: &str| {
        serde_json::json!({"type": "user", "uuid": text, "message": {"role": "user", "content": text}}).to_string()
    };
    say_line(&outbox, line("first")).await;
    say_line(&outbox, line("second")).await;

    // An open session, as the app and the terminal hold one (ADR-0083): a first open shows
    // the stored lines in one piece once the stream is quiet, a prompt sent from here is
    // delivered by its echo, and a reopen from the cache streams only what came after.
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("s1.json").to_string_lossy().to_string();
    let open = OpenedSession::new("s1".into(), false, Some(cache.clone()));
    let heard = Arc::new(Opened::default());
    open.start(core.clone(), heard.clone()).await;
    until("the listener told", || (*heard.0.lock().unwrap() > 0).then_some(())).await;
    // On a busy machine the stream's first event may come after it was taken for quiet.
    until("the stored lines", || (open.apply() == 2).then_some(())).await;
    open.expect(SentPrompt { text: "third".into(), time_ms: 0, note: None, photos: 0 });
    say_line(&outbox, line("third")).await;
    until("the echo", || (open.apply() == 3).then_some(())).await;
    assert!(open.sending().is_empty());
    assert_eq!(open.delivered(), ["third"]);
    open.stop();
    open.save().unwrap();
    say_line(&outbox, line("fourth")).await;
    let again = OpenedSession::new("s1".into(), false, Some(cache));
    assert_eq!(again.view().len(), 3, "the cache");
    again.start(core.clone(), Arc::new(Opened::default())).await;
    until("only the new line", || (again.apply() == 4).then_some(())).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(again.apply(), 4);
    let texts: Vec<String> = again.view().rows(0, 9).into_iter().map(|r| r.item.text).collect();
    assert_eq!(texts, ["first", "second", "third", "fourth"]);

    // The link goes, and what is said meanwhile comes with it when it is back, once.
    changes.0.lock().unwrap().clear();
    open_way.send_replace(false);
    changes.next("that it went", |c| matches!(c, Change::Away { .. }).then_some(())).await;
    say_line(&outbox, line("fifth")).await;
    open_way.send_replace(true);
    state.look_again();
    changes.next("that it is back", |c| matches!(c, Change::Ready).then_some(())).await;
    until("what was missed", || (again.apply() == 5).then_some(())).await;
    say_line(&outbox, line("sixth")).await;
    until("what comes", || (again.apply() == 6).then_some(())).await;

    // A long one opens with its end, and has the page before it when it is asked for.
    for n in 0..300 {
        say_line(&outbox, line(&format!("line {n}"))).await;
    }
    until("them all", || (again.apply() == 306).then_some(())).await;
    let long = OpenedSession::new("s1".into(), false, None);
    long.start(core.clone(), Arc::new(Opened::default())).await;
    until("its end", || (long.apply() == 300).then_some(())).await;
    assert!(long.older_more() && long.load_older(core.clone()).await.unwrap());
    assert_eq!((long.apply(), long.older_more()), (306, false));
    assert_eq!(long.view().rows(0, 1)[0].item.text, "first");

    // A command the node refuses comes back with its reason.
    let refused = core.interrupt("s1".into()).await;
    match refused {
        Err(CoreError::Hub { reason }) => assert!(reason.contains("wrapper"), "{reason}"),
        other => panic!("{other:?}"),
    }
}
