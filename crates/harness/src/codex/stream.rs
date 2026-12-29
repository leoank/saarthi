//! `codex app-server`: requests and answers of JSON-RPC a line each, both ways, and what happens told beside them.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::{MODES, POLICIES, RUNS_IN, TRIED};
use crate::fact::{Body, Mark, Reason, Status};
use crate::{Answer, Answering, Control, Decision, Driver, Gate, Launch, Sent, Signal};

/// What an answer is to be read as.
enum Asked {
    Hello,
    Login,
    Account,
    Thread,
    Start,
    /// What was to go to the turn at work, which may be over by then.
    Steer(String),
    Switch(String),
    Mode,
}

pub(super) struct Server {
    id: String,
    /// What the thread is asked to be, and has to say that it is.
    thread: Value,
    policy: &'static str,
    /// The rules that it was asked to go by next, and the reply that waits for its word that it does.
    switches: Option<(&'static str, String)>,
    resumed: bool,
    /// The text of the file with the person's login.
    login: String,
    ready: bool,
    version: String,
    count: u64,
    asked: HashMap<String, Asked>,
    /// The turn at work, and whether one was asked for that did not begin yet.
    turn: Option<String>,
    starting: bool,
    /// Prompts for when there is a session, or a turn that was asked for.
    waiting: Vec<String>,
    interrupted: bool,
    /// Which request of its is which gate's.
    gates: HashMap<String, Value>,
    /// The changes of a patch by the call: the request to allow it does not have them.
    changes: HashMap<String, Value>,
    /// The last words of the agent's in the turn.
    last: Option<String>,
    /// What it had done and is not over: commands, changes, calls.
    running: HashSet<String>,
}

const OTHER_RULES: &str = "Codex went over to rules for asking that saarthi does not know, so it was ended. Resumed, it is asked to go by \
     the ones that it had.";

fn fact(body: Body) -> Signal {
    Signal::Fact(body.into())
}

/// A turn that never began, so that whoever waits for its end hears why.
fn failed(why: String) -> Vec<Signal> {
    let end = Mark::End { reason: Reason::Error, reply: Some(why), duration_ms: None };
    vec![fact(Body::Mark(Mark::Asked { id: String::new() })), fact(Body::Mark(end)), fact(Body::Status(Status::Idle))]
}

/// An error of the API is told as the body that it came with.
pub(super) fn error(e: &Value) -> String {
    let said = e["message"].as_str().unwrap_or("Codex says no more than that it failed");
    let body = serde_json::from_str::<Value>(said).ok();
    body.and_then(|b| b["error"]["message"].as_str().map(str::to_string)).unwrap_or_else(|| said.trim().into())
}

/// Why it tries again: *Reconnecting… 1/5*, and behind it what happened, where it says that.
fn retried(e: &Value) -> String {
    e["additionalDetails"].as_str().map_or_else(|| error(e), str::to_string)
}

/// The key in the file of Codex's login, or why that login is none for here. No file is no login.
fn key(login: &str) -> Result<Option<String>, String> {
    if login.trim().is_empty() {
        return Ok(None);
    }
    let v: Value =
        serde_json::from_str(login).map_err(|_| "Codex's login on this machine cannot be read".to_string())?;
    match v["OPENAI_API_KEY"].as_str().filter(|k| !k.trim().is_empty()) {
        Some(key) => Ok(Some(key.into())),
        None => {
            Err("Codex is logged in with ChatGPT on this machine, and a ChatGPT login does not work in saarthi yet: it takes \
                     an API key, by `codex login --with-api-key`"
                .into())
        }
    }
}

fn number(version: &str) -> Vec<u32> {
    version.split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

impl Server {
    pub fn new(l: &Launch) -> Self {
        let policy = POLICIES[usize::from(l.mode == MODES[1])];
        let project = match l.project.trim() {
            "" => String::new(),
            text => format!("The AGENTS.md of this directory, as it was when the session began:\n\n{text}"),
        };
        let told = [l.prompt, &project].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
        let mut thread = json!({"threadId": l.id, "path": l.records, "cwd": l.cwd, "excludeTurns": true,
            "approvalPolicy": policy, "approvalsReviewer": "user", "sandbox": "danger-full-access"});
        for (name, value) in [("model", l.model), ("developerInstructions", told.as_str())] {
            if !value.is_empty() {
                thread[name] = value.into();
            }
        }
        Self {
            id: l.id.into(),
            thread,
            policy,
            switches: None,
            resumed: l.resume,
            login: l.login.into(),
            ready: false,
            version: String::new(),
            count: 0,
            asked: HashMap::new(),
            turn: None,
            starting: false,
            waiting: Vec::new(),
            interrupted: false,
            gates: HashMap::new(),
            changes: HashMap::new(),
            last: None,
            running: HashSet::new(),
        }
    }

    fn ask(&mut self, method: &str, params: Value, asked: Asked) -> String {
        self.count += 1;
        let id = format!("saarthi-{}", self.count);
        self.asked.insert(id.clone(), asked);
        json!({"id": id, "method": method, "params": params}).to_string()
    }

    fn input(&self, text: &str) -> Value {
        json!({"threadId": self.id, "input": [{"type": "text", "text": text}]})
    }

    /// It goes to the turn at work, or begins one; one that is about to begin is waited for.
    fn prompt(&mut self, text: &str) -> Option<String> {
        let mut params = self.input(text);
        if let Some(turn) = &self.turn {
            params["expectedTurnId"] = turn.as_str().into();
            return Some(self.ask("turn/steer", params, Asked::Steer(text.into())));
        }
        if self.starting || !self.ready {
            self.waiting.push(text.into());
            return None;
        }
        self.starting = true;
        Some(self.ask("turn/start", params, Asked::Start))
    }

    fn sent(&mut self, waited: Vec<String>) -> Vec<Signal> {
        waited.iter().filter_map(|text| self.prompt(text)).map(Signal::Say).collect()
    }

    fn interrupt(&self, turn: &str) -> String {
        json!({"id": "saarthi-interrupt", "method": "turn/interrupt", "params": {"threadId": self.id, "turnId": turn}})
            .to_string()
    }

    fn unfit(why: String) -> Vec<Signal> {
        vec![Signal::Unfit(why)]
    }

    fn answered(&mut self, v: &Value) -> Vec<Signal> {
        let Some(asked) = v["id"].as_str().and_then(|id| self.asked.remove(id)) else { return Vec::new() };
        let r = &v["result"];
        let why = v.get("error").map(error);
        match (asked, why) {
            (Asked::Steer(text), Some(_)) => {
                self.turn = None;
                self.prompt(&text).map(Signal::Say).into_iter().collect()
            }
            (Asked::Start, Some(why)) => {
                self.starting = false;
                failed(why)
            }
            (Asked::Switch(to), why) => {
                vec![Signal::Reply { to, result: why.map_or(Ok(Answer::Done), Err) }]
            }
            (Asked::Mode, Some(why)) => {
                let waits = self.switches.take();
                waits.map(|(_, to)| Signal::Reply { to, result: Err(why) }).into_iter().collect()
            }
            // It says itself which they are now, but of those that it goes by already.
            (Asked::Mode, None) => {
                let same = self.switches.take_if(|(policy, _)| *policy == self.policy);
                same.map(|(_, to)| Signal::Reply { to, result: Ok(self.is_in()) }).into_iter().collect()
            }
            (Asked::Start | Asked::Steer(_), None) => Vec::new(),
            (_, Some(why)) => Self::unfit(why),
            (Asked::Hello, None) => self.hello(r),
            (Asked::Login, None) => vec![Signal::Say(self.ask("account/read", json!({}), Asked::Account))],
            (Asked::Account, None) => {
                if r["account"].is_null() && r["requiresOpenaiAuth"] == true {
                    return Self::unfit(
                        "Codex has no API key on this machine: give it one there with `codex login --with-api-key`. \
                         A ChatGPT login does not work in saarthi yet"
                            .into(),
                    );
                }
                let thread = self.thread.clone();
                vec![Signal::Say(self.ask("thread/resume", thread, Asked::Thread))]
            }
            (Asked::Thread, None) => self.there(r),
        }
    }

    fn hello(&mut self, r: &Value) -> Vec<Signal> {
        // `saarthi/0.180.0 (…)`, after the name that we gave.
        let agent = r["userAgent"].as_str().unwrap_or_default();
        self.version = agent.split(['/', ' ']).nth(1).unwrap_or_default().into();
        if number(&self.version) < number(TRIED) {
            let which = if self.version.is_empty() { "of a version that it does not say" } else { &self.version };
            return Self::unfit(format!("this Codex is {which}, and saarthi takes {TRIED} or a later one"));
        }
        let key = match key(&std::mem::take(&mut self.login)) {
            Ok(key) => key,
            Err(why) => return Self::unfit(why),
        };
        let next = match key {
            Some(key) => self.ask("account/login/start", json!({"type": "apiKey", "apiKey": key}), Asked::Login),
            None => self.ask("account/read", json!({}), Asked::Account),
        };
        vec![Signal::Say(json!({"method": "initialized"}).to_string()), Signal::Say(next)]
    }

    /// Nothing goes to a thread that is not as it was asked for.
    fn there(&mut self, r: &Value) -> Vec<Signal> {
        let is = r["approvalPolicy"] == self.policy
            && r["approvalsReviewer"] == "user"
            && r["thread"]["id"] == self.id.as_str();
        if !is {
            return Self::unfit("Codex did not take the rules by which it is to ask, so nothing was sent to it".into());
        }
        self.ready = true;
        let mut out = vec![Signal::Ready { session: None, caps: None }, self.mode()];
        if self.version != TRIED {
            out.push(Signal::Note(format!(
                "This is Codex {}, and saarthi was tried with {TRIED} alone. Whether this one asks before every command and \
                 every change is not known. The sandbox holds it either way.",
                self.version
            )));
        } else if !self.resumed && self.policy == "never" {
            out.push(Signal::Note("Codex asks nobody in this mode. What holds it is the sandbox.".into()));
        } else if !self.resumed {
            out.push(Signal::Note(
                "Codex runs in a sandbox. It asks before every command and every change, by its own rules, and nothing \
                 runs that nobody allowed."
                    .into(),
            ));
        }
        let waited = std::mem::take(&mut self.waiting);
        out.extend(self.sent(waited));
        out
    }

    fn is_in(&self) -> Answer {
        Answer::Mode(RUNS_IN[usize::from(self.policy == POLICIES[1])].into())
    }

    fn mode(&self) -> Signal {
        fact(Body::Mode(RUNS_IN[usize::from(self.policy == POLICIES[1])].into()))
    }

    /// Something of its own for us. What nobody here knows is refused, and not left open.
    fn asks(&mut self, v: &Value) -> Vec<Signal> {
        let p = &v["params"];
        let item = p["itemId"].as_str().unwrap_or_default();
        let (tool, mut input) = match v["method"].as_str() {
            Some("item/commandExecution/requestApproval") if p["command"].is_string() => {
                ("exec_command", json!({"command": plain(p["command"].as_str().unwrap_or_default()), "cwd": p["cwd"]}))
            }
            Some("item/fileChange/requestApproval") if self.changes.contains_key(item) => {
                ("apply_patch", json!({"changes": self.changes[item]}))
            }
            _ => {
                let no = json!({"id": v["id"], "error": {"code": -32601, "message": "nobody here answers that"}});
                return vec![Signal::Say(no.to_string())];
            }
        };
        for (name, value) in [("reason", &p["reason"]), ("additionalPermissions", &p["additionalPermissions"])] {
            if !value.is_null() {
                input[name] = value.clone();
            }
        }
        if p["threadId"] != self.id.as_str() {
            input["agent"] = "one of the session's agents".into();
        }
        let id = format!("{item}{}", p["approvalId"].as_str().unwrap_or_default());
        self.gates.insert(id.clone(), v["id"].clone());
        vec![Signal::Gate(Gate { id, tool: tool.into(), input, ..Default::default() })]
    }

    fn told(&mut self, v: &Value) -> Vec<Signal> {
        let p = &v["params"];
        let (method, item) = (v["method"].as_str().unwrap_or_default(), &p["item"]);
        // Of an agent's thread too, as its calls are asked about here.
        if method == "item/started" && item["type"] == "fileChange" {
            self.changes.insert(item["id"].as_str().unwrap_or_default().into(), item["changes"].clone());
        }
        if p["threadId"] != self.id.as_str() {
            return Vec::new();
        }
        match method {
            "thread/settings/updated" => {
                let is = &p["threadSettings"];
                let now =
                    POLICIES.into_iter().find(|p| is["approvalPolicy"] == *p && is["approvalsReviewer"] == "user");
                // It might ask before nothing by them, while the session says what they were.
                let Some(now) = now else { return Self::unfit(OTHER_RULES.into()) };
                self.policy = now;
                let mut out = vec![self.mode()];
                if let Some((_, to)) = self.switches.take_if(|(policy, _)| *policy == now) {
                    out.push(Signal::Reply { to, result: Ok(self.is_in()) });
                }
                out
            }
            "turn/started" => {
                let turn = p["turn"]["id"].as_str().unwrap_or_default().to_string();
                self.running.clear();
                let mut out = vec![fact(Body::Status(Status::Busy)), Signal::Model(Answering::Asked)];
                (self.starting, self.last) = (false, None);
                self.turn = Some(turn.clone());
                if std::mem::take(&mut self.interrupted) {
                    out.push(Signal::Say(self.interrupt(&turn)));
                }
                let waited = std::mem::take(&mut self.waiting);
                out.extend(self.sent(waited));
                out
            }
            "item/started" | "item/completed" => self.item(method == "item/completed", item),
            // A piece of what the model says or thinks; what a command prints is not its.
            _ if method.starts_with("item/") && method.to_lowercase().ends_with("delta") && self.running.is_empty() => {
                vec![Signal::Model(Answering::Heard)]
            }
            "error" if p["willRetry"] == true => vec![Signal::Model(Answering::Refused(retried(&p["error"])))],
            "thread/tokenUsage/updated" => {
                let u = &p["tokenUsage"];
                let (Some(used), Some(max)) = (u["last"]["totalTokens"].as_u64(), u["modelContextWindow"].as_u64())
                else {
                    return Vec::new();
                };
                vec![fact(Body::Context { used, max, percentage: used as f64 * 100.0 / max.max(1) as f64 })]
            }
            "turn/completed" => {
                self.turn = None;
                self.gates.clear();
                self.changes.clear();
                let turn = &p["turn"];
                let (reason, reply) = match turn["status"].as_str() {
                    Some("completed") => (Reason::Done, self.last.take()),
                    Some("interrupted") => (Reason::Interrupted, None),
                    _ => (Reason::Error, Some(error(&turn["error"]))),
                };
                let end = Mark::End { reason, reply, duration_ms: turn["durationMs"].as_u64() };
                vec![Signal::Model(Answering::Rests), fact(Body::Mark(end)), fact(Body::Status(Status::Idle))]
            }
            _ => Vec::new(),
        }
    }

    /// Something of a turn that begins or is there whole: the model's own words, or what it had done, after which it is its turn
    /// again.
    fn item(&mut self, over: bool, item: &Value) -> Vec<Signal> {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        let answering = match item["type"].as_str() {
            Some("userMessage") => return Vec::new(),
            Some(kind @ ("agentMessage" | "reasoning" | "plan")) => {
                if over && kind == "agentMessage" {
                    self.last = item["text"].as_str().map(str::to_string);
                }
                Answering::Heard
            }
            _ if !over => {
                self.running.insert(id);
                Answering::Rests
            }
            _ => {
                self.running.remove(&id);
                if self.running.is_empty() { Answering::Asked } else { Answering::Rests }
            }
        };
        vec![Signal::Model(answering)]
    }
}

/// A command without the shell around it, where that is told without a doubt.
fn plain(command: &str) -> &str {
    let within = command.split_once(" -lc ").filter(|(shell, _)| shell.starts_with('/') && !shell.contains(' '));
    let Some((_, given)) = within else { return command };
    let quoted = given.strip_prefix('\'').and_then(|g| g.strip_suffix('\'')).filter(|g| !g.contains('\''));
    let word = !given.is_empty() && given.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    quoted.or(word.then_some(given)).unwrap_or(command)
}

impl Driver for Server {
    fn open(&mut self) -> Vec<String> {
        let me = json!({"clientInfo": {"name": "saarthi", "title": "saarthi", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true}});
        vec![self.ask("initialize", me, Asked::Hello)]
    }

    fn encode(&mut self, control: Control) -> Result<Sent, String> {
        Ok(match control {
            Control::Prompt(text) => Sent { lines: self.prompt(text).into_iter().collect(), reply: None },
            Control::Interrupt => {
                self.waiting.clear();
                self.interrupted = self.starting;
                Sent { lines: self.turn.as_ref().map(|t| self.interrupt(t)).into_iter().collect(), reply: None }
            }
            Control::Model { model, effort } => {
                let mut params = json!({"threadId": self.id});
                for (name, value) in [("model", model), ("effort", effort)] {
                    if !value.is_empty() {
                        params[name] = value.into();
                    }
                }
                let to = format!("switch-{}", self.count);
                let line = self.ask("thread/settings/update", params, Asked::Switch(to.clone()));
                Sent { lines: vec![line], reply: Some(to) }
            }
            Control::Decide { gate, decision } => {
                // Closed by the turn's end.
                let Some(id) = self.gates.remove(&gate.id) else { return Ok(Sent::default()) };
                let word = if *decision == Decision::Allow { "accept" } else { "decline" };
                let mut lines = vec![json!({"id": id, "result": {"decision": word}}).to_string()];
                // A refusal has no words of its own.
                if let Decision::Deny(why) = decision
                    && !why.trim().is_empty()
                    && self.turn.is_some()
                {
                    lines.extend(self.prompt(why));
                }
                Sent { lines, reply: None }
            }
            // It takes other rules for the turns that come. Of one at work the session would say what is not so yet.
            Control::Mode(_) if self.turn.is_some() || self.starting => {
                return Err(
                    "Codex takes another mode between two turns: wait for the end of this one, or interrupt it".into(),
                );
            }
            Control::Mode(mode) => {
                let at = RUNS_IN.iter().zip(MODES).position(|(runs, starts)| [*runs, starts].contains(&mode));
                let policy =
                    POLICIES[at.ok_or_else(|| format!("{mode} is no mode of Codex's: {}", RUNS_IN.join(", ")))?];
                let to = format!("mode-{}", self.count);
                self.switches = Some((policy, to.clone()));
                let params = json!({"threadId": self.id, "approvalPolicy": policy, "approvalsReviewer": "user"});
                Sent { lines: vec![self.ask("thread/settings/update", params, Asked::Mode)], reply: Some(to) }
            }
            Control::TaskOutput(_) | Control::StopTask(_) => return Err("Codex tells of no background tasks".into()),
            Control::Commands => return Err("Codex does not say which commands it takes".into()),
        })
    }

    fn decode(&mut self, line: &str) -> Vec<Signal> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match (v["method"].is_string(), v.get("id").is_some()) {
            (true, true) => self.asks(&v),
            (true, false) => self.told(&v),
            _ => self.answered(&v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(signals: &[Signal]) -> Vec<Value> {
        let say = |s: &Signal| if let Signal::Say(l) = s { serde_json::from_str(l).ok() } else { None };
        signals.iter().filter_map(say).collect()
    }

    fn ends(signals: &[Signal]) -> Vec<(Reason, Option<String>)> {
        let end = |s: &Signal| match s {
            Signal::Fact(f) => match &f.body {
                Body::Mark(Mark::End { reason, reply, .. }) => Some((*reason, reply.clone())),
                _ => None,
            },
            _ => None,
        };
        signals.iter().filter_map(end).collect()
    }

    fn lines(d: &mut Server, c: Control) -> Vec<Value> {
        d.encode(c).unwrap().lines.iter().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// Answers what it says last, with the version, the account and the policy that it is given.
    fn shaken(login: &str, version: &str, account: Value, policy: &str) -> (Server, Vec<Signal>, Vec<Value>) {
        let l = Launch {
            id: "t",
            cwd: "/w",
            records: "/r",
            login,
            project: "RULES",
            prompt: "be brief",
            ..Default::default()
        };
        let mut d = Server::new(&l);
        let mut asked: Vec<Value> = d.open().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        d.encode(Control::Prompt("go")).unwrap();
        loop {
            let last = asked.last().unwrap().clone();
            let result = match last["method"].as_str().unwrap() {
                "initialize" => json!({"userAgent": format!("saarthi/{version} (x)")}),
                "account/read" => account.clone(),
                "thread/resume" => {
                    json!({"approvalPolicy": policy, "approvalsReviewer": "user", "thread": {"id": "t"}})
                }
                _ => json!({}),
            };
            let out = d.decode(&json!({"id": last["id"], "result": result}).to_string());
            asked.extend(said(&out));
            if !matches!(out[..], [Signal::Say(_)] | [Signal::Say(_), Signal::Say(_)]) {
                return (d, out, asked);
            }
        }
    }

    const KEY: &str = r#"{"OPENAI_API_KEY": "k-1"}"#;

    #[test]
    fn how_it_goes_with_the_model_is_told() {
        let (mut d, ..) =
            shaken(KEY, TRIED, json!({"account": {"type": "apiKey"}, "requiresOpenaiAuth": true}), "untrusted");
        let mut is = |method: &str, more: Value| {
            let mut params = json!({"threadId": "t"});
            params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let said = d.decode(&json!({"method": method, "params": params}).to_string()).into_iter();
            said.filter_map(|s| if let Signal::Model(is) = s { Some(is) } else { None }).collect::<Vec<_>>()
        };
        let item = |kind: &str, id: &str| json!({"item": {"type": kind, "id": id}});
        assert_eq!(is("turn/started", json!({"turn": {"id": "u"}})), [Answering::Asked]);
        assert_eq!(is("item/completed", item("userMessage", "0")), []);
        let error = json!({"message": "Reconnecting... 1/5", "additionalDetails": "stream disconnected"});
        let said = is("error", json!({"error": error, "willRetry": true}));
        assert_eq!(said, [Answering::Refused("stream disconnected".into())]);
        assert_eq!(is("error", json!({"error": error, "willRetry": false})), [], "the turn ends with it");
        assert_eq!(is("item/started", item("reasoning", "1")), [Answering::Heard]);
        assert_eq!(is("item/agentMessage/delta", json!({})), [Answering::Heard]);
        // Two commands at once: it is the model's turn when both are over.
        for id in ["2", "3"] {
            assert_eq!(is("item/started", item("commandExecution", id)), [Answering::Rests]);
        }
        assert_eq!(is("item/commandExecution/outputDelta", json!({})), []);
        assert_eq!(is("item/completed", item("commandExecution", "2")), [Answering::Rests]);
        assert_eq!(is("item/completed", item("commandExecution", "3")), [Answering::Asked]);
        assert_eq!(is("turn/completed", json!({"turn": {"status": "completed"}})), [Answering::Rests]);
    }

    #[test]
    fn rules_that_are_not_known_end_it_and_leave_no_mode_standing() {
        let had = || json!({"account": {"type": "apiKey"}, "requiresOpenaiAuth": true});
        let says = |policy: Value, reviewer: &str| {
            let (mut s, ..) = shaken(KEY, TRIED, had(), "untrusted");
            let rules = json!({"approvalPolicy": policy, "approvalsReviewer": reviewer});
            let params = json!({"threadId": s.id, "threadSettings": rules});
            s.decode(&json!({"method": "thread/settings/updated", "params": params}).to_string())
        };
        assert!(matches!(&says(json!("never"), "user")[..], [Signal::Fact(_)]));
        for (policy, reviewer) in [
            (json!("on-request"), "user"),
            (json!({"granular": {}}), "user"),
            (Value::Null, "user"),
            (json!("untrusted"), "agent"),
        ] {
            let out = says(policy.clone(), reviewer);
            assert!(matches!(&out[..], [Signal::Unfit(_)]), "{policy} {reviewer}: {out:?}");
        }
    }

    #[test]
    fn no_prompt_goes_out_before_the_thread_is_as_it_was_asked_for() {
        let had = || json!({"account": {"type": "apiKey"}, "requiresOpenaiAuth": true});
        let (_, out, asked) = shaken(KEY, TRIED, had(), "untrusted");
        assert!(
            matches!(&out[..], [Signal::Ready { .. }, Signal::Fact(_), Signal::Note(n), Signal::Say(_)] if n.contains("asks before"))
        );
        let methods: Vec<_> = asked.iter().map(|a| a["method"].as_str().unwrap()).collect();
        let all = ["initialize", "initialized", "account/login/start", "account/read", "thread/resume", "turn/start"];
        assert_eq!(methods, all);
        let thread = &asked[4]["params"];
        assert_eq!((&thread["approvalPolicy"], &thread["path"]), (&json!("untrusted"), &json!("/r")));
        let told = thread["developerInstructions"].as_str().unwrap();
        assert!(told.starts_with("be brief") && told.ends_with("RULES"));

        // Of one that nobody tried it is said.
        let (_, out, _) = shaken(KEY, "0.181.2", had(), "untrusted");
        assert!(matches!(&out[2], Signal::Note(n) if n.contains("not known") && n.contains("0.181.2")));
        for (login, version, account, policy, why) in [
            (KEY, "0.179.9", had(), "untrusted", "0.179.9"),
            (KEY, "", had(), "untrusted", "does not say"),
            (KEY, TRIED, had(), "on-request", "did not take the rules"),
            (r#"{"OPENAI_API_KEY": null, "tokens": {"access_token": "x"}}"#, TRIED, had(), "untrusted", "ChatGPT"),
            ("", TRIED, json!({"account": null, "requiresOpenaiAuth": true}), "untrusted", "no API key"),
        ] {
            let (_, out, asked) = shaken(login, version, account, policy);
            assert!(matches!(&out[..], [Signal::Unfit(w)] if w.contains(why)), "{why}: {out:?}");
            assert!(!asked.iter().any(|a| a["method"] == "turn/start"), "{why}");
        }
        // One of the person's own providers needs none.
        let (_, out, _) = shaken("", TRIED, json!({"account": null, "requiresOpenaiAuth": false}), "untrusted");
        assert!(matches!(out[0], Signal::Ready { .. }));
    }

    fn started() -> Server {
        let (mut d, _, _) = shaken("", TRIED, json!({"requiresOpenaiAuth": false}), "untrusted");
        d.decode(r#"{"method": "turn/started", "params": {"threadId": "t", "turn": {"id": "t1"}}}"#);
        d
    }

    fn over(status: &str, error: Value) -> String {
        json!({"method": "turn/completed", "params": {"threadId": "t", "turn": {"id": "t1", "status": status, "error": error}}})
            .to_string()
    }

    #[test]
    fn a_call_is_held_with_all_that_it_is_and_refused_with_the_person_s_words() {
        let mut d = started();
        let ask = |id: u64, method: &str, more: Value| {
            let mut p = json!({"threadId": "t", "itemId": format!("c{id}")});
            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({"id": id, "method": method, "params": p}).to_string()
        };
        let command = "item/commandExecution/requestApproval";
        let out = d.decode(&ask(0, command, json!({"command": "/bin/zsh -lc 'ls -l'", "cwd": "/w"})));
        let [Signal::Gate(g)] = &out[..] else { panic!("{out:?}") };
        assert_eq!((g.tool.as_str(), &g.input["command"]), ("exec_command", &json!("ls -l")));
        assert_eq!(
            lines(&mut d, Control::Decide { gate: g, decision: &Decision::Allow }),
            [json!({"id": 0, "result": {"decision": "accept"}})]
        );
        let out = d.decode(&ask(1, command, json!({"command": "ls", "threadId": "another"})));
        let [Signal::Gate(g)] = &out[..] else { panic!("{out:?}") };
        assert!(g.input["agent"].is_string());
        let no = lines(&mut d, Control::Decide { gate: g, decision: &Decision::Deny("use tmp".into()) });
        assert_eq!((&no[0]["result"]["decision"], &no[1]["method"]), (&json!("decline"), &json!("turn/steer")));
        // A patch whose changes nobody knows is not put before anybody.
        let patch = "item/fileChange/requestApproval";
        assert!(said(&d.decode(&ask(2, patch, json!({}))))[0]["error"].is_object());
        let begun = json!({"method": "item/started", "params": {"threadId": "t", "item": {"type": "fileChange", "id": "c2",
            "changes": [{"path": "/w/a", "kind": {"type": "add"}, "diff": "x\n"}]}}});
        d.decode(&begun.to_string());
        let out = d.decode(&ask(2, patch, json!({})));
        let [Signal::Gate(g)] = &out[..] else { panic!("{out:?}") };
        assert_eq!(g.input["changes"][0]["path"], "/w/a");
        // Not after its turn.
        d.decode(&over("interrupted", Value::Null));
        assert!(lines(&mut d, Control::Decide { gate: g, decision: &Decision::Allow }).is_empty());
        for other in
            ["item/permissions/requestApproval", "mcpServer/elicitation/request", "account/chatgptAuthTokens/refresh"]
        {
            assert!(said(&d.decode(&ask(7, other, json!({}))))[0]["error"].is_object(), "{other}");
        }
    }

    #[test]
    fn a_turn_is_steered_broken_off_and_ends_once() {
        let mut d = started();
        let steer = lines(&mut d, Control::Prompt("and this")).remove(0);
        assert_eq!(steer["params"]["expectedTurnId"], "t1");
        // It was over by then: what was said begins the next.
        let out = d.decode(&json!({"id": steer["id"], "error": {"message": "no active turn"}}).to_string());
        assert_eq!(said(&out)[0]["method"], "turn/start");
        // Broken off before it began, it is as soon as it does.
        assert!(lines(&mut d, Control::Interrupt).is_empty());
        let out = d.decode(r#"{"method": "turn/started", "params": {"threadId": "t", "turn": {"id": "t2"}}}"#);
        assert_eq!(said(&out)[0]["params"]["turnId"], "t2");
        d.decode(r#"{"method": "item/completed", "params": {"threadId": "t", "item": {"type": "agentMessage", "text": "done"}}}"#);
        assert_eq!(ends(&d.decode(&over("completed", Value::Null))), [(Reason::Done, Some("done".into()))]);
        let body = json!({"message": r#"{"error": {"message": "no such model"}}"#});
        assert_eq!(ends(&d.decode(&over("failed", body))), [(Reason::Error, Some("no such model".into()))]);
        let theirs = over("completed", Value::Null).replace(r#""t""#, r#""another""#);
        assert!(d.decode(&theirs).is_empty(), "an agent's own turn is none of the session's");
    }

    #[test]
    fn the_shell_around_a_command_is_left_out_where_it_is_plain() {
        assert_eq!(plain("/bin/zsh -lc 'a | b'"), "a | b");
        assert_eq!(plain("/bin/zsh -lc ls"), "ls");
        for whole in [r#"/bin/zsh -lc 'a '"'"'b'"'"''"#, "echo -lc 'x'", "/bin/zsh -lc \"$X\"", "/bin/zsh -lc 'a' 'b'"]
        {
            assert_eq!(plain(whole), whole);
        }
    }
}
