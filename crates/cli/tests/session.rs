//! What an agent does with `saarthi` in its session is that session's (ADR-0110, 4), by the socket that the node gives each: of
//! one that the node starts, of one that it goes on with, and of one at a terminal under `saarthi run`. Never is it the
//! machine's owner's, whose own socket is there beside it.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::{HubProc, folder, free, linked, until};
use saarthi_client::v2::{self, State};
use saarthi_client::{Failure, Hub, On, over_socket};
use saarthi_node::identity::{FILE, Identity};
use saarthi_node::node::{Machine, Node, Options};
use serde_json::{Value, json};

/// A machine that joined, with its node where `saarthi` looks for it.
struct World {
    home: PathBuf,
    addr: String,
    hub: Option<HubProc>,
    node: Option<Node>,
    _tmp: tempfile::TempDir,
}

type Env = HashMap<String, String>;

impl World {
    async fn start() -> Self {
        let (_tmp, home) = folder();
        let state = home.join(".local/state/saarthi");
        std::fs::create_dir_all(&state).unwrap();
        common::write_fake(&home.join("claude"), &home.join("log"), &home.join("claude-home"));
        let addr = free();
        let is = Identity {
            hub: format!("http://{addr}"),
            name: "test-node".into(),
            person: "owner".into(),
            node: Some("t-node".into()),
            client: Some("t-phone".into()),
            ..Default::default()
        };
        is.save(&state.join(FILE)).unwrap();
        let mut world = Self { home, addr, hub: None, node: None, _tmp };
        world.hub_comes();
        world.node_comes().await;
        linked(&world.owner()).await;
        world
    }

    fn hub_comes(&mut self) {
        let read = |name: &str| std::fs::read_to_string(self.home.join(name)).unwrap();
        let tokens = |name: &str| saarthi_hub::tokens::Tokens::parse(&read(name)).unwrap();
        let cfg = saarthi_hub::config::Config {
            accounts: saarthi_hub::accounts::Accounts::parse(&read("accounts")).unwrap(),
            quiet: Some(Default::default()),
            ..saarthi_hub::config::Config::new(self.home.join("hub.db"), tokens("nodes"), tokens("clients"))
        };
        self.hub = Some(HubProc::start_as(cfg, &self.addr, None).0);
    }

    async fn node_comes(&mut self) {
        let home = &self.home;
        std::fs::create_dir_all(home.join("claude-home/sessions")).unwrap();
        let state = home.join(".local/state/saarthi");
        let opts = Options {
            identity: Some(state.join(FILE)),
            claude: home.join("claude").to_string_lossy().into_owned(),
            shell: "/bin/sh".into(),
            spawn_roots: vec![home.join("work")],
            user_claude: home.join("claude-home"),
            transcript_poll: Duration::from_millis(20),
            machine: Some(Machine {
                home: home.clone(),
                claude_dir: home.join("claude-home"),
                claude_json: home.join(".claude.json"),
                registry_every: Duration::from_millis(50),
                wrapper_socket: home.join("wrap/node.sock"),
                terminal: false,
                shells_socket: home.join("shells.sock"),
                usage: None,
            }),
            ..Options::new("test-node", state)
        };
        let node = Node::start(opts).await.unwrap();
        let hooks = format!(r#"{{"hooks":"http://{}/hook"}}"#, node.hook_addr());
        std::fs::write(home.join("claude-home/settings.json"), hooks).unwrap();
        self.node = Some(node);
    }

    fn owner(&self) -> Hub {
        common::app(&self.addr)
    }

    fn dir(&self) -> String {
        self.home.join("work/app").to_string_lossy().into_owned()
    }

    fn on(&self) -> On {
        On::node("test-node").dir(self.dir())
    }

    /// The environment of the harness's session of `id`, as its commands have it.
    async fn env_of(&self, id: &str) -> Env {
        let own = until(&self.owner().session(id), |s| !s.harness_session.is_empty()).await.harness_session;
        environment(&self.home.join(format!("log.env.{own}"))).await
    }

    fn saarthi(&self, env: &Env) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_saarthi"));
        c.env_clear().envs(env).env("HOME", &self.home).current_dir(&self.home).stdin(Stdio::null());
        c
    }

