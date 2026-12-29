//! `claude -p` with stream-json on both ends, one process for many turns. Control requests are the
//! SDK's (EXP-20261118-298ryc, EXP-20261209-m72qhj, EXP-20261209-m72qv9) and not documented.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{agents, commands, tasks};
use crate::fact::{Body, Mark, Reason, Status, Window};
use crate::{Answer, Answering, Control, Driver, Sent, Signal, Takes};

/// What an answer is to be read as.
enum Asked {
    Mode(String),
    Output,
    Stop,
    Context,
    Commands,
}

#[derive(Default)]
pub(super) struct Stream {
    count: u64,
    asked: HashMap<String, Asked>,
    /// An interrupt was sent for the running turn, so its error is that.
    interrupted: bool,
}

impl Stream {
    fn request(&mut self, request: Value, asked: Option<Asked>) -> (String, String) {
        self.count += 1;
        let id = format!("saarthi-{}", self.count);
        let line = json!({"type": "control_request", "request_id": id, "request": request}).to_string();
        if let Some(asked) = asked {
            self.asked.insert(id.clone(), asked);
        }
        (id, line)
    }

    fn ask(&mut self, request: Value, asked: Asked) -> Sent {
        let (id, line) = self.request(request, Some(asked));
        Sent { lines: vec![line], reply: Some(id) }
    }

    /// The end of a turn is its `result`, which comes after all of its lines.
    fn result(&mut self, msg: &Value) -> Vec<Signal> {
        let interrupted = std::mem::take(&mut self.interrupted);
        let reason = match (msg["subtype"].as_str(), msg["is_error"] == true) {
            (Some("error_during_execution"), _) if interrupted => Reason::Interrupted,
            (Some("success"), false) => Reason::Done,
            _ => Reason::Error,
        };
        let reply = msg["result"].as_str().map(str::to_string);
        let end = Mark::End { reason, reply, duration_ms: msg["duration_ms"].as_u64() };
        // A command that asked the model nothing began no turn, and whoever sent it waits for the end of one.
        let own = msg["num_turns"] == 0 && reason != Reason::Interrupted;
        let begins = own.then(|| fact(Body::Mark(Mark::Asked { id: String::new() })));
        // How full the context is now, for the person (ADR-0061).
        let (_, context) =
            self.request(json!({"subtype": "get_context_usage", "detail": "summary"}), Some(Asked::Context));
        let rests = Signal::Model(Answering::Rests);
        let ends = [fact(Body::Mark(end)), fact(Body::Status(Status::Idle)), Signal::Say(context)];
        std::iter::once(rests).chain(begins).chain(ends).collect()
    }

    fn answered(&mut self, r: &Value) -> Option<Signal> {
        let to = r["request_id"].as_str()?.to_string();
        let asked = self.asked.remove(&to)?;
        let (ok, body) = (r["subtype"] == "success", &r["response"]);
        if let Asked::Context = asked {
            let (used, max) = (body["totalTokens"].as_u64()?, body["maxTokens"].as_u64()?);
            let percentage = body["percentage"].as_f64().unwrap_or(0.0);
            return ok.then(|| fact(Body::Context { used, max, percentage }));
        }
        let result = if ok {
            Ok(match asked {
                Asked::Mode(wanted) => Answer::Mode(body["mode"].as_str().unwrap_or(&wanted).to_string()),
                Asked::Output => Answer::Output {
                    text: body["output"].as_str().unwrap_or_default().to_string(),
                    cut: body["truncated"] == true,
                },
                Asked::Commands => {
                    let mut all = commands::read(body);
                    all.retain(|c| !matches!(self.takes(&format!("/{}", c.name)), Takes::Never(_)));
                    Answer::Commands(all)
                }
                Asked::Stop | Asked::Context => Answer::Done,
            })
        } else {
            Err(r["error"].as_str().unwrap_or("the session refused it").to_string())
        };
        Some(Signal::Reply { to, result })
    }
}

fn fact(body: Body) -> Signal {
    Signal::Fact(body.into())
}

