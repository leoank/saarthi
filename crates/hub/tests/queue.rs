//! Prompts queued while a session works (phase PHS-20261117-f22kxe item 7), end to end on loopback with a stand-in
//! claude: a prompt sent queued to a busy session is held by the node and told of in the session's events; one is
//! discarded, the other goes to claude when its turn ends; taking a prompt the node no longer holds says so.

mod common;

use std::time::Duration;

use common::Fleet;
use saarthi_client::facts::{Event, Reason, fact::Body};
use saarthi_client::{Follow, v2::UnqueueRequest};

/// The texts in the session's queue, with their ids, once it is told of as so many.
async fn queued(events: &mut Follow<Event>, many: usize) -> Vec<(String, String)> {
    let next = async {
        loop {
            for f in events.next().await.expect("it ended").unwrap().facts {
                if let Some(Body::State(s)) = f.body
                    && let Some(q) = s.queue.filter(|q| q.items.len() == many)
                {
                    return q.items.into_iter().map(|q| (q.id, q.text)).collect();
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), next).await.expect("never told of")
}

#[tokio::test(flavor = "multi_thread")]
async fn prompts_queued_while_a_session_works_go_when_it_is_idle() {
    let fleet = Fleet::start().await;
    let mut s = fleet.starts("long work").await.unwrap();
    let mut events = s.events().follow();
    let mut waits = s.clone();
    let mut ids = Vec::new();
    for text in ["then the docs", "and a changelog"] {
        ids.push(s.send(text).queued().await.unwrap().queued.expect("it went out"));
    }
    let held = queued(&mut events, 2).await;
    let expected = ids.iter().cloned().zip(["then the docs".to_string(), "and a changelog".into()]);
    assert_eq!(held, expected.collect::<Vec<_>>());
    assert!(!fleet.log().contains("then the docs"), "held, not handed to claude");

    // Discard the second; the first goes when the turn ends.
    let take = UnqueueRequest { session: s.id().into(), queued: ids[1].clone(), send: false };
    let hub = fleet.client();
    let take = async || hub.act(take.clone(), |c, r| async move { c.sessions().unqueue(r).await }).await.unwrap();
    assert!(!take().await.was_gone);
    s.interrupt().await.unwrap();
    assert_eq!(waits.wait().await.unwrap().end, Reason::Interrupted);
    assert_eq!(waits.wait().await.unwrap().reply, "did: then the docs");
    queued(&mut events, 0).await;
    // Taking it again: not there any more, and that is said.
    assert!(take().await.was_gone);

    // An idle session takes a prompt sent queued at once.
    common::until(&s, |s| s.state() == saarthi_client::v2::State::Idle).await;
    assert_eq!(s.send("one more").queued().await.unwrap().queued, None);
    assert_eq!(s.wait().await.unwrap().reply, "did: one more");
    assert!(!fleet.log().contains("and a changelog"), "the discarded prompt never goes");
    fleet.stop().await;
}
