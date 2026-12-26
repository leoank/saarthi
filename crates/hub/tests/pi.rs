//! The real Pi, of the version that the flake has, from a client through a hub and a node and back. What stands in is the
//! model: `spikes/35-pi/model.py`, which does what a prompt says.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::{HubProc, free, linked};
use saarthi_client::facts::Reason;
use saarthi_client::{Hub, On, Waited};
use saarthi_node::node::{Machine, Node, Options};

/// The model that answers Pi, gone with the test.
struct Model(Child);

impl Drop for Model {
    fn drop(&mut self) {
        let _ = (self.0.kill(), self.0.wait());
    }
}

struct Laptop {
    home: PathBuf,
    addr: String,
    hub: Option<HubProc>,
    node: Option<Node>,
    _model: Model,
    _tmp: tempfile::TempDir,
}

impl Laptop {
    async fn start() -> Self {
        let (tmp, home) = common::folder();
        let agent = home.join("pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        // Every test of this file has a directory of its own, and one process each reads it by its shell's environment.
        let api = free();
        let mut model = Command::new("python3");
        model.arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../spikes/35-pi/model.py"));
        model.arg(api.rsplit(':').next().unwrap()).arg(home.join("model.jsonl"));
        let model = Model(model.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
        while std::net::TcpStream::connect(&api).is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let of = serde_json::json!({"providers": {"anthropic": {"baseUrl": format!("http://{api}"), "apiKey": "k"}}});
        std::fs::write(agent.join("models.json"), of.to_string()).unwrap();
        // The login shell is where the person says which directory Pi has.
        let shell = home.join("sh");
        let text = format!("#!/bin/sh\nexport PI_CODING_AGENT_DIR='{}'\nshift\nexec /bin/sh \"$@\"\n", agent.display());
        std::fs::write(&shell, text).unwrap();
        std::fs::set_permissions(&shell, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let addr = free();
        let mut laptop = Self { home, addr, hub: None, node: None, _model: model, _tmp: tmp };
        laptop.hub_starts();
        laptop.node_starts().await;
        laptop
    }

    fn hub_starts(&mut self) {
        let read = |name: &str| std::fs::read_to_string(self.home.join(name)).unwrap();
        let tokens = |name: &str| saarthi_hub::tokens::Tokens::parse(&read(name)).unwrap();
        let cfg = saarthi_hub::config::Config {
            quiet: Some(Default::default()),
            ..saarthi_hub::config::Config::new(self.home.join("hub.db"), tokens("nodes"), tokens("clients"))
        };
        self.hub = Some(HubProc::start_as(cfg, &self.addr, None).0);
    }

    async fn node_starts(&mut self) {
        let home = &self.home;
        let opts = Options {
            hub: Some(saarthi_node::node::Hub::direct(format!("http://{}", self.addr), "t-node".to_string())),
            claude: home.join("claude").to_string_lossy().into_owned(),
            pi: std::env::var("SAARTHI_TEST_PI").expect("the dev shell and the check name it"),
            shell: home.join("sh"),
            spawn_roots: vec![home.join("work")],
            transcript_poll: Duration::from_millis(20),
            machine: Some(Machine {
                home: home.clone(),
                claude_dir: home.join(".claude"),
                claude_json: home.join(".claude.json"),
                registry_every: Duration::from_secs(60),
                wrapper_socket: home.join("w.sock"),
                terminal: false,
                shells_socket: home.join("shells.sock"),
                usage: None,
            }),
            ..Options::new("test-node", home.join("state"))
        };
        self.node = Some(Node::start(opts).await.unwrap());
        linked(&self.client()).await;
    }

    fn client(&self) -> Hub {
        common::app(&self.addr)
    }

    fn work(&self) -> PathBuf {
        self.home.join("work/app")
    }

    fn starts(&self, prompt: &str) -> saarthi_client::Start {
        let on = On::node("test-node").dir(self.work().to_string_lossy());
        self.client().start(on).harness("pi").model("anthropic/claude-sonnet-4-5").account("local").prompt(prompt)
    }

    async fn stop(mut self) {
        self.node.take().unwrap().stop().await;
        self.hub.take().unwrap().stop();
    }
}

async fn soon<T>(what: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(40), what).await.expect("it took too long")
}

fn made(dir: &Path, name: &str) -> bool {
    dir.join(name).exists()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_goes_from_a_client_to_pi_and_back_and_its_calls_by_a_person() {
    let laptop = Laptop::start().await;
    let nodes = laptop.client().nodes().await.unwrap();
    let pi = nodes[0].harnesses.iter().find(|h| h.name == "pi").expect("it is offered");
    assert_eq!(pi.modes, ["manual", "acceptEdits", "bypassPermissions"]);

    let mut s = soon(laptop.starts("do: say hello there").into_future()).await.unwrap();
    let turn = soon(s.wait()).await.unwrap();
    assert_eq!((turn.end, turn.reply.as_str()), (Reason::Done, "hello there"));

    soon(s.send(r#"do: tool bash {"command": "echo hi > made; echo it is made"} ;; echo"#).into_future())
        .await
        .unwrap();
    let Waited::Asked(r) = soon(s.wait_or_asked()).await.unwrap() else { panic!("it ran without a word") };
    assert_eq!(r.tool_name, "bash");
    assert!(r.input_json.contains("echo hi > made") && !made(&laptop.work(), "made"));
    laptop.client().allow(&r.id).await.unwrap();
    let turn = soon(s.wait()).await.unwrap();
    assert!(turn.reply.contains("the tools said: it is made"), "{turn:?}");
    assert!(made(&laptop.work(), "made"));
    laptop.stop().await;
}