    /// What `saarthi` says to whoever has `env`, and its code.
    async fn says(&self, env: &Env, args: &[&str]) -> (Value, i32) {
        let mut c = self.saarthi(env);
        c.args(args).arg("--json");
        let out = tokio::task::spawn_blocking(move || c.output().unwrap()).await.unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        let v = serde_json::from_str(&said).unwrap_or_else(|_| json!([said, String::from_utf8_lossy(&out.stderr)]));
        (v, out.status.code().unwrap())
    }

    async fn stop(mut self) {
        self.node.take().unwrap().stop().await;
        self.hub.take().unwrap().stop();
    }
}

async fn environment(file: &Path) -> Env {
    for _ in 0..1000 {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let env: Env = text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
        if env.contains_key("SAARTHI_SOCKET") && text.ends_with('\n') {
            return env;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("nothing in {}", file.display());
}

fn is<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_else(|| panic!("no {key} in {v}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_calls_is_its_sessions_and_never_its_machines_owners() {
    let mut world = World::start().await;
    let a = world.owner().start(world.on()).account("work").mode("acceptEdits").prompt("one").await.unwrap();
    let (a, own) = (a.id().to_string(), world.env_of(a.id()).await);
    let launcher = format!("session:{a}");

    // Beside it the machine's own socket would answer, as the machine's client.
    let (who, code) = world.says(&Env::new(), &["whoami"]).await;
    assert_eq!((is(&who, "launcher"), is(&who, "way"), code), ("client:phone", "machine", 0));
    let (who, code) = world.says(&own, &["whoami"]).await;
    assert_eq!((is(&who, "launcher"), is(&who, "way"), code), (launcher.as_str(), "session", 0));

    // Whatever a call says of itself, by a credential that is good or by another session's name.
    let other = world.owner().start(world.on()).account("work").prompt("theirs").await.unwrap().id().to_string();
    let socket = PathBuf::from(&own["SAARTHI_SOCKET"]);
    for token in ["t-client", "t-node", "nobody's"] {
        let mut calls = v2::hub_client::HubClient::new(over_socket(&socket));
        let mut r = tonic::Request::new(v2::HelloRequest::default());
        r.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        r.metadata_mut().insert("saarthi-session", other.parse().unwrap());
        r.metadata_mut().append("saarthi-session", other.parse().unwrap());
        assert_eq!(calls.hello(r).await.unwrap().into_inner().you.unwrap().launcher, launcher, "{token}");
    }

    // It starts another, which is its own and has a socket of its own.
    let (turn, code) = world.says(&own, &["start", "test-node", &world.dir(), "ask two", "--until", "request"]).await;
    assert_eq!(code, 7, "{turn}");
    let b = is(&turn, "session").to_string();
    let is_b = world.owner().session(&b).get().await.unwrap();
    assert_eq!((is_b.launched_by.as_str(), is_b.mode.as_str()), (launcher.as_str(), "acceptEdits"));
    let its = world.env_of(&b).await;
    assert_ne!(its["SAARTHI_SOCKET"], own["SAARTHI_SOCKET"]);
    assert_eq!(is(&world.says(&its, &["whoami"]).await.0, "launcher"), format!("session:{b}"));
    // What the child asks is a person's to answer, and neither's own.
    let request = is(&turn["request"], "id").to_string();
    for env in [&own, &its] {
        let (said, code) = world.says(env, &["allow", &request]).await;
        assert_eq!((is(&said["error"], "kind"), code), ("refused", 3), "{said}");
    }
    world.owner().allow(&request).await.unwrap();
    let (reply, code) = world.says(&own, &["wait", &b]).await;
    assert_eq!((is(&reply, "reply"), code), ("did: ask two", 0));
    // The other one is not there for it, and `saarthi ctl` is no way round.
    assert_ne!(world.says(&own, &["send", &other, "mine now"]).await.1, 0);
    let mut ctl = world.saarthi(&own);
    let said = tokio::task::spawn_blocking(move || ctl.args(["ctl", "sessions"]).output().unwrap()).await.unwrap();
    let words = String::from_utf8_lossy(&said.stderr).into_owned();
    assert!(!said.status.success() && words.contains("`saarthi start`"), "{words}");

    // `saarthi mcp` is that session too, and starts another in the mode it is in.
    let mut c = world.saarthi(&own);
    let dir = world.dir();
    let ask = move |c: &mut Command| {
        use std::io::{BufRead, Write};
        let mut mcp = c.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let start = json!({"name": "start", "arguments": {"node": "test-node", "dir": dir, "prompt": "three"}});
        let start = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": start});
        writeln!(mcp.stdin.as_mut().unwrap(), "{start}").unwrap();
        let mut line = String::new();
        std::io::BufReader::new(mcp.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        drop(mcp.stdin.take());
        mcp.wait().unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let said = tokio::task::spawn_blocking(move || ask(&mut c)).await.unwrap()["result"].clone();
    let c = world.owner().session(is(&said["structuredContent"], "session")).get().await.unwrap();
    assert_eq!((c.launched_by.as_str(), c.mode.as_str()), (launcher.as_str(), "acceptEdits"), "{said}");

    // With the hub away nothing is done, and by nobody else either; the machine's own socket goes on.
    let watched = Hub::over(over_socket(&socket), saarthi_client::Token::None);
    let mut watch = watched.calls().unwrap().watch().watch(v2::WatchRequest::default()).await.unwrap().into_inner();
    world.hub.take().unwrap().stop();
    let over = async { while let Ok(Some(_)) = watch.message().await {} };
    tokio::time::timeout(Duration::from_secs(30), over).await.unwrap();
    let away = async |args: &[&str]| {
        let (said, code) = world.says(&own, args).await;
        assert_eq!((is(&said["error"], "kind"), code), ("away", 4), "{said}");
        assert!(is(&said["error"], "message").contains("Nothing was done"), "{said}");
    };
    away(&["whoami"]).await;
    away(&["start", "test-node", &world.dir(), "four", "--account", "local"]).await;
    assert_eq!(world.says(&Env::new(), &["whoami"]).await.0["hub_away"], true);
    world.hub_comes();
    linked(&world.owner()).await;
    let mut tries = 0;
    while world.says(&own, &["whoami"]).await.1 != 0 {
        tries += 1;
        assert!(tries < 200, "it stays away");
    }

    // When it has ended its socket is gone, and what was connected to it calls no more; going on it has another.
    let left = Hub::over(over_socket(&socket), saarthi_client::Token::None).patience(Duration::from_secs(5));
    left.hello().await.unwrap();
    world.owner().session(&a).kill().await.unwrap();
    until(&world.owner().session(&a), |s| s.state() == State::Ended).await;
    for _ in 0..500 {
        if !socket.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (said, code) = world.says(&own, &["whoami"]).await;
    assert_eq!((is(&said["error"], "kind"), code), ("unreached", 4), "{said}");
    std::fs::remove_file(
        world.home.join(format!("log.env.{}", world.owner().session(&a).get().await.unwrap().harness_session)),
    )
    .unwrap();
    world.owner().session(&a).resume().prompt("again").await.unwrap();
    let anew = world.env_of(&a).await;
    assert_ne!(anew["SAARTHI_SOCKET"], own["SAARTHI_SOCKET"]);
    assert_eq!(is(&world.says(&anew, &["whoami"]).await.0, "launcher"), launcher);
    let said = left.hello().await;
    assert!(matches!(said, Err(Failure::Away { .. } | Failure::Unreached { .. })), "{said:?}");

    // A fork of it is another.
    let f = world.owner().session(&a).fork().prompt("a fork").await.unwrap().id().to_string();
    let forked = world.env_of(&f).await;
    assert_eq!(is(&world.says(&forked, &["whoami"]).await.0, "launcher"), format!("session:{f}"));
    world.stop().await;
}

struct Ends(Child);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// At a terminal the socket is there before anybody knows the session, and is of whichever the program is in.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_under_saarthi_run_calls_as_the_session_that_it_is_in() {
    let mut world = World::start().await;
    let file = world.home.join("env");
    let script = format!("env > {0}.part; mv {0}.part {0}; echo $$ > {0}.pid; exec sleep 300", file.display());
    let mut run = world.saarthi(&Env::from([("PATH".into(), std::env::var("PATH").unwrap())]));
    // What the person's shell has there leads the session nowhere.
    run.env("SAARTHI_HUB", format!("http://{}", world.addr)).env("SAARTHI_TOKEN_FILE", world.home.join("clients"));
    run.env("SAARTHI_DIRECT", "true").env("SAARTHI_SOCKET", "/another");
    // By these the node, which is in this process, and the wrapper know the same directory for sockets.
    for (name, value) in std::env::vars().filter(|(name, _)| ["XDG_RUNTIME_DIR", "TMPDIR"].contains(&&**name)) {
        run.env(name, value);
    }
    run.args(["run", "--command", "sh", "--wrapper-socket"]).arg(world.home.join("wrap/node.sock"));
    let _run = Ends(run.args(["--", "-c", &script]).stdout(Stdio::null()).spawn().unwrap());
    let env = environment(&file).await;
    assert!(!["SAARTHI_HUB", "SAARTHI_TOKEN_FILE", "SAARTHI_DIRECT"].iter().any(|v| env.contains_key(*v)), "{env:?}");
    let pid = loop {
        if let Ok(pid) = std::fs::read_to_string(file.with_extension("pid")).unwrap_or_default().trim().parse::<u32>() {
            break pid;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };

    let lists = |id: &str| {
        let r = json!({"pid": pid, "sessionId": id, "cwd": world.dir(), "startedAt": 1, "status": "idle", "kind": "interactive"});
        let at = world.home.join("claude-home/sessions");
        std::fs::write(at.join("part"), r.to_string()).unwrap();
        std::fs::rename(at.join("part"), at.join(format!("{pid}.json"))).unwrap();
    };
    // It asks before the node has heard of the session, and is answered when it has.
    let first = "0a1b2c3d-4e5f-4789-8abc-def012345678";
    let (who, ()) = tokio::join!(world.says(&env, &["whoami"]), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        lists(first);
    });
    assert_eq!(who.1, 0, "{}", who.0);
    let one = is(&who.0, "launcher").strip_prefix("session:").unwrap().to_string();
    assert_eq!(world.owner().session(&one).get().await.unwrap().harness_session, first);
    // As after `/clear`.
    let second = "1a1b2c3d-4e5f-4789-8abc-def012345678";
    lists(second);
    let mut tries = 0;
    let two = loop {
        let (who, _) = world.says(&env, &["whoami"]).await;
        let two = who["launcher"].as_str().and_then(|l| l.strip_prefix("session:")).unwrap_or(&one).to_string();
        if two != one {
            break two;
        }
        tries += 1;
        assert!(tries < 200, "it stays {who}");
    };
    assert_eq!(world.owner().session(&two).get().await.unwrap().harness_session, second);

    // With its node gone it is nobody, and by the next one itself again.
    world.node.take().unwrap().stop().await;
    let (said, code) = world.says(&env, &["whoami"]).await;
    assert_eq!((is(&said["error"], "kind"), code), ("unreached", 4), "{said}");
    world.node_comes().await;
    let mut tries = 0;
    while world.says(&env, &["whoami"]).await.0["launcher"] != format!("session:{two}") {
        tries += 1;
        assert!(tries < 200, "{:?}", world.says(&env, &["whoami"]).await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    world.stop().await;
}