impl Driver for Stream {
    /// These begin another session in the same process, which has its own id and its own file ([[EXP-20261229-26appq]]):
    /// what is said from then on would be of a session that nobody here knows.
    fn takes(&self, prompt: &str) -> Takes {
        let name = prompt.split_whitespace().next().filter(|_| prompt.starts_with('/')).unwrap_or_default();
        if !["/clear", "/reset", "/new"].contains(&name) {
            return Takes::Now;
        }
        Takes::Never(format!("{name} would leave this session for a new one, so it was not sent: start a new session"))
    }

    fn encode(&mut self, control: Control) -> Result<Sent, String> {
        Ok(match control {
            Control::Prompt(text) => {
                if let Takes::Never(why) = self.takes(text) {
                    return Err(why);
                }
                let line = json!({"type": "user", "message": {"role": "user", "content": text}});
                Sent { lines: vec![line.to_string()], reply: None }
            }
            Control::Interrupt => {
                self.interrupted = true;
                Sent { lines: vec![self.request(json!({"subtype": "interrupt"}), None).1], reply: None }
            }
            // The next reply is the new model's, at the new effort.
            Control::Model { model, effort } => {
                let mut lines = Vec::new();
                if !model.is_empty() {
                    lines.push(self.request(json!({"subtype": "set_model", "model": model}), None).1);
                }
                if !effort.is_empty() {
                    let settings = json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": effort}});
                    lines.push(self.request(settings, None).1);
                }
                Sent { lines, reply: None }
            }
            Control::Mode(mode) => {
                self.ask(json!({"subtype": "set_permission_mode", "mode": mode}), Asked::Mode(mode.into()))
            }
            Control::TaskOutput(id) => self.ask(json!({"subtype": "get_task_output", "task_id": id}), Asked::Output),
            Control::StopTask(id) => self.ask(json!({"subtype": "stop_task", "task_id": id}), Asked::Stop),
            Control::Commands => self.ask(json!({"subtype": "initialize"}), Asked::Commands),
            Control::Decide { .. } => return Err("Claude Code asks by its hook, not in its stream".into()),
        })
    }

    fn decode(&mut self, line: &str) -> Vec<Signal> {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match msg["type"].as_str().unwrap_or_default() {
            "result" => self.result(&msg),
            "control_response" => self.answered(&msg["response"]).into_iter().collect(),
            "stream_event" if msg["parent_tool_use_id"].is_null() => {
                let over = msg["event"]["type"] == "message_stop";
                vec![Signal::Model(if over { Answering::Rests } else { Answering::Heard })]
            }
            "system" if msg["subtype"] == "api_retry" => {
                let status = msg["error_status"].as_u64().map(|s| format!("{s}: ")).unwrap_or_default();
                let why = match msg["error"].as_str() {
                    None | Some("unknown") if status.is_empty() => "it broke off".into(),
                    why => status + &why.unwrap_or_default().replace('_', " "),
                };
                vec![Signal::Model(Answering::Refused(why))]
            }
            // It thinks, and shows none of it.
            "system" if msg["subtype"] == "thinking_tokens" => vec![Signal::Model(Answering::Heard)],
            "system" if msg["subtype"] == "status" && msg["status"] == "requesting" => {
                vec![Signal::Model(Answering::Asked)]
            }
            "system" => {
                if let Some(news) = tasks::in_stream(&msg) {
                    let agents = agents::in_stream(&msg).map(|a| fact(Body::AtWork(a)));
                    return news.into_iter().map(|n| fact(Body::Task(n))).chain(agents).collect();
                }
                // `init` names the mode it starts in, `status` each change.
                msg["permissionMode"].as_str().map(|m| fact(Body::Mode(m.into()))).into_iter().collect()
            }
            "prompt_suggestion" => {
                vec![fact(Body::Suggestion(msg["suggestion"].as_str().unwrap_or_default().into()))]
            }
            // The account's windows, from the API's response headers (ADR-0042).
            "rate_limit_event" => vec![fact(Body::Windows(windows(&msg["rate_limit_info"])))],
            _ => Vec::new(),
        }
    }
}

