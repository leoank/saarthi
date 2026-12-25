//! A command on a node through the hub with no terminal (ADR-0084), end to end on loopback, as
//! `saarthi connect host command` and `saarthi cp` use it: stdin goes in byte for byte and
//! comes out of `cat` the same, at a speed a copy can use; stdout and stderr come apart; the
//! exit status comes back; a client going away kills the command.

mod common;

use std::time::{Duration, Instant};

use common::{HubProc, req, start_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::{ExecUp, ListNodesRequest};
use saarthi_proto::node::v2::{ExecIn, ExecOut};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

/// Runs `command`, sending `stdin` in 64 KB pieces then its end; stdout, stderr, the exit.
async fn run(
    c: &mut ControlServiceClient<tonic::transport::Channel>,
    node_id: &str,
    command: &str,
    stdin: Vec<u8>,
) -> (Vec<u8>, Vec<u8>, ExecOut) {
    let (up, up_rx) = mpsc::channel(8);
    up.send(ExecUp { node_id: node_id.into(), command: command.into(), r#in: None }).await.unwrap();
    let mut down = c.exec(req(ReceiverStream::new(up_rx))).await.unwrap().into_inner();
    let feed = up.clone();
    tokio::spawn(async move {
        for piece in stdin.chunks(64 * 1024) {
            let i = ExecIn { stdin: piece.to_vec(), eof: false };
            feed.send(ExecUp { r#in: Some(i), ..Default::default() }).await.unwrap();
        }
        feed.send(ExecUp { r#in: Some(ExecIn { eof: true, ..Default::default() }), ..Default::default() })
            .await
            .unwrap();
    });
    let (mut out, mut err) = (Vec::new(), Vec::new());
    loop {
        let m = tokio::time::timeout(Duration::from_secs(30), down.message())
            .await
            .expect("in time")
            .unwrap()
            .expect("an end");
        out.extend(&m.stdout);
        err.extend(&m.stderr);
        if m.exited {
            drop(up);
            return (out, err, m);
        }
    }
}

async fn node_id(c: &mut ControlServiceClient<tonic::transport::Channel>) -> String {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_runs_a_command_on_a_node_as_ssh_does() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;

    // stdout and stderr apart, and the exit status
    let (out, err, end) = run(&mut c, &node, "echo out; echo err >&2; exit 7", Vec::new()).await;
    assert_eq!((out.as_slice(), err.as_slice(), end.code, end.error.as_str()), (&b"out\n"[..], &b"err\n"[..], 7, ""));

    // every byte through cat and back, and how fast
    let payload: Vec<u8> = (0..8 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let started = Instant::now();
    let (out, _, end) = run(&mut c, &node, "cat", payload.clone()).await;
    let took = started.elapsed();
    assert_eq!(end.code, 0);
    assert!(out == payload, "{} bytes back of {}", out.len(), payload.len());
    eprintln!("8 MiB through cat and back in {took:?}: {:.1} MB/s each way", 8.0 * 1.048_576 / took.as_secs_f64());

    // a command that is not there
    let (_, err, end) = run(&mut c, &node, "no-such-command-here", Vec::new()).await;
    assert_eq!(end.code, 127);
    assert!(!err.is_empty());
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_going_away_kills_its_command() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    let (up, up_rx) = mpsc::channel(8);
    // what it started goes too: the sleep is a child of its own, and would outlast the test
    let command = "sleep 60 & echo $$ $!; wait".to_string();
    up.send(ExecUp { node_id: node, command, r#in: None }).await.unwrap();
    let mut down = c.exec(req(ReceiverStream::new(up_rx))).await.unwrap().into_inner();
    let first = down.message().await.unwrap().expect("output");
    let pids: Vec<i32> =
        String::from_utf8(first.stdout).unwrap().split_whitespace().map(|p| p.parse().unwrap()).collect();
    let running = || pids.iter().filter(|p| unsafe { libc::kill(**p, 0) } == 0).count();
    assert_eq!((pids.len(), running()), (2, 2));
    drop(up);
    drop(down);
    let gone = tokio::time::timeout(Duration::from_secs(10), async {
        while running() > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    assert!(gone.await.is_ok(), "the command outlived its client");
    hub.stop();
}

/// A client that reads slowly has all of it, and how it ended, however long ago that was.
#[tokio::test(flavor = "multi_thread")]
async fn a_commands_end_waits_for_a_slow_reader() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(30)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    // More than the hub and the client hold between them: the end is still at the node.
    let size = 5 << 20;
    let (up, up_rx) = mpsc::channel(8);
    let command = format!("head -c {size} /dev/zero; exit 7");
    up.send(ExecUp { node_id: node, command, r#in: None }).await.unwrap();
    let mut down = c.exec(req(ReceiverStream::new(up_rx))).await.unwrap().into_inner();
    let (mut got, mut code) = (0, None);
    while let Some(m) = down.message().await.unwrap() {
        if got == 0 {
            tokio::time::sleep(Duration::from_secs(7)).await;
        }
        got += m.stdout.len();
        code = m.exited.then_some(m.code).or(code);
    }
    assert_eq!((got, code), (size, Some(7)));
    hub.stop();
}

/// A command whose end nobody heard is told of so: the stream's end is not the command's.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_whose_end_is_lost_may_have_run() {
    use saarthi_proto::control::v2::{ExecDown, exec_down, failure::Why};
    use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
    use saarthi_proto::node::v2::{NodeMessage, Register, TunnelUp, hub_message, node_message, tunnel_up};
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let of_node = |r: &mut tonic::metadata::MetadataMap| r.insert("authorization", "Bearer t-node".parse().unwrap());
    let mut n = NodeServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let (tx, rx) = mpsc::channel(8);
    let register = Register { name: "test-node".into(), terminal: true, ..Default::default() };
    tx.send(NodeMessage { body: Some(node_message::Body::Register(register)) }).await.unwrap();
    let mut link = tonic::Request::new(ReceiverStream::new(rx));
    of_node(link.metadata_mut());
    let mut link = n.link(link).await.unwrap().into_inner();
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node = node_id(&mut c).await;
    let (up, up_rx) = mpsc::channel(8);
    up.send(ExecUp { node_id: node, command: "make".into(), r#in: None }).await.unwrap();
    let mut down = c.exec(req(ReceiverStream::new(up_rx))).await.unwrap().into_inner();
    let open = loop {
        if let Some(hub_message::Body::OpenTunnel(o)) = link.message().await.unwrap().unwrap().body {
            break o;
        }
    };
    let (to_hub, rx) = mpsc::channel(8);
    let on = ExecDown { body: Some(exec_down::Body::Stdout(b"on".to_vec())) };
    for body in [tunnel_up::Body::Id(open.id), tunnel_up::Body::Exec(on)] {
        to_hub.send(TunnelUp { body: Some(body) }).await.unwrap();
    }
    let mut tunnel = tonic::Request::new(ReceiverStream::new(rx));
    of_node(tunnel.metadata_mut());
    let _tunnel = n.tunnel(tunnel).await.unwrap();
    assert_eq!(down.message().await.unwrap().unwrap().stdout, b"on");
    drop(to_hub);
    let lost = down.message().await.expect_err("it is no end");
    assert!(matches!(saarthi_proto::failure::why(&lost), Some(Why::Unsure(_))), "{lost:?}");
    hub.stop();
}
