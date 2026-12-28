//! `pi --mode rpc`: a command a line on its stdin, each answered with the id it came with, and what happens on its stdout.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::facts::said;
use super::lacks::{Held, told};
use super::{MODES, runs_in, started};
use crate::fact::{Body, Mark, Reason, Status};
use crate::{Answer, Answering, Control, Decision, Driver, Gate, Sent, Served, ServedModel, Signal};

/// What the extension's request is called, and its word that it is there.
const GATE: &str = "saarthi:gate";
/// Its question about the mode, and its word which that is.
const MODE: &str = "saarthi:mode";
/// Its word that a call is held no more, by the call's id.
const OVER: &str = "saarthi:over";

/// What an answer is to be read as.
enum Asked {
    /// What the model and the thinking level are at the start: the first thing that is asked.
    State,
    Prompt,
    /// The answers to one reply, of which this is the last or not.
    Switch {
        to: String,
        last: bool,
    },
    Stats,
}

pub(super) struct Rpc {
    /// The one whose models it has alone, of a session under an account at a server of somebody's own.
    server: Option<(String, Vec<ServedModel>)>,
    word: String,
    secret: String,
    /// The extension's question that a change of the mode answers, once it has the secret.
    open: Option<String>,
    told: bool,
    /// The reply that waits for the mode, and which that is to be.
    switches: Option<(String, String)>,
    /// The extension said the word, so what it holds, holds.
    gated: bool,
    waiting: Vec<String>,
    count: u64,
    asked: HashMap<String, Asked>,
    /// Which request of Pi's is which gate's, by the call's id.
    gates: HashMap<String, String>,
    /// The last message of the model's: its text, and its error if that is what it came to.
    last: (String, Option<String>),
    held: Option<Held>,
}

fn fact(body: Body) -> Signal {
    Signal::Fact(body.into())
}

/// A turn that never began, so that whoever waits for its end hears why.
fn failed(why: &str) -> Vec<Signal> {
    let end = Mark::End { reason: Reason::Error, reply: Some(why.into()), duration_ms: None };
    vec![fact(Body::Mark(Mark::Asked { id: String::new() })), fact(Body::Mark(end)), fact(Body::Status(Status::Idle))]
}

const UNGATED: &str = "Pi started without saarthi's extension, which holds its calls until they are allowed";

impl Rpc {
    /// By the word that the extension says and the one that it is to hear ([`crate::Launch`]).
    pub fn new([word, secret]: [&str; 2], server: Option<Served>, held: Option<Held>) -> Self {
        Self {
            server: server.map(|s| (s.name.to_string(), s.models.to_vec())),
            word: word.into(),
            secret: secret.into(),
            open: None,
            told: false,
            switches: None,
            gated: false,
            waiting: Vec::new(),
            count: 0,
            asked: HashMap::new(),
            gates: HashMap::new(),
            last: Default::default(),
            // Under an account at a server it lacks nothing: its models and its way to them are the node's.
            held: held.filter(|_| server.is_none()),
        }
    }

    fn command(&mut self, mut v: Value, asked: Option<Asked>) -> (String, String) {
        self.count += 1;
        let id = format!("saarthi-{}", self.count);
        v["id"] = id.clone().into();
        if let Some(asked) = asked {
            self.asked.insert(id.clone(), asked);
        }
        (id, v.to_string())
    }

    /// One at work takes it before its next request; another begins with it.
    fn prompt(&mut self, text: &str) -> String {
        self.command(json!({"type": "prompt", "message": text, "streamingBehavior": "steer"}), Some(Asked::Prompt)).1
    }

