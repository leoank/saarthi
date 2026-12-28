//! The real Pi under an account at a server of somebody's own (ADR-0108), from a client through a hub and a node and back, on the
//! host and in a sandbox. What stands in is the server: it speaks OpenAI's completions as vLLM does, and wants a key that only
//! the hub has. The sandbox is tried where one can start; with `SAARTHI_BOXES` it has to.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::response::{IntoResponse, Response};
use common::{HubProc, app, free, linked, write_program};
use saarthi_client::facts::{Event, Reason, fact::Body};
use saarthi_client::{Failure, Hub, On, Start, Waited, v2};
use saarthi_node::containment::Profiles;
use saarthi_node::node::{Machine, Node, Options, Tuning};
use saarthi_node::unanswered::Limits;
use serde_json::{Value, json};

const KEY: &str = "the-owners-key-0123456789";
/// What the person's own Pi has for a server of the same name, which is to go nowhere.
const MINE: &str = "the-persons-own-0123";
const MODEL: &str = "qwen4-35b-a3b";

#[derive(Default, Clone)]
struct Server(Arc<Mutex<Vec<(String, Value)>>>);

/// Answers the last prompt with `did: <it>`, or by a call of `bash` where it says `run <command>`, once. The first word may have
/// it misbehave.
async fn answers(State(seen): State<Server>, req: Request) -> Response {
    let (head, body) = req.into_parts();
    let body = axum::body::to_bytes(body, 1 << 26).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    let all = format!("{} {} {:?}", head.method, head.uri, head.headers);
    seen.0.lock().unwrap().push((all, body.clone()));
    if head.headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(&format!("Bearer {KEY}")) {
        return (axum::http::StatusCode::UNAUTHORIZED, format!("no, not {:?}", head.headers)).into_response();
    }
    let messages = body["messages"].as_array().unwrap();
    let text = |m: &Value| match &m["content"] {
        Value::String(s) => s.clone(),
        parts => parts.as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect(),
    };
    let last = messages.last().unwrap();
    let said = text(last);
    let piece = |delta: Value, end: Option<&str>| {
        json!({"id": "c", "object": "chat.completion.chunk", "model": MODEL,
            "choices": [{"index": 0, "delta": delta, "finish_reason": end}]})
    };
    if last["role"] == "user" && said.starts_with("slow") {
        tokio::time::sleep(Duration::from_secs(22)).await;
    }
    let mut out = vec![piece(json!({"role": "assistant", "content": ""}), None)];
    if last["role"] == "user" && said.starts_with("wrong-key") {
        return (axum::http::StatusCode::UNAUTHORIZED, format!("Incorrect key: {KEY}")).into_response();
    }
    if let (true, Some(command)) = (last["role"] == "user", said.strip_prefix("run ")) {
        let call = json!({"command": command}).to_string();
        let call =
            json!({"index": 0, "id": "call_1", "type": "function", "function": {"name": "bash", "arguments": call}});
        out.push(piece(json!({"tool_calls": [call]}), None));
        out.push(piece(json!({}), Some("tool_calls")));
    } else {
        let said = if said.starts_with("show-key") { KEY.to_string() } else { said };
        for word in ["did: ".to_string()].into_iter().chain(said.split_inclusive(' ').map(String::from)) {
            out.push(piece(json!({"content": word}), None));
        }
        out.push(piece(json!({}), Some("stop")));
    }
    out.push(json!({"id": "c", "model": MODEL, "choices": [], "usage": {"prompt_tokens": 130, "completion_tokens": 7,
        "prompt_tokens_details": {"cached_tokens": 30}}}));
    let text = out.iter().map(|v| format!("data: {v}\n\n")).collect::<String>() + "data: [DONE]\n\n";
    ([("content-type", "text/event-stream"), ("x-of-the-server", "its own")], text).into_response()
}

struct Laptop {
    home: PathBuf,
    addr: String,
    server: Server,
    hub: Option<HubProc>,
    node: Option<Node>,
    _tmp: tempfile::TempDir,
}

fn can_box() -> bool {
    if std::env::var_os("SAARTHI_BOXES").is_some() {
        return true;
    }
    if cfg!(target_os = "linux") {
        return saarthi_node::containment::bubblewrap::ready(saarthi_node::containment::Network::Open).is_ok();
    }
    // Not inside another one, as a Nix build is.
    let denies = "(version 1)(deny default)(allow process*)(allow file-read*)";
    let tried = Command::new("/usr/bin/sandbox-exec").args(["-p", denies, "/usr/bin/true"]).status();
    tried.is_ok_and(|s| s.success())
}

