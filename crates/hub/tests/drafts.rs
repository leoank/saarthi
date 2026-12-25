//! Draft prompts on the hub (phase PHS-20261214-rk9bm8 item 7), end to end on loopback: a draft written by one client
//! is read back and reaches every watcher; a prompt sent to the session empties it everywhere; the new-session form
//! has one of its own; one too large is refused.

mod common;

use std::time::Duration;

use common::{Fleet, req};
use saarthi_client::control::{GetDraftRequest as GetV1, SetDraftRequest as SetV1};
use saarthi_client::v2::{Draft, GetDraftRequest, SetDraftRequest};
use saarthi_client::{Change, Failure, Watch, mine};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;

/// The next draft the watch brings.
async fn next(watch: &mut Watch) -> (String, String) {
    let draft = async {
        loop {
            if let Change::Draft(d) = watch.next().await.expect("it ended").unwrap() {
                return (d.session, d.text);
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), draft).await.expect("in time")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_is_shared_by_every_client_and_a_sent_prompt_empties_it() {
    let fleet = Fleet::start().await;
    let hub = fleet.client();
    let mut s = fleet.starts("").await.unwrap();
    let id = s.id().to_string();
    let mut watch = fleet.client().watch(mine());
    while watch.next().await.unwrap().unwrap() != Change::Ready {}

    let set = async |session: &str, text: &str| -> Result<Draft, Failure> {
        let ask = SetDraftRequest { session: session.into(), text: text.into() };
        hub.ask(ask, |c, r| async move { c.sessions().set_draft(r).await }).await
    };
    let get = async |session: &str| {
        let ask = GetDraftRequest { session: session.into() };
        hub.ask(ask, |c, r| async move { c.sessions().get_draft(r).await }).await.unwrap().text
    };
    assert_eq!(get(&id).await, "");
    let kept = set(&id, "fix the flaky test").await.unwrap();
    assert_eq!((kept.text.as_str(), kept.by.as_str()), ("fix the flaky test", "client:test-client"));
    assert_eq!(next(&mut watch).await, (id.clone(), "fix the flaky test".into()));
    assert_eq!(get(&id).await, "fix the flaky test");

    // Sent: empty everywhere.
    s.send("fix the flaky test").await.unwrap();
    assert_eq!(next(&mut watch).await, (id.clone(), String::new()));
    assert_eq!(get(&id).await, "");

    // The new-session form's own.
    set("", "plan the release").await.unwrap();
    assert_eq!(next(&mut watch).await, (String::new(), "plan the release".into()));
    assert_eq!(get("").await, "plan the release");

    let big = set(&id, &"x".repeat(300 * 1024)).await.unwrap_err();
    assert!(matches!(big, Failure::Invalid { .. }), "{big:?}");

    // To a client of v1 one id alone is neither a session nor the form: refused, not left unchecked.
    let mut v1 = ControlServiceClient::connect(format!("http://{}", fleet.addr)).await.unwrap();
    let node = s.get().await.unwrap().node;
    for (node_id, session_id) in [(node, String::new()), (String::new(), id)] {
        let half = SetV1 { node_id: node_id.clone(), session_id: session_id.clone(), text: "x".into() };
        assert_eq!(v1.set_draft(req(half)).await.unwrap_err().code(), tonic::Code::InvalidArgument);
        let half = v1.get_draft(req(GetV1 { node_id, session_id })).await.unwrap_err();
        assert_eq!(half.code(), tonic::Code::InvalidArgument);
    }
    fleet.stop().await;
}