    fn answered(&mut self, v: &Value) -> Vec<Signal> {
        let Some(asked) = v["id"].as_str().and_then(|id| self.asked.remove(id)) else { return Vec::new() };
        let error = (v["success"] != true).then(|| v["error"].as_str().unwrap_or("Pi refused it").trim().to_string());
        let data = &v["data"];
        match asked {
            Asked::State => {
                if !self.gated {
                    return vec![Signal::Unfit(UNGATED.into())];
                }
                let id = model(&data["model"]);
                let effort = data["thinkingLevel"].as_str().map(str::to_string);
                let mut out = vec![Signal::Ready { session: None, caps: None }, fact(Body::Model { id, effort })];
                for text in std::mem::take(&mut self.waiting) {
                    out.push(Signal::Say(self.prompt(&text)));
                }
                out
            }
            // Taken, or why not: with no key for the model, say. Then there is no turn that would say it.
            Asked::Prompt => error.map(|e| failed(&told(&e, self.held.as_ref()).unwrap_or(e))).unwrap_or_default(),
            Asked::Switch { to, last } => match error {
                Some(e) => vec![Signal::Reply { to, result: Err(e) }],
                None if last => vec![Signal::Reply { to, result: Ok(Answer::Done) }],
                None => Vec::new(),
            },
            Asked::Stats => {
                let c = &data["contextUsage"];
                let (Some(used), Some(max)) = (c["tokens"].as_u64(), c["contextWindow"].as_u64()) else {
                    return Vec::new();
                };
                vec![fact(Body::Context { used, max, percentage: c["percent"].as_f64().unwrap_or(0.0) })]
            }
        }
    }

    /// Something of an extension's for a person.
    fn asks(&mut self, v: &Value) -> Vec<Signal> {
        let id = v["id"].as_str().unwrap_or_default().to_string();
        match v["method"].as_str() {
            Some("setStatus") if v["statusKey"] == GATE => {
                self.gated = v["statusText"].as_str().is_some_and(|w| w == self.word) && !self.word.is_empty();
                Vec::new()
            }
            Some("setStatus") if v["statusKey"] == MODE => {
                let Some(now) = v["statusText"].as_str() else { return Vec::new() };
                let is = || runs_in(now).to_string();
                let mut out = vec![fact(Body::Mode(is()))];
                if let Some((to, asked)) = self.switches.take() {
                    let result = if asked == now { Ok(Answer::Mode(is())) } else { Err(format!("it stays in {now}")) };
                    out.push(Signal::Reply { to, result });
                }
                out
            }
            // Before any turn, so that nothing runs yet that could look on.
            Some("input") if v["title"] == MODE && !self.told => {
                self.told = true;
                vec![Signal::Say(json!({"type": "extension_ui_response", "id": id, "value": self.secret}).to_string())]
            }
            Some("input") if v["title"] == MODE => {
                self.open = Some(id);
                Vec::new()
            }
            Some("setStatus") if v["statusKey"] == OVER => {
                let call = v["statusText"].as_str().unwrap_or_default().to_string();
                self.gates.remove(&call).map(|_| Signal::Free(call)).into_iter().collect()
            }
            Some("input") if v["title"] == GATE => {
                let call: Value =
                    v["placeholder"].as_str().and_then(|c| serde_json::from_str(c).ok()).unwrap_or_default();
                let call_id = call["id"].as_str().unwrap_or_default().to_string();
                self.gates.insert(call_id.clone(), id);
                let tool = call["tool"].as_str().unwrap_or_default().to_string();
                vec![Signal::Gate(Gate { id: call_id, tool, input: call["input"].clone(), ..Default::default() })]
            }
            // Another's, with nobody here to see it: it is not left waiting.
            Some("input" | "select" | "confirm" | "editor") => {
                let no = json!({"type": "extension_ui_response", "id": id, "cancelled": true});
                vec![Signal::Say(no.to_string())]
            }
            _ => Vec::new(),
        }
    }

    /// The one end of a turn, after all that is of it ([[EXP-20261225-eza01j]], P2).
    fn settled(&mut self, v: &Value) -> Vec<Signal> {
        self.gates.clear();
        let (text, error) = std::mem::take(&mut self.last);
        let (reason, reply) = match error {
            _ if v["aborted"] == true => (Reason::Interrupted, None),
            Some(e) => (Reason::Error, Some(told(&e, self.held.as_ref()).unwrap_or(e))),
            None => (Reason::Done, Some(text)),
        };
        let stats = self.command(json!({"type": "get_session_stats"}), Some(Asked::Stats)).1;
        let end = Mark::End { reason, reply, duration_ms: None };
        let rests = Signal::Model(Answering::Rests);
        vec![rests, fact(Body::Mark(end)), fact(Body::Status(Status::Idle)), Signal::Say(stats)]
    }
}

