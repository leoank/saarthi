//! The record from before events v2, read as one of today's.

use saarthi_harness::{Harness, NoFiles, ParseState, wire};
use saarthi_proto::event::v1::{self, EventSource};
use saarthi_proto::event::v2::{
    Context, Ended, Fact, Queue, Queued, Reason, Record, RecordKind, State, Title, Turn, Window, Windows, fact::Body,
};
use serde_json::Value;

/// What an event of v1's becomes: the record it carried, what is said with it or without one, and when
/// it was written, where the harness says.
pub fn read(e: &v1::Event, harness: &dyn Harness, st: &mut ParseState) -> (Option<Record>, Vec<Fact>, i64) {
    let v = || serde_json::from_str::<Value>(&e.payload_json).unwrap_or_default();
    let record = |kind: RecordKind, id: String| Record { kind: kind.into(), id, body: e.payload_json.clone().into() };
    match e.source() {
        EventSource::Transcript => {
            let read = harness.records().and_then(|r| r.read(&e.payload_json, true).map(|line| (r, line)));
            let facts = read.map(|(r, line)| (r.facts(&line, st), line));
            let time_ms = facts.as_ref().and_then(|(f, _)| f.first()?.time_ms).unwrap_or(e.time_ms);
            let said = facts.map(|(f, line)| wire::of_record(&line, &f)).unwrap_or_default();
            (Some(record(RecordKind::Line, e.line_id.clone())), said, time_ms)
        }
        EventSource::Hook => {
            let v = v();
            let id = format!("hook-{}", e.seq);
            let said = harness.observer().and_then(|o| o.hook(&v, &NoFiles)).map(|h| (h.keep, h.facts));
            let (keep, facts) = said.unwrap_or_default();
            let mut facts: Vec<Fact> = facts
                .iter()
                .filter_map(|f| match &f.body {
                    saarthi_harness::fact::Body::Item(i) => Some(wire::fact(Body::Item(wire::item(i, &id)))),
                    _ => None,
                })
                .collect();
            facts.extend(turn(&e.kind, &v));
            (keep.then(|| record(RecordKind::Hook, id)), facts, e.time_ms)
        }
        _ => (None, reported(&e.kind, &v()).into_iter().map(wire::fact).collect(), e.time_ms),
    }
}

fn ended(reason: Reason, reply: &Value) -> Option<Body> {
    let reply = reply.as_str().unwrap_or_default().to_string();
    Some(Body::Turn(Turn {
        id: String::new(),
        ended: Some(Ended { reason: reason.into(), reply, ..Default::default() }),
    }))
}

/// What a hook says of a turn, taken at its word.
fn turn(kind: &str, v: &Value) -> Option<Fact> {
    let turn = match kind {
        "UserPromptSubmit" => {
            Some(Body::Turn(Turn { id: v["prompt_id"].as_str().unwrap_or_default().into(), ended: None }))
        }
        "Stop" => ended(Reason::Done, &v["last_assistant_message"]),
        "SessionEnd" => ended(Reason::Ended, &Value::Null),
        _ => None,
    };
    turn.map(wire::fact)
}

/// What the daemon reported beside the harness's own words. Its usage totals are added up from the
/// lines.
fn reported(kind: &str, v: &Value) -> Option<Body> {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let state = match kind {
        "interrupted" => return ended(Reason::Interrupted, &Value::Null),
        "killed" => return ended(Reason::Killed, &Value::Null),
        "context" => State {
            context: Some(Context {
                used: v["total_tokens"].as_u64()?,
                max: v["max_tokens"].as_u64()?,
                percentage: v["percentage"].as_f64().unwrap_or_default(),
            }),
            ..Default::default()
        },
        "queue" => {
            let queued = |q: &Value| Queued {
                id: q["id"].as_str().unwrap_or_default().into(),
                text: q["text"].as_str().unwrap_or_default().into(),
                time_ms: q["time_ms"].as_i64().unwrap_or_default(),
            };
            let items = v["items"].as_array().into_iter().flatten().map(queued).collect();
            State { queue: Some(Queue { items }), ..Default::default() }
        }
        "meta" => State {
            title: Some(Title { text: text("title"), source: text("title_source") }),
            branch: Some(text("git_branch")),
            parent: Some(text("parent_id")).filter(|p| !p.is_empty()),
            ..Default::default()
        },
        "rate_limit" => State { windows: Some(windows(v)), ..Default::default() },
        _ => return None,
    };
    Some(Body::State(state))
}

/// The quota windows of a `rate_limit_info`.
pub(crate) fn windows(info: &Value) -> Windows {
    let window = |(name, w): (&String, &Value)| Window {
        name: name.clone(),
        used_pct: w["utilization"].as_f64().map(|u| (u * 1000.0).round() / 10.0),
        resets_s: w["resetsAt"].as_i64(),
    };
    Windows { windows: info["unifiedWindows"].as_object().into_iter().flatten().map(window).collect() }
}
