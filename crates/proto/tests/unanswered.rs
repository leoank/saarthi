//! `State.unanswered` and `Session.unanswered` beside a hub, a node or a client of 0.31, which has no such fields.

use saarthi_proto::control::v2::Session;
use saarthi_proto::event::v2::{Fact, State, Unanswered, fact::Body};
use saarthi_proto::prost::{self, Message};

/// The last fields that 0.31 knows of each.
#[derive(Clone, PartialEq, Message)]
#[prost(prost_path = "prost")]
struct OldState {
    #[prost(string, optional, tag = "2")]
    branch: Option<String>,
    #[prost(int64, optional, tag = "9")]
    ended_ms: Option<i64>,
}

#[derive(Clone, PartialEq, Message)]
#[prost(prost_path = "prost")]
struct OldSession {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "33")]
    launched_first: String,
}

fn quiet() -> Option<Unanswered> {
    Some(Unanswered { since_ms: 7, why: "429: rate limit".into() })
}

/// A hub that finds nothing new in a patch keeps none and tells nobody: to an older one this is such a patch.
#[test]
fn an_older_hub_is_told_nothing_by_it() {
    let said = State { unanswered: quiet(), ..Default::default() };
    assert_eq!(OldState::decode(said.encode_to_vec().as_slice()).unwrap(), OldState::default());
    let with = State { branch: Some("main".into()), ..said };
    let read = OldState::decode(with.encode_to_vec().as_slice()).unwrap();
    assert_eq!(read, OldState { branch: Some("main".into()), ended_ms: None });
}

#[test]
fn an_older_client_reads_the_session_without_it_and_a_newer_one_an_older_hubs() {
    let now =
        Session { id: "s_1".into(), launched_first: "client:a".into(), unanswered: quiet(), ..Default::default() };
    let old = OldSession::decode(now.encode_to_vec().as_slice()).unwrap();
    assert_eq!(old, OldSession { id: "s_1".into(), launched_first: "client:a".into() });
    let back = Session::decode(old.encode_to_vec().as_slice()).unwrap();
    assert_eq!((back.id.as_str(), back.unanswered), ("s_1", None));
    // And in its stream of events the fact is one that says nothing.
    let fact = Fact { body: Some(Body::State(State { unanswered: quiet(), ..Default::default() })) };
    assert!(matches!(Fact::decode(fact.encode_to_vec().as_slice()).unwrap().body, Some(Body::State(_))));
}
