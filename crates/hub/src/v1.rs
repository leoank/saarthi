//! What control v1 still says in the words of `saarthi.event.v1`, for the clients until they read facts
//! (`docs/cleanup-plan.md`, phase B item 11): a harness's lines and hooks as it wrote them, and the reports
//! the node made beside them, each made again from the event that took its place.

use std::collections::{BTreeMap, HashMap};

use saarthi_proto::event::v1;
use saarthi_proto::event::v2::{Event, Reason, Record, RecordKind, State, Turn, fact::Body};
use serde::Deserialize;
use serde_json::json;

/// A session's events as v1 has them. It counts its usage along the way, as v1 reports the whole each
/// time.
#[derive(Default)]
pub struct Shown {
    messages: HashMap<String, (String, [u64; 4])>,
}

impl Shown {
    /// Goes on from the messages counted before.
    pub fn after(messages: Vec<(String, String, [u64; 4])>) -> Self {
        Self { messages: messages.into_iter().map(|(id, model, tokens)| (id, (model, tokens))).collect() }
    }

    pub fn show(&mut self, e: &Event, record: Option<&Record>) -> Vec<v1::Event> {
        let report = |kind: &str, payload_json: String| v1::Event {
            session_id: e.session.clone(),
            seq: e.seq,
            time_ms: e.time_ms,
            source: v1::EventSource::Daemon.into(),
            kind: kind.into(),
            payload_json,
            line_id: String::new(),
        };
        // As a node sent them: a line, then what it added up to.
        let mut out: Vec<v1::Event> = record.and_then(|r| line(e, r)).into_iter().collect();
        let mut counted = false;
        for body in e.facts.iter().filter_map(|f| f.body.as_ref()) {
            match body {
                Body::Usage(u) => {
                    let tokens = [u.input, u.output, u.cache_read, u.cache_write];
                    let new = !self.messages.contains_key(&u.message);
                    let m = self.messages.entry(u.message.clone()).or_insert((u.model.clone(), tokens));
                    counted |= new || u.output > m.1[1];
                    m.1[1] = m.1[1].max(u.output);
                }
                Body::State(s) => out.extend(state(s).into_iter().map(|(kind, json)| report(kind, json))),
                Body::Turn(Turn { ended: Some(end), .. }) => match end.reason() {
                    Reason::Interrupted => out.push(report("interrupted", "{}".into())),
                    Reason::Killed => out.push(report("killed", "{}".into())),
                    _ => {}
                },
                _ => {}
            }
        }
        if counted {
            out.push(report("usage", self.totals()));
        }
        out
    }

    /// The totals by model, as `usage` reports them.
    pub fn totals(&self) -> String {
        let mut by_model: BTreeMap<&str, [u64; 5]> = BTreeMap::new();
        for (model, tokens) in self.messages.values() {
            let sum = by_model.entry(model).or_default();
            sum[0] += 1;
            tokens.iter().zip(&mut sum[1..]).for_each(|(n, sum)| *sum += n);
        }
        let named = |[n, i, o, r, w]: [u64; 5]| {
            json!({"messages": n, "input_tokens": i, "output_tokens": o, "cache_read_input_tokens": r,
                   "cache_creation_input_tokens": w})
        };
        json!(by_model.into_iter().map(|(model, sum)| (model, named(sum))).collect::<BTreeMap<_, _>>()).to_string()
    }

    /// What a client that opens a page needs from before it, as reports at the seq before its first.
    pub fn seeds(&self, session: &str, seq: u64, now: &State) -> Vec<v1::Event> {
        let mut reports = state(now);
        if !self.messages.is_empty() {
            reports.push(("usage", self.totals()));
        }
        let event = |(kind, payload_json): (&str, String)| v1::Event {
            session_id: session.into(),
            seq,
            source: v1::EventSource::Daemon.into(),
            kind: kind.into(),
            payload_json,
            ..Default::default()
        };
        reports.into_iter().map(event).collect()
    }
}

/// The reports a patch was.
fn state(s: &State) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(c) = &s.context {
        let context = json!({"total_tokens": c.used, "max_tokens": c.max, "percentage": c.percentage});
        out.push(("context", context.to_string()));
    }
    if let Some(q) = &s.queue {
        let items: Vec<_> = q.items.iter().map(|q| json!({"id": q.id, "text": q.text, "time_ms": q.time_ms})).collect();
        out.push(("queue", json!({ "items": items }).to_string()));
    }
    out
}

/// A line or a hook as its harness wrote it.
fn line(e: &Event, r: &Record) -> Option<v1::Event> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Kind {
        r#type: String,
        hook_event_name: String,
    }
    let kind: Kind = serde_json::from_slice(&r.body).unwrap_or_default();
    let (source, kind, line_id) = match r.kind() {
        RecordKind::Line => (v1::EventSource::Transcript, kind.r#type, r.id.clone()),
        RecordKind::Hook => (v1::EventSource::Hook, kind.hook_event_name, String::new()),
        _ => return None,
    };
    Some(v1::Event {
        session_id: e.session.clone(),
        seq: e.seq,
        time_ms: e.time_ms,
        source: source.into(),
        kind,
        payload_json: String::from_utf8_lossy(&r.body).into_owned(),
        line_id,
    })
}

/// History's opening lines, from which a client takes the first prompt.
pub fn opening(session: &str, first_prompt: &str) -> Vec<v1::Event> {
    if first_prompt.is_empty() {
        return Vec::new();
    }
    vec![v1::Event {
        session_id: session.into(),
        source: v1::EventSource::Transcript.into(),
        kind: "user".into(),
        payload_json: json!({"type": "user", "message": {"role": "user", "content": first_prompt}}).to_string(),
        ..Default::default()
    }]
}
