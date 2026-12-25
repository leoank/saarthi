//! `claude -p` with stream-json on both ends, one process for many turns. Control requests are the
//! SDK's (EXP-20261118-298ryc, EXP-20261209-m72qhj, EXP-20261209-m72qv9) and not documented.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::tasks;
use crate::fact::{Body, Mark, Reason, Status};
use crate::{Answer, Control, Driver, Sent, Signal};

/// What an answer is to be read as.
enum Asked {
    Mode(String),
    Output,
    Stop,
    Context,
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
        // How full the context is now, for the person (ADR-0061).
        let (_, context) =
            self.request(json!({"subtype": "get_context_usage", "detail": "summary"}), Some(Asked::Context));
        vec![fact(Body::Mark(end)), fact(Body::Status(Status::Idle)), Signal::Say(context)]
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
    fn encode(&mut self, control: Control) -> Result<Sent, String> {
        Ok(match control {
            Control::Prompt(text) => {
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
            "system" => {
                if let Some(news) = tasks::in_stream(&msg) {
                    return news.into_iter().map(|n| fact(Body::Task(n))).collect();
                }
                // `init` names the mode it starts in, `status` each change.
                msg["permissionMode"].as_str().map(|m| fact(Body::Mode(m.into()))).into_iter().collect()
            }
            "prompt_suggestion" => {
                vec![fact(Body::Suggestion(msg["suggestion"].as_str().unwrap_or_default().into()))]
            }
            // The account's windows, from the API's response headers (ADR-0042).
            "rate_limit_event" => vec![fact(Body::Windows(msg["rate_limit_info"].clone()))],
            _ => Vec::new(),
        }
    }
}