/// The windows of a `rate_limit_event`'s `rate_limit_info`: `unifiedWindows`, each with `utilization` from
/// 0 to 1 and `resetsAt` in Unix seconds (EXP-20261016-rq1402).
pub fn windows(info: &Value) -> Vec<Window> {
    let window = |(name, w): (&String, &Value)| Window {
        name: name.clone(),
        used_pct: w["utilization"].as_f64().map(|u| (u * 1000.0).round() / 10.0),
        resets_s: w["resetsAt"].as_i64(),
    };
    info["unifiedWindows"].as_object().into_iter().flatten().map(window).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::Fact;

    fn facts(said: Vec<Signal>) -> Vec<Body> {
        said.into_iter()
            .filter_map(|s| if let Signal::Fact(Fact { body, .. }) = s { Some(body) } else { None })
            .collect()
    }

    /// The answer to a request, as claude writes it.
    fn answer(id: &str, response: Value) -> String {
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": response}})
            .to_string()
    }

    #[test]
    fn the_windows_of_an_account_are_read_from_its_headers() {
        let info = json!({"status": "allowed", "resetsAt": 1792255200, "rateLimitType": "five_hour",
            "unifiedWindows": {"five_hour": {"utilization": 0.39, "resetsAt": 1792255200}, "seven_day": {}}});
        let of = |name: &str, used_pct, resets_s| Window { name: name.into(), used_pct, resets_s };
        assert_eq!(windows(&info), [of("five_hour", Some(39.0), Some(1792255200)), of("seven_day", None, None)]);
        assert!(windows(&json!({"status": "allowed"})).is_empty());
    }

    #[test]
    fn a_reply_finds_what_was_asked_and_anothers_is_no_ones() {
        let mut d = Stream::default();
        let mode = d.encode(Control::Mode("plan")).unwrap().reply.unwrap();
        let output = d.encode(Control::TaskOutput("b1")).unwrap().reply.unwrap();
        let said = d.decode(&answer(&output, json!({"output": "tick", "truncated": true})));
        let result = Ok(Answer::Output { text: "tick".into(), cut: true });
        assert_eq!(said, [Signal::Reply { to: output, result }]);
        let refused =
            json!({"type": "control_response", "response": {"subtype": "error", "request_id": mode, "error": "no"}});
        assert_eq!(d.decode(&refused.to_string()), [Signal::Reply { to: mode.clone(), result: Err("no".into()) }]);
        assert_eq!(d.decode(&answer(&mode, json!({}))), [], "answered already");
        assert_eq!(d.decode(&answer("x", json!({}))), []);
    }

    #[test]
    fn its_commands_are_those_that_it_takes_here() {
        let mut d = Stream::default();
        let sent = d.encode(Control::Commands).unwrap();
        assert!(sent.lines[0].contains(r#""subtype":"initialize""#), "{sent:?}");
        let own = |name: &str| json!({"name": name, "description": "x", "builtin": true});
        let said = json!({"commands": [own("clear"), own("compact"), {"name": "new", "source": "user"}]});
        let to = sent.reply.unwrap();
        let [Signal::Reply { result: Ok(Answer::Commands(all)), .. }] = &d.decode(&answer(&to, said))[..] else {
            panic!("no list")
        };
        assert_eq!(all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["compact"], "what is refused is left out");
    }

    #[test]
    fn how_it_goes_with_the_model_is_told() {
        let mut s = Stream::default();
        let mut is = |line: Value| {
            let said = s.decode(&line.to_string()).into_iter();
            said.filter_map(|s| if let Signal::Model(is) = s { Some(is) } else { None }).collect::<Vec<_>>()
        };
        let event =
            |kind: &str, of: Value| json!({"type": "stream_event", "event": {"type": kind}, "parent_tool_use_id": of});
        assert_eq!(is(json!({"type": "system", "subtype": "status", "status": "requesting"})), [Answering::Asked]);
        let again = |status: Value, error: &str| json!({"type": "system", "subtype": "api_retry", "error_status": status, "error": error});
        assert_eq!(is(again(json!(429), "rate_limit")), [Answering::Refused("429: rate limit".into())]);
        assert_eq!(is(again(json!(null), "unknown")), [Answering::Refused("it broke off".into())]);
        for kind in ["message_start", "ping", "content_block_delta"] {
            assert_eq!(is(event(kind, json!(null))), [Answering::Heard]);
        }
        assert_eq!(is(json!({"type": "system", "subtype": "thinking_tokens"})), [Answering::Heard]);
        assert_eq!(is(event("message_stop", json!(null))), [Answering::Rests]);
        assert_eq!(is(event("message_start", json!("toolu_1"))), [], "an agent's, while the session waits for it");
        assert_eq!(is(json!({"type": "result", "subtype": "success"})), [Answering::Rests]);
    }

    #[test]
    fn a_result_ends_the_turn_and_has_the_context_asked_for() {
        let mut d = Stream::default();
        let mut said = d.decode(r#"{"type":"result","subtype":"success","result":"done","duration_ms":5}"#);
        let Some(Signal::Say(ask)) = said.pop() else { panic!("{said:?}") };
        let end = Mark::End { reason: Reason::Done, reply: Some("done".into()), duration_ms: Some(5) };
        assert_eq!(facts(said), [Body::Mark(end), Body::Status(Status::Idle)]);
        let ask: Value = serde_json::from_str(&ask).unwrap();
        assert_eq!(ask["request"]["subtype"], "get_context_usage");
        let full = json!({"totalTokens": 16804, "maxTokens": 1_000_000, "percentage": 2});
        let context = Body::Context { used: 16804, max: 1_000_000, percentage: 2.0 };
        assert_eq!(facts(d.decode(&answer(ask["request_id"].as_str().unwrap(), full))), [context]);
    }

    /// The same words from claude, told apart by whether anyone interrupted it.
    #[test]
    fn a_turn_cut_short_was_interrupted_only_if_someone_did() {
        let mut d = Stream::default();
        let reason = |d: &mut Stream, line: &str| match facts(d.decode(line)).remove(0) {
            Body::Mark(Mark::End { reason, .. }) => reason,
            other => panic!("{other:?}"),
        };
        let cut = r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#;
        assert_eq!(reason(&mut d, cut), Reason::Error);
        d.encode(Control::Interrupt).unwrap();
        assert_eq!(reason(&mut d, cut), Reason::Interrupted);
        assert_eq!(reason(&mut d, r#"{"type":"result","subtype":"success","is_error":true}"#), Reason::Error);
    }

    #[test]
    fn a_switch_is_a_request_for_the_model_and_one_for_the_effort() {
        let lines = |model, effort| Stream::default().encode(Control::Model { model, effort }).unwrap().lines;
        assert!(lines("", "").is_empty());
        let both = lines("haiku", "low");
        assert!(both[0].contains(r#""subtype":"set_model""#) && both[1].contains(r#""effortLevel":"low""#), "{both:?}");
    }

    /// `/compact` and the others that it does itself ask the model for no turn ([[EXP-20261229-26appq]]).
    #[test]
    fn a_command_that_is_no_turn_is_waited_for_as_one() {
        let marks = |line: Value| {
            let said = Stream::default().decode(&line.to_string());
            let mark = |s| match s {
                Signal::Fact(f) => {
                    if let Body::Mark(m) = f.body {
                        Some(m)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            said.into_iter().filter_map(mark).collect::<Vec<_>>()
        };
        let result = |turns| json!({"type": "result", "subtype": "success", "is_error": false, "result": "x", "num_turns": turns});
        assert!(matches!(&marks(result(0))[..], [Mark::Asked { .. }, Mark::End { reason: Reason::Done, .. }]));
        assert!(matches!(&marks(result(1))[..], [Mark::End { .. }]));
    }

    #[test]
    fn a_command_that_would_leave_the_session_is_not_sent() {
        let mut d = Stream::default();
        for no in ["/clear", "/reset now", "/new"] {
            assert!(d.encode(Control::Prompt(no)).is_err(), "{no}");
        }
        for yes in ["/compact", "/clearly", "/etc/hosts is wrong", " /clear", "clear /new"] {
            assert_eq!(d.encode(Control::Prompt(yes)).unwrap().lines.len(), 1, "{yes}");
        }
    }
}
