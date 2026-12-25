//! The app's demo (phase PHS-20261117-f22kxe item 13). `demo.jsonl` is what a session's harness wrote;
//! the recording bundled with the app is the events a node and a hub make of it. Where the two differ
//! this writes the recording again and fails: `cargo test -p saarthi-core --test demo`, then commit both.

use std::path::Path;

use saarthi_core::{Role, ToolKind, demo};
use saarthi_harness::fact::{Body as Said, Mark};
use saarthi_harness::turns::Turns;
use saarthi_harness::{Harness, Origin, ParseState, claude::Claude, wire};
use saarthi_proto::event::v2::{Event, Fact, fact::Body};
use serde_json::{Value, json};

const RECORDING: &str = include_str!("../../../android/app/src/main/assets/demo.json");

/// Without what is not set, as protobuf has it.
fn bare(v: Value) -> Option<Value> {
    match v {
        Value::Null | Value::Bool(false) => None,
        Value::Number(n) if n.as_f64() == Some(0.0) => None,
        Value::String(s) if s.is_empty() => None,
        Value::Array(a) if a.is_empty() => None,
        Value::Array(a) => Some(a.into_iter().map(|v| bare(v).unwrap_or(json!({}))).collect()),
        Value::Object(o) => Some(o.into_iter().filter_map(|(k, v)| Some((k, bare(v)?))).collect()),
        v => Some(v),
    }
}

#[test]
fn the_app_s_recording_is_what_its_lines_say() {
    let records = Claude.records().unwrap();
    let (mut state, mut turns, mut events) = (ParseState::default(), Turns::new(None), Vec::<Event>::new());
    let mut say = |time_ms, from_record: &str, facts: Vec<Fact>| {
        let seq = events.len() as u64 + 1;
        events.push(Event { seq, time_ms, from_record: from_record.into(), facts, ..Default::default() });
    };
    let (mut at, mut last) = (0, String::new());
    for raw in include_str!("demo.jsonl").lines() {
        let line = records.read(raw, true).unwrap();
        let facts = records.facts(&line, &mut state);
        at = facts.iter().find_map(|f| f.time_ms).unwrap_or(at);
        last.clone_from(&line.id);
        say(at, &line.id, wire::of_record(&line, &facts));
        for t in facts.iter().flat_map(|f| turns.see(&f.body, at, at)) {
            say(at, "", vec![wire::fact(Body::Turn(wire::turn(&t, &last)))]);
        }
    }
    for t in turns.see(&Said::Mark(Mark::Gone), at, at) {
        say(at, "", vec![wire::fact(Body::Turn(wire::turn(&t, &last)))]);
    }
    let caps = wire::caps(&Claude.caps(Origin::Spawned));
    let recording = json!({
        "node": "laptop",
        "session": {"id": "demo-tally", "cwd": "/home/demo/tally", "title": "Fix the word count test",
                    "git_branch": "main", "caps": caps},
        "events": events,
    });
    let text = serde_json::to_string_pretty(&bare(recording)).unwrap() + "\n";
    if text != RECORDING {
        let asset = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../android/app/src/main/assets/demo.json");
        std::fs::write(asset, text).unwrap();
        panic!("the recording was written again, commit it");
    }
}

#[test]
fn the_bundled_recording_reads_as_its_session() {
    let now = 2_000_000_000_000;
    let d = demo(RECORDING.into(), now).unwrap();
    assert_eq!(d.session.title, "Fix the word count test");
    assert!(d.session.spawned && !d.session.busy && d.session.caps.interrupt);
    assert_eq!(d.node.name, "laptop");
    let view = saarthi_core::rows::ConversationView::new(true);
    view.push(d.items);
    let items = view.last_items(99);
    let first = &items[0];
    assert_eq!(first.role, Role::User);
    assert!(first.text.starts_with("The test in test_tally.py fails"), "{}", first.text);
    // The edit has its diff, and the tests' run its output.
    let result = |kind| items.iter().filter(move |i| i.kind == kind).filter_map(|i| i.result.as_ref());
    assert!(result(ToolKind::Edit).any(|r| r.diff.as_deref().is_some_and(|d| d.contains("+import re"))));
    assert!(result(ToolKind::Shell).any(|r| r.text.contains("OK")));
    let reply = items.iter().rev().find(|i| i.role == Role::Assistant).unwrap();
    assert!(reply.text.contains("The test now passes"), "{}", reply.text);
    assert_eq!(d.session.last_reply, reply.text);
    assert_eq!(items.last().unwrap().role, Role::Turn);
    let latest = items.iter().map(|i| i.time_ms).max().unwrap();
    assert!(latest <= now - 5 * 60_000 && latest > now - 10 * 60_000, "{latest}");
    assert!(!d.usage.is_empty());
    // Nothing of the machine it was recorded on.
    for word in ["/Users/", "/private/", "scratchpad"] {
        assert!(!RECORDING.contains(word), "{word}");
    }
}