/// A model as Pi is told it: `<provider>/<id>`.
fn model(v: &Value) -> Option<String> {
    Some(format!("{}/{}", v["provider"].as_str()?, v["id"].as_str()?))
}

impl Driver for Rpc {
    fn open(&mut self) -> Vec<String> {
        vec![self.command(json!({"type": "get_state"}), Some(Asked::State)).1]
    }

    fn encode(&mut self, control: Control) -> Result<Sent, String> {
        Ok(match control {
            // Not before it is known that the gate is there.
            Control::Prompt(text) if !self.gated || self.asked.values().any(|a| matches!(a, Asked::State)) => {
                self.waiting.push(text.into());
                Sent::default()
            }
            Control::Prompt(text) => Sent { lines: vec![self.prompt(text)], reply: None },
            // What waits would begin the next turn.
            Control::Interrupt => {
                let lines = ["clear_queue", "abort"].map(|kind| self.command(json!({"type": kind}), None).1);
                Sent { lines: lines.into(), reply: None }
            }
            Control::Model { model, effort } => {
                let mut asks = Vec::new();
                if !model.is_empty() {
                    let (provider, id) = match &self.server {
                        Some((name, models)) => (name.as_str(), Served { name, models }.model(model)?),
                        None => model
                            .split_once('/')
                            .ok_or("Pi's models are named with their provider, as anthropic/claude-opus-5-6")?,
                    };
                    asks.push(json!({"type": "set_model", "provider": provider, "modelId": id}));
                }
                if !effort.is_empty() {
                    asks.push(json!({"type": "set_thinking_level", "level": effort}));
                }
                let (to, n) = (format!("switch-{}", self.count), asks.len());
                let each = asks.into_iter().enumerate();
                let mut lines = Vec::new();
                for (i, ask) in each {
                    let asked = Asked::Switch { to: to.clone(), last: i + 1 == n };
                    lines.push(self.command(ask, Some(asked)).1);
                }
                Sent { reply: (!lines.is_empty()).then_some(to), lines }
            }
            Control::Decide { gate, decision } => {
                // Closed by the turn's end.
                let Some(id) = self.gates.remove(&gate.id) else { return Ok(Sent::default()) };
                let word = &self.secret;
                let value = match decision {
                    Decision::Allow => format!("{word}:allow"),
                    Decision::Deny(why) if why.trim().is_empty() => format!("{word}:deny:The user said no."),
                    Decision::Deny(why) => format!("{word}:deny:{why}"),
                    Decision::Answers(_) | Decision::Leave => String::new(),
                };
                let line = json!({"type": "extension_ui_response", "id": id, "value": value});
                Sent { lines: vec![line.to_string()], reply: None }
            }
            Control::Mode(mode) => {
                let mode = started(mode);
                if !MODES.contains(&mode) {
                    return Err(format!("{mode} is no mode of Pi's: {}", MODES.join(", ")));
                }
                let id = self.open.take().ok_or("its mode cannot be changed now: try again in a moment")?;
                self.count += 1;
                let to = format!("mode-{}", self.count);
                self.switches = Some((to.clone(), mode.into()));
                let value = format!("{}:{mode}", self.secret);
                let line = json!({"type": "extension_ui_response", "id": id, "value": value});
                Sent { lines: vec![line.to_string()], reply: Some(to) }
            }
            Control::TaskOutput(_) | Control::StopTask(_) => return Err("Pi has no background tasks".into()),
        })
    }

