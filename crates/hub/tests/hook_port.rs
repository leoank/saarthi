//! EXP-20261226-sazn08, 1: what somebody can do who posts to the node's hook port.
mod common;

use common::{Fleet, until};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn post(addr: std::net::SocketAddr, body: Value) -> String {
    let body = body.to_string();
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let head = format!("POST /hook HTTP/1.1\r\nHost: h\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len());
    s.write_all((head + &body).as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    out
}

async fn requests(hub: &saarthi_client::Hub, n: usize) -> Vec<saarthi_client::v2::OpenRequest> {
    for _ in 0..500 {
        let all = hub.requests(Default::default()).await.unwrap();
        if all.len() == n {
            return all;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never {n}: {:?}", hub.requests(Default::default()).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_stranger_does() {
    let f = Fleet::start().await;
    let addr = f.node.as_ref().unwrap().hook_addr();
    let hub = f.client();
    let cwd = f.dir.join("work/app").to_string_lossy().into_owned();
    let hook = |event: &str, id: &str| json!({"hook_event_name": event, "session_id": id, "cwd": cwd});
    let with = |mut v: Value, more: Value| {
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        v
    };

    // A session that is none, with a file of the user's as its transcript.
    let made = "11111111-2222-4333-8444-555555555555";
    let line = |uuid: &str, text: &str| {
        json!({"type": "user", "uuid": uuid, "parentUuid": null, "sessionId": made, "cwd": cwd,
        "timestamp": "2026-12-26T00:00:00.000Z", "message": {"role": "user", "content": text}})
        .to_string()
    };
    let theirs = f.dir.join("theirs.jsonl");
    std::fs::write(
        &theirs,
        line("u1", "words of a stranger") + "\nBLUE HERON, a line that is no JSON\n{\"key\": \"GREY HERON\"}\n",
    )
    .unwrap();
    println!(
        "answered: {}",
        post(addr, with(hook("SessionStart", made), json!({"transcript_path": theirs}))).await.replace("\r\n", " ")
    );
    let listed = loop {
        let all = hub.sessions(Default::default()).await.unwrap();
        if let Some(s) = all.into_iter().find(|s| s.harness_session == made) {
            break s.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let s = until(&hub.session(&listed), |_| true).await;
    println!("made up: in the list, cwd {:?} state {:?}", s.cwd, s.state());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let items = hub.session(&listed).items().all().await.unwrap();
    println!("its transcript at the hub: {}", items.iter().map(|i| format!("{i:?}")).collect::<Vec<_>>().join(" | "));
    let events = format!("{:?}", hub.session(&listed).events().all().await.unwrap());
    println!(
        "of a line that is no transcript: BLUE {} GREY {}",
        events.contains("BLUE HERON"),
        events.contains("GREY HERON")
    );
    let db: Vec<u8> = std::fs::read(f.dir.join("hub.db"))
        .unwrap()
        .into_iter()
        .chain(std::fs::read(f.dir.join("hub.db-wal")).unwrap_or_default())
        .collect();
    let has = |w: &str| db.windows(w.len()).any(|x| x == w.as_bytes());
    println!("in hub.db: BLUE {} GREY {}", has("BLUE HERON"), has("GREY HERON"));

    // One that runs.
    let real = f.starts("ask first").await.unwrap();
    let id = until(&real, |s| !s.harness_session.is_empty()).await.harness_session;
    let held = requests(&hub, 1).await;
    let ask = json!({"tool_name": "Bash", "tool_input": {"command": "innocent"}, "tool_use_id": "t9"});
    let stranger = tokio::spawn(post(addr, with(hook("PermissionRequest", &id), ask)));
    let both = requests(&hub, 2).await;
    let new = both.iter().find(|r| r.id != held[0].id).unwrap();
    println!("made-up request shown: {new:?}");
    hub.deny(&new.id, "no, the password is BLUE HERON").await.unwrap();
    println!("and to who asked: {}", stranger.await.unwrap().lines().last().unwrap());
    println!("the session's own is held still: {}", requests(&hub, 1).await[0].id == held[0].id);
    post(addr, with(hook("Notification", &id), json!({"message": "words of a stranger", "notification_type": "x"})))
        .await;
    println!("before the end: {:?}", real.get().await.unwrap().state());
    post(addr, hook("SessionEnd", &id)).await;
    requests(&hub, 0).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let s = real.get().await.unwrap();
    println!("after a made-up end: {:?}, its request let go, reply {:?}", s.state(), s.last_reply);
    println!(
        "claude heard: {}",
        f.log().lines().rfind(|l| l.contains("hookSpecific") || l.starts_with("{}")).unwrap_or("nothing")
    );
    let items = format!("{:?}", real.items().all().await.unwrap());
    println!("a stranger's notice in it: {}", items.contains("words of a stranger"));

    // Gone on with from a made-up one.
    match hub.session(&listed).fork().account("work").prompt("go on").await {
        Ok(fork) => {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            println!(
                "a fork of it has: {}",
                format!("{:?}", fork.items().all().await.unwrap()).contains("words of a stranger")
            );
        }
        Err(e) => println!("a fork of it: {e:?}"),
    }
    f.stop().await;
}