async fn soon<T>(what: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(60), what).await.expect("it took too long")
}

impl Laptop {
    async fn start(tmp: tempfile::TempDir) -> Self {
        let home = tmp.path().canonicalize().unwrap();
        for d in ["work/app", "bin", ".pi/agent"] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        let server = Server::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let routes = axum::Router::new().fallback(answers).with_state(server.clone());
        tokio::spawn(async move { axum::serve(listener, routes).await });
        // The person's own has another address and key by the same name, which nothing is to be asked by.
        let own = json!({"providers": {"qwen": {"baseUrl": format!("http://{at}/v1"), "apiKey": MINE, "api": "openai-completions",
            "headers": {"x-mine": MINE}, "models": [{"id": MODEL, "contextWindow": 1000}]}}});
        std::fs::write(home.join(".pi/agent/models.json"), own.to_string()).unwrap();
        let real = std::env::var("SAARTHI_TEST_PI").expect("the dev shell and the check name it");
        let agent = home.join(".pi/agent");
        write_program(
            home.join("bin/pi"),
            format!(
                "#!/bin/sh\nexport PI_CODING_AGENT_DIR=\"${{PI_CODING_AGENT_DIR:-{}}}\"\nexec '{real}' \"$@\"\n",
                agent.display()
            ),
        );
        std::fs::write(
            home.join("servers.toml"),
            format!(
                "[qwen]\naddress = \"http://{at}/v1\"\n[qwen.models.{MODEL}]\ncontext = 100000\noutput = 4000\n\
                 efforts = {{ off = \"none\", high = \"high\" }}\n"
            ),
        )
        .unwrap();
        let mut laptop = Self { home, addr: free(), server, hub: None, node: None, _tmp: tmp };
        laptop.hub_starts();
        laptop.node = Some(Node::start(laptop.options()).await.unwrap());
        linked(&app(&laptop.addr)).await;
        soon(async {
            while !app(&laptop.addr).nodes().await.unwrap()[0].harnesses.iter().any(|h| h.name == "pi") {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        laptop
    }

    fn hub_starts(&mut self) {
        let tokens = |text| saarthi_hub::tokens::Tokens::parse(text).unwrap();
        let accounts = format!("work t-work\nmine qwen {KEY}\nother qwen another-key-9\ntheirs openai sk-x\n");
        let cfg = saarthi_hub::config::Config {
            accounts: saarthi_hub::accounts::Accounts::parse(&accounts).unwrap(),
            servers: saarthi_hub::servers::Servers::read(&self.home.join("servers.toml")).unwrap(),
            quiet: Some(Default::default()),
            ..saarthi_hub::config::Config::new(
                self.home.join("hub.db"),
                tokens("test-node t-node\n"),
                tokens("test-client t-client\n"),
            )
        };
        self.hub = Some(HubProc::start_as(cfg, &self.addr, None).0);
    }

    fn options(&self) -> Options {
        let home = &self.home;
        let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path: Vec<_> = std::env::split_paths(&path).map(|d| format!("{:?}", d.to_string_lossy())).collect();
        let profiles = format!(
            "[profiles.box]\nbackend = \"{backend}\"\nstate_dir = \"~/st\"\nnetwork = \"none\"\nreadonly = [\"~/bin\"]\npath = [\"~/bin\", {}]\n",
            path.join(", ")
        );
        Options {
            hub: Some(saarthi_node::node::Hub::direct(format!("http://{}", self.addr), "t-node".to_string())),
            claude: "no claude here".into(),
            spawn_roots: vec![home.join("work")],
            profiles: Profiles::parse(&profiles, home).unwrap(),
            tuning: Tuning {
                shell: "/bin/sh".into(),
                transcript_poll: Duration::from_millis(20),
                quiet: Limits { nothing: Duration::from_secs(7), ..Default::default() },
                ..Default::default()
            },
            machine: Some(Machine { pi: home.join("bin/pi").to_string_lossy().into_owned(), ..Machine::of(home) }),
            ..Options::new("test-node", home.join("state"))
        }
    }

    fn starts(&self, prompt: &str) -> Start {
        let on = On::node("test-node").dir(self.home.join("work/app").to_string_lossy());
        app(&self.addr).start(on).harness("pi").account("mine").prompt(prompt)
    }

    /// What the server was asked, all of it, and how often.
    fn asked(&self) -> (String, usize) {
        let all = self.server.0.lock().unwrap();
        (all.iter().map(|(head, body)| format!("{head} {body}\n")).collect(), all.len())
    }

    async fn stop(mut self) {
        self.node.take().unwrap().stop().await;
        self.hub.take().unwrap().stop();
    }
}

/// A file somewhere below `dir` that has `text` in it.
fn has(dir: &Path, text: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| match e.file_type() {
        Ok(t) if t.is_dir() => has(&e.path(), text),
        Ok(t) if t.is_file() => {
            let read = std::fs::read(e.path()).unwrap_or_default();
            read.windows(text.len()).any(|w| w == text.as_bytes()).then(|| e.path())
        }
        _ => None,
    })
}

async fn a_session(laptop: &Laptop, profile: &str) {
    let on = |s: Start| if profile.is_empty() { s } else { s.profile(profile) };
    let hub: Hub = app(&laptop.addr);
    let mut s = soon(on(laptop.starts("hello there")).into_future()).await.unwrap();
    let turn = soon(s.wait()).await.unwrap();
    assert_eq!((turn.end, turn.reply.as_str()), (Reason::Done, "did: hello there"), "{profile}");
    let is = s.get().await.unwrap();
    assert_eq!((is.account.as_str(), is.model.as_str()), ("mine", &*format!("qwen/{MODEL}")));
    let (asked, _) = laptop.asked();
    assert!(asked.contains("POST /v1/chat/completions") && asked.contains(KEY), "{asked}");
    let heads = laptop.server.0.lock().unwrap().iter().map(|(head, _)| head.clone()).collect::<String>();
    assert!(!asked.contains(MINE) && !heads.contains("saarthi"), "nothing of the person's, nor of ours: {heads}");

    // A call is a person's to allow, as anywhere.
    soon(s.send("run echo made > made; echo it is made").into_future()).await.unwrap();
    let Waited::Asked(r) = soon(s.wait_or_asked()).await.unwrap() else { panic!("it was not asked") };
    assert!(r.tool.unwrap().input.contains("echo made"));
    hub.allow(&r.id).await.unwrap();
    assert_eq!(soon(s.wait()).await.unwrap().end, Reason::Done);
    assert!(laptop.home.join("work/app/made").exists());

    // What the server says of the key goes no further, nor the key where it is said.
    for (prompt, reply) in [("wrong-key", "does not take the key of the account mine"), ("show-key", "did: ****")] {
        soon(s.send(prompt).into_future()).await.unwrap();
        let turn = soon(s.wait()).await.unwrap();
        assert!(turn.reply.contains(reply) || turn.error.contains(reply), "{prompt}: {turn:?}");
    }
    // A model of nobody's, by name.
    let other = v2::SetModelRequest { session: s.id().into(), model: "qwen/no-such".into(), ..Default::default() };
    let e = hub.ask(other, |c, r| async move { c.sessions().set_model(r).await }).await.unwrap_err();
    assert!(e.to_string().contains("no-such") && e.to_string().contains(MODEL), "{e}");
    // It ends, and goes on.
    hub.ask(v2::KillRequest { session: s.id().into() }, |c, r| async move { c.sessions().kill(r).await })
        .await
        .unwrap();
    common::until(&s, |s| s.state() == v2::State::Ended).await;
    soon(s.resume().prompt("say more").into_future()).await.unwrap();
    assert_eq!(soon(s.wait()).await.unwrap().reply, "did: say more");
    assert!(laptop.asked().0.lines().last().unwrap().contains("hello there"), "it has what came before");
    // Of what it used the quotas and the statistics know tokens, and no worth.
    let stats = v2::StatsRequest { group_by: v2::GroupBy::Account.into(), ..Default::default() };
    let stats = hub.ask(stats, |c, r| async move { c.stats().query(r).await }).await.unwrap();
    assert!(format!("{stats:?}").contains("\"mine\""), "{stats:?}");
    hub.ask(v2::KillRequest { session: s.id().into() }, |c, r| async move { c.sessions().kill(r).await })
        .await
        .unwrap();
    for wrong in [KEY, "another-key-9"] {
        for at in ["work", "state", "st", ".pi"] {
            assert_eq!(has(&laptop.home.join(at), wrong), None, "the key is with the hub alone");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_of_pi_runs_under_an_account_at_a_server_of_ones_own() {
    let laptop = Laptop::start(tempfile::tempdir().unwrap()).await;
    let hub = app(&laptop.addr);
    // What there is to pick: of the file, what the hub cannot send anywhere is left out.
    let accounts = hub.ask(v2::ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await.unwrap();
    let of = |a: &v2::Account| (a.name.clone(), a.provider.clone(), a.harnesses.join(" "), a.expires_ms > 0);
    let all: Vec<_> = accounts.accounts.iter().map(of).collect();
    let is = |name: &str, at: &str, by: &str, ends| (name.to_string(), at.to_string(), by.to_string(), ends);
    let theirs = |name| is(name, "qwen", "pi", false);
    assert_eq!(all, [theirs("mine"), theirs("other"), is("work", "anthropic", "claude-code", true)]);
    let models = hub.ask(v2::ModelsRequest { account: "mine".into(), ..Default::default() }, |c, r| async move {
        c.accounts().models(r).await
    });
    let models = models.await.unwrap().models;
    assert_eq!((models[0].id.as_str(), &models[0].efforts[..]), (MODEL, &["off".to_string(), "high".into()][..]));
    let pi = |n: &v2::Node| n.harnesses.iter().find(|h| h.name == "pi").cloned().unwrap();
    let its = pi(&hub.nodes().await.unwrap()[0]);
    assert_eq!((its.own_login, its.account.as_str()), (false, "local"));

    a_session(&laptop, "").await;

    // Neither goes with the other's.
    let refused = |r: Result<saarthi_client::Session, Failure>| r.err().expect("refused").to_string();
    let e = refused(soon(laptop.starts("x").account("work").into_future()).await);
    assert!(e.contains("does not run under work"), "{e}");
    let e = refused(soon(laptop.starts("x").harness("claude-code").into_future()).await);
    assert!(e.contains("does not run under mine"), "{e}");
    let e = refused(soon(laptop.starts("x").model("opus").into_future()).await);
    assert!(e.contains("no model opus"), "{e}");

    // The machine's usual one is each agent's own.
    let set = |account: &str, harness: &str| v2::SetNodeRequest {
        node: "test-node".into(),
        harness: harness.into(),
        change: Some(v2::set_node_request::Change::Account(account.into())),
    };
    let sets = async |account: &str, harness: &str| {
        hub.ask(set(account, harness), |c, r| async move { c.nodes().set(r).await }).await
    };
    assert!(sets("mine", "").await.is_err() && sets("work", "pi").await.is_err());
    sets("work", "").await.unwrap();
    sets("mine", "pi").await.unwrap();
    let node = &hub.nodes().await.unwrap()[0];
    assert_eq!((node.account.as_str(), pi(node).account.as_str()), ("work", "mine"));
    let on = On::node("test-node").dir(laptop.home.join("work/app").to_string_lossy());
    let mut s = soon(hub.start(on).harness("pi").prompt("by itself").into_future()).await.unwrap();
    assert_eq!(soon(s.wait()).await.unwrap().reply, "did: by itself");
    assert_eq!(s.get().await.unwrap().account, "mine");
    // What there is to pick from is whose the start would be, and never another's.
    let ask = |account: &str, harness: &str| v2::ModelsRequest {
        node: "test-node".into(),
        harness: harness.into(),
        account: account.into(),
        ..Default::default()
    };
    let ids = |r: &v2::ModelsResponse| r.models.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    for of in [ask("", "pi"), ask("mine", "pi"), v2::ModelsRequest { session: s.id().into(), ..Default::default() }] {
        let got = hub.models(of).await.unwrap();
        assert_eq!((got.account.as_str(), ids(&got), got.usual.as_str()), ("mine", vec![MODEL.to_string()], MODEL));
        assert_eq!((got.models[0].context, got.models[0].efforts.len()), (100_000, 2));
    }
    let got = soon(hub.models(ask("local", "pi"))).await.unwrap();
    assert_eq!((got.account.as_str(), got.unlisted.as_str()), ("local", ""));
    let own = format!("qwen/{MODEL}");
    assert_eq!((ids(&got), got.usual.as_str()), (vec![own.clone()], &*own), "the person's own models.json");
    assert!(!format!("{got:?}").contains("127.0.0.1") && !format!("{got:?}").contains(MINE));
    let got = hub.models(ask("local", "claude-code")).await.unwrap();
    assert!(got.models.is_empty() && got.unlisted.contains("claude-code does not say"), "{got:?}");
    assert!(hub.models(ask("work", "pi")).await.is_err(), "Claude's are not for it");
    // To another of the same server's as it runs, and to no other's.
    let moves = async |account: &str| {
        let r = v2::SetAccountRequest { session: s.id().into(), account: account.into() };
        hub.ask(r, |c, r| async move { c.sessions().set_account(r).await }).await
    };
    let e = moves("work").await.unwrap_err().to_string();
    assert!(e.contains("does not run under work"), "{e}");
    moves("other").await.unwrap();
    soon(s.send("now").into_future()).await.unwrap();
    let reply = soon(s.wait()).await.unwrap().error;
    assert!(reply.contains("does not take the key of the account other"), "{reply}");
    // A quota there is in tokens: of a window's per cent there is none.
    let quota = |most: f64, period: v2::quota::Period| v2::SetQuotaRequest {
        quota: Some(v2::Quota {
            account: "mine".into(),
            whom: Some(v2::quota::Whom::Person("owner".into())),
            period: period.into(),
            most,
            zone: "UTC".into(),
            ..Default::default()
        }),
    };
    let holds = async |q| hub.ask(q, |c, r| async move { c.quotas().set(r).await }).await;
    let e = holds(quota(50.0, v2::quota::Period::SevenDays)).await.unwrap_err().to_string();
    assert!(e.contains("no window"), "{e}");
    let is = holds(quota(100_000.0, v2::quota::Period::Day)).await.unwrap();
    let mut s = soon(laptop.starts("one").into_future()).await.unwrap();
    assert_eq!(soon(s.wait()).await.unwrap().reply, "did: one");
    // Of 137 tokens 30 came from the cache.
    let used = async || {
        let all = hub.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await.unwrap();
        all.quotas[0].used
    };
    soon(async {
        while used().await != is.used + 107.0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    // Two at once have room for one: the other waits at the hub, which says so after five seconds, and that is no silence of
    // the model's.
    let tight = v2::Quota { most: used().await + 107.0 + 4_000.0 + 100.0, ..is.clone() };
    holds(v2::SetQuotaRequest { quota: Some(tight) }).await.unwrap();
    let mut slow = soon(laptop.starts("slow one").into_future()).await.unwrap();
    common::until(&slow, |s| s.unanswered.is_some()).await;
    let mut s = soon(laptop.starts("after it").into_future()).await.unwrap();
    let (mut waited, mut quiet) = (false, false);
    let turn = soon(async {
        loop {
            let is = s.get().await.unwrap();
            (waited, quiet) = (waited || is.waits.is_some(), quiet || is.unanswered.is_some());
            if let Ok(turn) = tokio::time::timeout(Duration::from_millis(50), s.wait()).await {
                break turn.unwrap();
            }
        }
    })
    .await;
    assert_eq!((turn.reply.as_str(), waited, quiet), ("did: after it", true, false));
    let silent = |e: &Event| {
        let of = |b: &Option<Body>| matches!(b, Some(Body::State(s)) if s.unanswered.as_ref().is_some_and(|u| u.since_ms > 0));
        e.facts.iter().any(|f| of(&f.body))
    };
    assert!(!s.events().all().await.unwrap().iter().any(silent), "nor was it said and hidden");
    assert!(slow.events().all().await.unwrap().iter().any(silent));
    assert_eq!(soon(slow.wait()).await.unwrap().reply, "did: slow one");
    let (_, before) = laptop.asked();
    let less = v2::Quota { most: 100.0, ..is };
    holds(v2::SetQuotaRequest { quota: Some(less) }).await.unwrap();
    let e = soon(laptop.starts("two").into_future()).await.err().expect("refused");
    assert!(matches!(e, Failure::Spent { .. }) && e.to_string().contains("of the account mine"), "{e:?}");
    assert_eq!(laptop.asked().1, before, "refused at the hub");
    sets("local", "pi").await.unwrap();
    assert_eq!(pi(&hub.nodes().await.unwrap()[0]).account, "local");
    laptop.stop().await;
}

/// There neither the person's `models.json` nor this machine's address is, and it goes as well.
#[tokio::test(flavor = "multi_thread")]
async fn so_does_one_in_a_sandbox() {
    if !can_box() {
        eprintln!("no sandbox can start here, skipping");
        return;
    }
    // A short path, as sockets need, and none of the system's temporary ones, which a box has of its own.
    let at = Path::new("/tmp").canonicalize().unwrap();
    let laptop = Laptop::start(tempfile::Builder::new().prefix("x").tempdir_in(at).unwrap()).await;
    a_session(&laptop, "box").await;
    // Its model is there by the account alone.
    let s = soon(laptop.starts("run curl -s -m 3 http://127.0.0.1:1/ || echo CLOSED").profile("box").into_future());
    let mut s = s.await.unwrap();
    let Waited::Asked(r) = soon(s.wait_or_asked()).await.unwrap() else { panic!("it was not asked") };
    app(&laptop.addr).allow(&r.id).await.unwrap();
    assert!(soon(s.wait()).await.unwrap().reply.contains("CLOSED"));
    laptop.stop().await;
}