    fn decode(&mut self, line: &str) -> Vec<Signal> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match v["type"].as_str().unwrap_or_default() {
            "response" => self.answered(&v),
            "extension_ui_request" => self.asks(&v),
            // It may begin by itself, as with what was queued.
            "agent_start" => vec![fact(Body::Status(Status::Busy))],
            "turn_start" => vec![Signal::Model(Answering::Asked)],
            "message_update" => vec![Signal::Model(Answering::Heard)],
            // The server took the request and began to answer it. One that failed is told as a message too.
            "message_start" if v["message"]["role"] == "assistant" && v["message"]["stopReason"] != "error" => {
                vec![Signal::Model(Answering::Heard)]
            }
            "auto_retry_start" => vec![Signal::Model(Answering::Refused(said(&v["errorMessage"])))],
            "message_end" if v["message"]["role"] == "assistant" => {
                let m = &v["message"];
                let error = (m["stopReason"] == "error").then(|| said(&m["errorMessage"]));
                // One that failed is asked for again, or the turn is over.
                let rests = error.is_none().then_some(Signal::Model(Answering::Rests));
                self.last = (super::facts::texts(&m["content"]), error);
                rests.into_iter().collect()
            }
            "agent_settled" => self.settled(&v),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADED: &str =
        r#"{"type":"extension_ui_request","id":"u0","method":"setStatus","statusKey":"saarthi:gate","statusText":"w"}"#;
    const STATE: &str = r#"{"id":"saarthi-1","type":"response","command":"get_state","success":true,
        "data":{"model":{"id":"m","provider":"p"},"thinkingLevel":"low"}}"#;

    fn open() -> Rpc {
        let mut d = Rpc::new(["w", "s"], None, None);
        d.open();
        d
    }

    fn ready() -> Rpc {
        let mut d = open();
        d.decode(LOADED);
        d.decode(STATE);
        d
    }

    fn marks(said: &[Signal]) -> Vec<Mark> {
        let mark = |s: &Signal| match s {
            Signal::Fact(f) => {
                if let Body::Mark(m) = &f.body {
                    Some(m.clone())
                } else {
                    None
                }
            }
            _ => None,
        };
        said.iter().filter_map(mark).collect()
    }

    fn errs(said: &[Signal]) -> bool {
        matches!(&marks(said)[..], [Mark::Asked { .. }, Mark::End { reason: Reason::Error, .. }])
    }

    #[test]
    fn a_turn_that_has_no_key_in_a_sandbox_says_what_the_sandbox_lacks() {
        let held = crate::Boxed { profile: "box", files: &[], reach: "reaches no host at all" };
        let mut d = Rpc::new(["w", "s"], None, Some(held.into()));
        d.open();
        d.decode(LOADED);
        d.decode(STATE);
        d.encode(Control::Prompt("go")).unwrap();
        let said = d.decode(
            r#"{"id":"saarthi-2","type":"response","success":false,"error":"No API key found for p.\n\nUse /login"}"#,
        );
        let [_, Mark::End { reason: Reason::Error, reply: Some(why), .. }] = &marks(&said)[..] else {
            panic!("{said:?}")
        };
        assert!(why.contains("the sandbox `box` has nothing of it"), "{why}");
    }

