//! `saarthi mcp`: an MCP server on stdin and stdout, a JSON-RPC message a line, for an agent that starts sessions and works with
//! them.
//!
//! To the hub it is the client whose token it has, or the session that it was started in, and may do no more. Within that it keeps itself to the sessions that it
//! started, which have its label, unless it was started to see all; that and what else it leaves out is no wall, as an agent
//! with a shell has the token too, but keeps one that goes by its tools out of its owner's other work.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use saarthi_client::{Failure, Hub, On, Session, Waited, v2};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use super::args::{Mcp, said};
use super::{Broken, Did, code, forms, run};

/// Those of the protocol that this speaks, the newest first: in all of them its few messages are the same.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The label by which it knows its sessions.
const LABEL: &str = "mcp";

/// How long `wait` waits when nothing is said, and at most: whoever calls a tool has a limit of its own.
const WAITS: u64 = 60;
const LONGEST: u64 = 3600;

/// Of a text that a tool wrote or was given: a file that was read whole would fill the reader's context.
const MOST: usize = 2000;

/// Of what the session said, which is why it is read.
const MOST_SAID: usize = 20_000;

/// How long the hub may take to say that it is there.
const HEARS: Duration = Duration::from_secs(5);

struct Server {
    hub: Hub,
    /// Its sessions' label; none when it sees all.
    own: Option<String>,
    name: String,
    /// Who it is to the hub.
    launcher: String,
    /// Whether that is a session, which starts others as it is itself.
    in_a_session: bool,
    decide: bool,
    auto: bool,
    bypass: bool,
    profile: Option<String>,
}

pub async fn serve(args: Mcp) -> Did {
    let name = match args.name {
        Some(n) => n,
        None => {
            let dir = std::env::current_dir().map_err(|e| Broken::usage(format!("this directory: {e}")))?;
            format!("{}:{}", host(), dir.display())
        }
    };
    let hub = run::hub(args.hub).await?;
    let launcher = hub.hello().await?.you.unwrap_or_default().launcher;
    let server = Arc::new(Server {
        hub,
        own: (!args.every_session).then(|| name.clone()),
        name,
        in_a_session: launcher.starts_with(run::SESSIONS),
        launcher,
        decide: args.decide,
        auto: args.auto,
        bypass: args.bypass,
        profile: said(args.profile),
    });
    let (tx, mut rx) = mpsc::channel::<Value>(16);
    let writes = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(m) = rx.recv().await {
            let line = forms::json(&m) + "\n";
            if out.write_all(line.as_bytes()).await.is_err() || out.flush().await.is_err() {
                return;
            }
        }
    });
    let (mut stdin, mut line) = (BufReader::new(tokio::io::stdin()), Vec::new());
    // The calls at work, by the ids they came with: a wait may be long, and is called off.
    let mut calls: HashMap<String, tokio::task::AbortHandle> = HashMap::new();
    loop {
        line.clear();
        // Read as bytes: a line that is no text is no reason to stop.
        if !stdin.read_until(b'\n', &mut line).await.is_ok_and(|n| n > 0) {
            break;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let Ok(m) = serde_json::from_slice::<Value>(&line) else {
            let _ =
                tx.send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "no JSON"}})).await;
            continue;
        };
        let method = m["method"].as_str().unwrap_or_default().to_string();
        let Some(id) = m.get("id").filter(|id| !id.is_null()).cloned() else {
            if method == "notifications/cancelled"
                && let Some(call) = calls.remove(&m["params"]["requestId"].to_string())
            {
                call.abort();
            }
            continue;
        };
        if method.is_empty() {
            // An answer to something that was never asked, or no message at all.
            continue;
        }
        calls.retain(|_, call| !call.is_finished());
        let (server, tx, key) = (server.clone(), tx.clone(), id.to_string());
        let task = tokio::spawn(async move {
            let answer = match server.answers(&method, m["params"].clone()).await {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err((code, message)) => {
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
                }
            };
            let _ = tx.send(answer).await;
        });
        calls.insert(key, task.abort_handle());
    }
    // Whoever called has gone: what it waited for goes on by itself.
    calls.into_values().for_each(|c| c.abort());
    drop(tx);
    let _ = writes.await;
    Ok(code::DONE)
}

