//! What a web page posts to the node's hook port comes to nothing (ADR-0115); what a program of its user's does is heard. That another
//! user of the machine is refused too is tried where there is one, in `nix/boxes.nix`.

mod common;

use common::Fleet;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The status and the body of what is answered to `body` with these headers beside.
async fn post(at: std::net::SocketAddr, headers: &str, body: Value) -> (String, String) {
    let body = body.to_string();
    let mut s = tokio::net::TcpStream::connect(at).await.unwrap();
    let head = format!(
        "POST /hook HTTP/1.1\r\nHost: {at}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n",
        body.len()
    );
    s.write_all((head + &body).as_bytes()).await.unwrap();
    let mut said = String::new();
    s.read_to_string(&mut said).await.unwrap();
    let (head, body) = said.split_once("\r\n\r\n").unwrap();
    (head.split(' ').nth(1).unwrap().to_string(), body.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_page_is_not_heard_and_a_program_of_the_users_is() {
    let f = Fleet::start().await;
    let at = f.node.as_ref().unwrap().hook_addr();
    let hook = |id: &str, event: &str| {
        json!({"hook_event_name": event, "session_id": id, "cwd": f.dir.join("work/app"),
            "tool_name": "Bash", "tool_input": {"command": "make"}, "tool_use_id": "t1"})
    };
    // As a browser sends what a page posts without asking, and a page of this port's own name.
    for page in [
        "Origin: https://evil.example\r\nContent-Type: text/plain\r\n",
        "Origin: null\r\n",
        "Sec-Fetch-Site: cross-site\r\n",
    ] {
        for event in ["SessionStart", "PermissionRequest"] {
            assert_eq!(post(at, page, hook("made-up", event)).await, ("403".into(), String::new()), "{page}");
        }
    }
    assert_eq!(post(at, "Content-Type: application/json\r\n", hook("heard", "SessionStart")).await.0, "200");
    // The one that was heard came last, so what came before it would be there.
    let hub = f.client();
    let all = loop {
        let all = hub.sessions(Default::default()).await.unwrap();
        if all.iter().any(|s| s.harness_session == "heard") {
            break all;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(hub.requests(Default::default()).await.unwrap().is_empty());
    f.stop().await;
}