    #[test]
    fn no_prompt_goes_out_before_the_gate_is_there() {
        let mut d = open();
        assert_eq!(d.encode(Control::Prompt("go")).unwrap(), Sent::default());
        assert_eq!(d.decode(LOADED), [], "and not before it says that it is up");
        assert_eq!(d.encode(Control::Prompt("on")).unwrap(), Sent::default());
        let said = d.decode(STATE);
        let lines: Vec<_> =
            said.iter().filter_map(|s| if let Signal::Say(l) = s { Some(l.as_str()) } else { None }).collect();
        assert!(
            matches!(said[0], Signal::Ready { .. })
                && lines.len() == 2
                && lines[0].contains("go")
                && lines[1].contains("on")
        );
        // Without it, with another's word, or none: none ever does, and it is said.
        let forged = LOADED.replace(r#""w""#, r#""x""#);
        for loaded in [None, Some(forged.as_str())] {
            let mut d = open();
            d.encode(Control::Prompt("go")).unwrap();
            loaded.map(|l| d.decode(l));
            assert!(matches!(&d.decode(STATE)[..], [Signal::Unfit(_)]));
            assert_eq!(d.encode(Control::Prompt("again")).unwrap(), Sent::default());
        }
    }

    #[test]
    fn a_gate_is_answered_by_the_request_it_came_with_and_not_after_its_turn() {
        let mut d = ready();
        let ask = json!({"type": "extension_ui_request", "id": "u1", "method": "input", "title": "saarthi:gate",
            "placeholder": r#"{"id":"c1","tool":"bash","input":{"command":"ls"}}"#})
        .to_string();
        let answer = |d: &mut Rpc, decision| {
            let [Signal::Gate(gate)] = &d.decode(&ask)[..] else { panic!() };
            assert_eq!((gate.tool.as_str(), &gate.input["command"]), ("bash", &json!("ls")));
            d.encode(Control::Decide { gate, decision: &decision }).unwrap().lines.remove(0)
        };
        assert!(answer(&mut d, Decision::Allow).contains(r#""value":"s:allow""#));
        assert!(answer(&mut d, Decision::Deny("use tmp".into())).contains(r#""value":"s:deny:use tmp""#));
        assert!(answer(&mut d, Decision::Leave).contains(r#""value":"""#));
        let [Signal::Gate(gate)] = &d.decode(&ask)[..] else { panic!() };
        d.decode(r#"{"type":"agent_settled","aborted":true}"#);
        assert_eq!(d.encode(Control::Decide { gate, decision: &Decision::Allow }).unwrap(), Sent::default());
        // What another extension asks is not left open.
        let other = d.decode(r#"{"type":"extension_ui_request","id":"u9","method":"confirm","title":"Sure?"}"#);
        assert!(matches!(&other[..], [Signal::Say(l)] if l.contains(r#""cancelled":true"#)));
    }

    #[test]
    fn the_mode_is_what_the_extension_says_and_is_changed_with_the_secret_alone() {
        let mut d = ready();
        let open =
            |id: &str| json!({"type": "extension_ui_request", "id": id, "method": "input", "title": MODE}).to_string();
        let says = |mode: &str| {
            json!({"type": "extension_ui_request", "id": "s", "method": "setStatus", "statusKey": MODE, "statusText": mode})
                .to_string()
        };
        assert_eq!(d.decode(&says("manual")), [fact(Body::Mode("default".into()))]);
        assert!(d.encode(Control::Mode("default")).is_err(), "it has not asked yet");
        assert!(
            matches!(&d.decode(&open("q1"))[..], [Signal::Say(l)] if l.contains(r#""value":"s""#) && l.contains("q1"))
        );
        assert_eq!(d.decode(&open("q2")), []);
        assert!(d.encode(Control::Mode("plan")).is_err());
        let sent = d.encode(Control::Mode("acceptEdits")).unwrap();
        assert!(sent.lines[0].contains(r#""value":"s:acceptEdits""#) && sent.lines[0].contains("q2"));
        assert!(d.encode(Control::Mode("default")).is_err(), "one at a time");
        let to = sent.reply.unwrap();
        let is = fact(Body::Mode("acceptEdits".into()));
        let done = Signal::Reply { to, result: Ok(Answer::Mode("acceptEdits".into())) };
        assert_eq!(d.decode(&says("acceptEdits")), [is, done]);
        // What it confirms counts, and not what was asked for.
        d.decode(&open("q3"));
        d.encode(Control::Mode("bypassPermissions")).unwrap();
        let said = d.decode(&says("acceptEdits"));
        assert!(matches!(&said[..], [Signal::Fact(_), Signal::Reply { result: Err(_), .. }]), "{said:?}");
        // A call that the new mode allows is over, once.
        d.decode(
            &json!({"type": "extension_ui_request", "id": "u1", "method": "input", "title": GATE,
            "placeholder": r#"{"id":"c1","tool":"bash","input":{}}"#})
            .to_string(),
        );
        let over = says("c1").replace(MODE, OVER);
        assert_eq!((d.decode(&over), d.decode(&over)), (vec![Signal::Free("c1".into())], vec![]));
    }

    #[test]
    fn how_it_goes_with_the_model_is_told() {
        let mut d = ready();
        let mut is = |line: &str| {
            let said =
                d.decode(line).into_iter().filter_map(|s| if let Signal::Model(is) = s { Some(is) } else { None });
            said.collect::<Vec<_>>()
        };
        assert_eq!(is(r#"{"type":"turn_start"}"#), [Answering::Asked]);
        let failed = r#"{"role":"assistant","content":[],"stopReason":"error","errorMessage":"429: x"}"#;
        assert_eq!(is(&format!(r#"{{"type":"message_start","message":{failed}}}"#)), []);
        assert_eq!(is(&format!(r#"{{"type":"message_end","message":{failed}}}"#)), []);
        let again = r#"{"type":"auto_retry_start","attempt":1,"maxAttempts":3,"delayMs":2000,"errorMessage":"429: x"}"#;
        assert_eq!(is(again), [Answering::Refused("429: x".into())]);
        assert_eq!(is(r#"{"type":"message_start","message":{"role":"user"}}"#), []);
        assert_eq!(is(r#"{"type":"message_start","message":{"role":"assistant"}}"#), [Answering::Heard]);
        assert_eq!(
            is(r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta"}}"#),
            [Answering::Heard]
        );
        assert_eq!(is(r#"{"type":"message_end","message":{"role":"assistant","content":[]}}"#), [Answering::Rests]);
        assert_eq!(is(r#"{"type":"agent_settled"}"#), [Answering::Rests]);
    }

    #[test]
    fn a_turn_ends_once_and_says_how() {
        let mut d = ready();
        let end = |d: &mut Rpc, message: Value, aborted: bool| {
            d.decode(&json!({"type": "message_end", "message": message}).to_string());
            assert_eq!(d.decode(r#"{"type":"agent_end","messages":[]}"#), [], "it may go on");
            let said = d.decode(&json!({"type": "agent_settled", "aborted": aborted}).to_string());
            match &marks(&said)[..] {
                [Mark::End { reason, reply, .. }] => (*reason, reply.clone()),
                other => panic!("{other:?}"),
            }
        };
        let text =
            |t: &str| json!({"role": "assistant", "content": [{"type": "text", "text": t}], "stopReason": "stop"});
        assert_eq!(end(&mut d, text("done"), false), (Reason::Done, Some("done".into())));
        assert_eq!(end(&mut d, text("half"), true), (Reason::Interrupted, None));
        let limit = json!({"role": "assistant", "content": [], "stopReason": "error", "errorMessage": "429 limit"});
        assert_eq!(end(&mut d, limit, false), (Reason::Error, Some("429 limit".into())));
        // A prompt that it does not take begins no turn: one is said, for whoever waits.
        let line = d.encode(Control::Prompt("go")).unwrap().lines.remove(0);
        let id = serde_json::from_str::<Value>(&line).unwrap()["id"].clone();
        assert!(errs(
            &d.decode(&json!({"id": id, "type": "response", "success": false, "error": "No API key"}).to_string())
        ));
    }

    #[test]
    fn a_switch_is_answered_when_both_were_taken_or_one_was_not() {
        let mut d = ready();
        let ok = |line: &str, ok: bool| {
            let id = serde_json::from_str::<Value>(line).unwrap()["id"].clone();
            json!({"id": id, "type": "response", "success": ok, "error": "Model not found"}).to_string()
        };
        let sent = d.encode(Control::Model { model: "openai/gpt", effort: "high" }).unwrap();
        assert_eq!(d.decode(&ok(&sent.lines[0], true)), []);
        let done = Signal::Reply { to: sent.reply.unwrap(), result: Ok(Answer::Done) };
        assert_eq!(d.decode(&ok(&sent.lines[1], true)), [done]);
        let sent = d.encode(Control::Model { model: "nobody/x", effort: "" }).unwrap();
        let no = Signal::Reply { to: sent.reply.unwrap(), result: Err("Model not found".into()) };
        assert_eq!(d.decode(&ok(&sent.lines[0], false)), [no]);
        assert!(d.encode(Control::Model { model: "opus", effort: "" }).is_err());
    }
}