fn host() -> String {
    let mut name = [0u8; 256];
    // SAFETY: it writes within what it is given, and the last byte stays 0.
    unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) };
    let end = name.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&name[..end]).into_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    node: String,
    dir: String,
    prompt: Option<String>,
    #[serde(default)]
    create: bool,
    mode: Option<String>,
    model: Option<String>,
    account: Option<String>,
    profile: Option<String>,
    request_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Send {
    session: String,
    prompt: String,
    #[serde(default)]
    when: When,
    request_id: Option<String>,
}

#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum When {
    #[default]
    Now,
    Queued,
    Interrupt,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wait {
    session: String,
    after: Option<String>,
    timeout_s: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Show {
    session: String,
    last: Option<u32>,
    agent: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ls {
    #[serde(default)]
    what: What,
    #[serde(default)]
    all: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    #[default]
    Sessions,
    Nodes,
    Requests,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    session: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decide {
    request: String,
    #[serde(default)]
    message: String,
}

impl Server {
    async fn answers(&self, method: &str, params: Value) -> Result<Value, (i32, String)> {
        match method {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let version = VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "saarthi", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": self.instructions(),
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tools()})),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                if !self.tools().iter().any(|t| t["name"] == name) {
                    return Err((-32602, format!("there is no tool {name:?}")));
                }
                let args = params.get("arguments").filter(|a| !a.is_null()).cloned().unwrap_or(json!({}));
                let (form, failed) = match self.call(name, args).await {
                    Ok(form) => (form, false),
                    Err(e) => (json!(forms::Failed { error: *e.why }), true),
                };
                let text = form.to_string();
                Ok(json!({"content": [{"type": "text", "text": text}], "structuredContent": form, "isError": failed}))
            }
            _ => Err((-32601, format!("there is no method {method:?}"))),
        }
    }

    fn instructions(&self) -> String {
        let whose = match self.own {
            Some(_) => "You see and steer the sessions that you started here, and no others.",
            None => "You see every session that this client may, others' too: steer none that you were not asked to.",
        };
        let itself = match self.in_a_session {
            true => {
                " You run in a session yourself: one that you start runs on your machine, in your mode, profile and account, so \
                 leave those out; and what it asks, a person answers."
            }
            false => "",
        };
        format!(
            "Sessions of a coding agent on the machines of a saarthi hub. `ls` with `what: nodes` says where one may start. \
             `start` gives a session and a cursor; `wait` with that cursor gives its reply, or says that it is still at it, and \
             then `wait` again with the new cursor. A session that waits for a person is told of as a `request`. {whose}{itself}"
        )
    }

    fn tools(&self) -> Vec<Value> {
        let tool = |name: &str, about: &str, reads: bool, needs: &[&str], of: Value| {
            json!({
                "name": name,
                "description": about,
                "inputSchema": {"type": "object", "properties": of, "required": needs, "additionalProperties": false},
                "annotations": {"readOnlyHint": reads},
            })
        };
        let text = |about: &str| json!({"type": "string", "description": about});
        let session = || text("Its id, s_…");
        let usual = if self.in_a_session { "your own, and no other," } else { "manual, which asks," };
        let mode = format!("The permission mode: {}; {usual} when not given", self.modes().join(", "));
        let again = || text("An id of your own for this call: made again with it within a day, it is done once");
        let profile = match &self.profile {
            Some(p) => format!("The launch profile: {p}, and no other"),
            None => "A launch profile of the node's, as a sandbox".into(),
        };
        let mut all = vec![
            tool(
                "ls",
                "Lists the live sessions, the nodes where one may start, or what waits for a person.",
                true,
                &[],
                json!({
                    "what": {"type": "string", "enum": ["sessions", "nodes", "requests"]},
                    "all": {"type": "boolean", "description": "The sessions that ended too, the latest 50"},
                }),
            ),
            tool(
                "start",
                "Starts a session of a coding agent on a node. Answers at once with its id and a cursor for `wait`.",
                false,
                &["node", "dir"],
                json!({
                    "node": text("By its name or id"),
                    "dir": text("On the node, under one of its spawn_roots. From a session in a sandbox only that one's own directory, or one below it"),
                    "prompt": text("What it is to do; without one it waits for `send`"),
                    "create": {"type": "boolean", "description": "Make the directory if it is not there"},
                    "mode": text(&mode),
                    "model": text("As opus, sonnet; the account's when not given"),
                    "account": text("One of the hub's accounts; the node's when not given"),
                    "profile": text(&profile),
                    "request_id": again(),
                }),
            ),
            tool(
                "send",
                "Sends a prompt to a session. Answers at once with a cursor for `wait`. A queued prompt has none: `wait` cannot tell \
                 which turn will be its, and gives the next that is over.",
                false,
                &["session", "prompt"],
                json!({
                    "session": session(),
                    "prompt": text("What to say"),
                    "when": {
                        "type": "string", "enum": ["now", "queued", "interrupt"],
                        "description": "now: one at work takes it at its next step; queued: once it is idle; interrupt: in place of what it does",
                    },
                    "request_id": again(),
                }),
            ),
            tool(
                "wait",
                "Waits until a session's turn is over and gives its reply; or the request, when it waits for a person; or \
                 {\"at_work\": true}, when the time is over: call it again, with the cursor that it gives.",
                true,
                &["session"],
                json!({
                    "session": session(),
                    "after": text("The cursor that start, send or wait gave"),
                    "timeout_s": {"type": "integer", "minimum": 0, "maximum": LONGEST, "description": format!("{WAITS} when not given")},
                }),
            ),
            tool(
                "show",
                &format!(
                    "What was said and done in a session, the latest last. What a tool took and gave is cut at {MOST} characters, \
                     and what was said at {MOST_SAID}: a cut text ends with how much more there is."
                ),
                true,
                &["session"],
                json!({
                    "session": session(),
                    "last": {"type": "integer", "minimum": 1, "description": "So many lines of its transcript; 20 when not given"},
                    "agent": text("The conversation of one of its agents, by its id"),
                }),
            ),
            tool(
                "interrupt",
                "Breaks off what a session does. It stays, and takes another prompt.",
                false,
                &["session"],
                json!({"session": session()}),
            ),
        ];
        if self.decide {
            let request = || text("Its id, as `ls` with `what: requests` or `wait` gives it");
            all.push(tool("allow", "Lets a held call go on.", false, &["request"], json!({"request": request()})));
            let of = json!({"request": request(), "message": text("The session's agent reads it")});
            all.push(tool("deny", "Refuses a held call.", false, &["request"], of));
        }
        all
    }

    async fn call(&self, name: &str, args: Value) -> Result<Value, Broken> {
        fn of<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, Broken> {
            serde_json::from_value(args).map_err(|e| Broken::usage(e.to_string()))
        }
        match name {
            "ls" => self.ls(of(args)?).await,
            "start" => self.start(of(args)?).await,
            "send" => {
                let args: Send = of(args)?;
                filled("prompt", Some(&args.prompt))?;
                filled("request_id", args.request_id.as_ref())?;
                let mut s = self.session(&args.session).await?;
                let mut send = s.send(args.prompt);
                if let Some(id) = args.request_id {
                    send = send.request_id(id);
                }
                let sent = match args.when {
                    When::Now => send,
                    When::Queued => send.queued(),
                    When::Interrupt => send.after_interrupt(),
                }
                .await?;
                Ok(json!(forms::Sent {
                    session: s.id().into(),
                    note: forms::some(&sent.note),
                    // It is of now, before that prompt has a turn.
                    cursor: forms::cursor(s.place()).filter(|_| sent.queued.is_none()),
                    queued: sent.queued,
                }))
            }
            "wait" => self.wait(of(args)?).await,
            "show" => {
                let args: Show = of(args)?;
                let mut read = self.session(&args.session).await?.events().last(args.last.unwrap_or(20));
                if let Some(a) = said(args.agent) {
                    read = read.agent(a);
                }
                let all = run::items(read).await?;
                let items: Vec<_> = all.into_iter().map(|(i, time, at)| short(forms::item(i, time, &at))).collect();
                Ok(json!(forms::Items { items }))
            }
            "interrupt" => {
                let args: One = of(args)?;
                self.session(&args.session).await?.interrupt().await?;
                Ok(json!(forms::done("")))
            }
            "allow" | "deny" => {
                let args: Decide = of(args)?;
                self.may_decide(&args.request).await?;
                match name {
                    "allow" => self.hub.allow(&args.request).await?,
                    _ => self.hub.deny(&args.request, &args.message).await?,
                }
                Ok(json!(forms::done("")))
            }
            _ => unreachable!("it is one of the tools"),
        }
    }

    /// The permission modes in which it starts sessions: none that asks less than a person expects, but by their own word.
    fn modes(&self) -> Vec<&'static str> {
        let mut modes = vec!["manual", "acceptEdits", "plan", "dontAsk"];
        modes.extend((self.auto || self.bypass).then_some("auto"));
        modes.extend(self.bypass.then_some("bypassPermissions"));
        modes
    }

    /// Which sessions it is held to.
    fn filter(&self) -> v2::Filter {
        match &self.own {
            Some(name) => v2::Filter {
                launched_by: "me".into(),
                labels: [(LABEL.to_string(), name.clone())].into(),
                ..Default::default()
            },
            None => Default::default(),
        }
    }

    /// The session, if it is one of those.
    async fn session(&self, id: &str) -> Result<Session, Broken> {
        let s = self.hub.session(id);
        let Some(own) = &self.own else { return Ok(s) };
        let is = s.get().await?;
        // As which session it calls may change while it runs, as with `/clear`, and none is shown another's.
        if (self.in_a_session || is.launched_by == self.launcher)
            && is.labels.get(LABEL).is_some_and(|l| l.value == *own)
        {
            return Ok(s);
        }
        let message = format!(
            "{id} was not started here: this server keeps to its own sessions, unless whoever set it up starts it with \
             --every-session"
        );
        Err(Broken::new("refused", message, code::REFUSED))
    }

    async fn may_decide(&self, request: &str) -> Result<(), Broken> {
        if self.own.is_none() || self.hub.requests(self.filter()).await?.iter().any(|r| r.id == request) {
            return Ok(());
        }
        let message = format!("no session that was started here has an open request {request}");
        Err(Failure::NotFound { message }.into())
    }

    async fn ls(&self, args: Ls) -> Result<Value, Broken> {
        Ok(match args.what {
            What::Nodes => {
                let nodes = self.hub.nodes().await?.into_iter().map(Into::into).collect();
                json!(forms::Nodes { nodes })
            }
            What::Requests => {
                let requests = self.hub.requests(self.filter()).await?.into_iter().map(Into::into).collect();
                json!(forms::Requests { requests })
            }
            What::Sessions => {
                let life = if args.all { v2::Life::Both } else { v2::Life::Live };
                let of = v2::Filter { life: life.into(), ..self.filter() };
                let names = run::names(&self.hub).await?;
                let (all, more) = run::sessions(&self.hub, of, 50).await?;
                let sessions = all
                    .into_iter()
                    .map(|s| {
                        let node = names.get(&s.node).cloned();
                        forms::session(s, node.as_deref())
                    })
                    .collect();
                json!(forms::Sessions { sessions, more })
            }
        })
    }

    async fn start(&self, args: Start) -> Result<Value, Broken> {
        // What is not said would be its person's own setting, which may be the one that asks for nothing; or of a session the
        // mode that it is in.
        let usual = if self.in_a_session { "" } else { "manual" };
        let mode = said(args.mode).map_or(usual.into(), |m| forms::mode(&m));
        if !mode.is_empty() && !self.modes().contains(&mode.as_str()) {
            let flag = match mode.as_str() {
                "auto" => ", unless whoever set this server up starts it with --auto",
                "bypassPermissions" => ", unless whoever set this server up starts it with --bypass",
                _ => "",
            };
            let message =
                format!("the mode {mode} is not offered here{flag}: it is one of {}", self.modes().join(", "));
            return Err(Broken::new("refused", message, code::REFUSED));
        }
        filled("prompt", args.prompt.as_ref())?;
        filled("request_id", args.request_id.as_ref())?;
        let profile = said(args.profile);
        if let (Some(only), Some(asked)) = (&self.profile, &profile)
            && only != asked
        {
            let message = format!("sessions start in the profile {only} here, and in no other");
            return Err(Broken::new("refused", message, code::REFUSED));
        }
        let mut start = self.hub.start(On::node(args.node).dir(args.dir)).mode(mode).label(LABEL, &self.name);
        if let Some(p) = args.prompt {
            start = start.prompt(p);
        }
        if args.create {
            start = start.create();
        }
        if let Some(m) = said(args.model) {
            start = start.model(m);
        }
        if let Some(a) = said(args.account) {
            start = start.account(a);
        }
        if let Some(p) = self.profile.clone().or(profile) {
            start = start.profile(p);
        }
        if let Some(id) = args.request_id {
            start = start.request_id(id);
        }
        Ok(json!(forms::started(&start.await?)))
    }

    async fn wait(&self, args: Wait) -> Result<Value, Broken> {
        let after = said(args.after).as_deref().map(forms::place).transpose()?;
        let mut s = self.session(&args.session).await?;
        if let Some(after) = after {
            s = s.after(after);
        }
        let time = Duration::from_secs(args.timeout_s.unwrap_or(WAITS).min(LONGEST));
        let waited = tokio::time::timeout(time, s.wait_or_asked()).await;
        Ok(match waited {
            Err(_) => {
                // Of a hub that is not there nobody can say so.
                if !matches!(tokio::time::timeout(HEARS, s.get()).await, Ok(Ok(_))) {
                    let words =
                        "no answer in time: the hub is not heard, so how the session stands is not known".to_string();
                    return Err(Broken::from(Failure::Unreached { message: words }).of(&s));
                }
                json!(forms::AtWork { session: s.id().into(), at_work: true, cursor: forms::cursor(s.place()) })
            }
            Ok(Err(e)) => return Err(Broken::from(e).of(&s)),
            Ok(Ok(Waited::Turn(t))) => json!(forms::turn(&s, t)),
            Ok(Ok(Waited::Asked(r))) => {
                json!(forms::Asked { session: s.id().into(), request: r.into(), cursor: forms::cursor(s.place()) })
            }
        })
    }
}

/// What is there has to say something: whether nothing was meant, or something is missing, only the caller knows.
fn filled(what: &str, given: Option<&String>) -> Result<(), Broken> {
    match given.is_some_and(|g| g.trim().is_empty()) {
        true => Err(Broken::usage(format!("the {what} is empty: say one, or leave it out"))),
        false => Ok(()),
    }
}

/// The item with its long texts cut.
fn short(mut i: forms::Item) -> forms::Item {
    let cut = |text: &mut Option<String>, most: usize| {
        if let Some(t) = text
            && let Some((at, _)) = t.char_indices().nth(most)
        {
            let left = t[at..].chars().count();
            t.truncate(at);
            t.push_str(&format!("… ({left} characters more)"));
        }
    };
    if let Some(t) = &mut i.tool {
        [&mut t.input, &mut t.detail, &mut t.diff, &mut t.output].into_iter().for_each(|t| cut(t, MOST));
    }
    cut(&mut i.text, if i.role.as_deref() == Some("assistant") { MOST_SAID } else { MOST });
    i
}
