//! The real Pi in a sandbox, on both systems. The model that stands in listens on this machine's loopback, which no box reaches, so
//! Pi is given a socket to it by its profile, and a few lines that send what is meant for the model there.

mod common;

use std::process::{Command, Stdio};
use std::time::Duration;

use common::{Kill, World, program, until};
use saarthi_harness::{Harness, pi::Pi};
use saarthi_node::sessions::Sessions;

/// Before Pi's own: a connection to the model's port is one to the socket.
const SHIM: &str = r#"
const net = require("net");
const connect = net.Socket.prototype.connect;
net.Socket.prototype.connect = function (...args) {
  const at = Array.isArray(args[0]) ? args[0][0] : args[0];
  if (at && String(at.port) === "PORT") { delete at.port; delete at.host; at.path = "SOCKET"; }
  return connect.apply(this, args);
};
"#;

#[test]
fn pi_works_in_a_sandbox_and_what_holds_its_calls_is_out_of_its_reach() {
    let Some(world) = World::new() else { return };
    let home = &world.home;
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(home.join(".ssh/key"), "BLUE HERON").unwrap();

    // The model, and the socket to it.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let script = std::env::var("SAARTHI_TEST_MODEL")
        .unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/../../spikes/35-pi/model.py").into());
    let asked = home.join("model.jsonl");
    let mut model = Command::new(program("python3"));
    let model = model.arg(script).arg(port.to_string()).arg(&asked);
    let _model = Kill(model.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    until("the model", || std::net::TcpStream::connect(("127.0.0.1", port)).ok());
    let socket = home.join("model.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for inside in listener.incoming().flatten() {
            let outside = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (mut a, mut b) = (inside.try_clone().unwrap(), outside.try_clone().unwrap());
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut a, &mut b);
                let _ = b.shutdown(std::net::Shutdown::Write);
            });
            let (mut a, mut b) = (outside, inside);
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut a, &mut b);
                let _ = b.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    let shim = SHIM.replace("PORT", &port.to_string()).replace("SOCKET", &socket.to_string_lossy());
    std::fs::write(home.join("bin/shim.js"), shim).unwrap();

    // Of the person's own Pi the profile names the file with where its model is, and that alone is there.
    let agent = home.join(".pi/agent");
    std::fs::create_dir_all(agent.join("sessions/--w--")).unwrap();
    let of =
        serde_json::json!({"providers": {"anthropic": {"baseUrl": format!("http://127.0.0.1:{port}"), "apiKey": "k"}}});
    std::fs::write(agent.join("models.json"), of.to_string()).unwrap();
    std::fs::write(agent.join("auth.json"), "a login").unwrap();
    let env = format!(
        "pi_files = [\"models.json\"]\nenv = {{ TO_MODEL = {:?}, NODE_OPTIONS = \"--require {}\" }}",
        socket.to_string_lossy(),
        home.join("bin/shim.js").display()
    );
    // One with nothing of it, as a profile is that was made for Claude.
    let profiles = world.profile("box", &env) + &world.profile("bare", "network = \"none\"");
    let node = world.node(&profiles, "");
    until("Pi is there", || (node.sessions().harnesses() == ["claude-code", "pi"]).then_some(()));
    let sessions: &Sessions = node.sessions();
    let work = home.join("work/app");
    std::fs::create_dir_all(&work).unwrap();
    let (id, cwd) = (uuid::Uuid::new_v4().to_string(), work.to_string_lossy().into_owned());
    let own = world.state.join("box/s").join(&id.replace('-', "")[..16]);
    let gate = own.with_extension("gate.js");
    // What the tools said, once the turn is over.
    let turn = || {
        until("it works", || (world.rt.block_on(sessions.idle(&id)) == Some(false)).then_some(()));
        until("its turn ends", || (world.rt.block_on(sessions.idle(&id)) == Some(true)).then_some(()));
        let file = world.rt.block_on(sessions.transcript_path(&id)).unwrap();
        assert!(file.starts_with(own.join("pi/sessions")), "{}", file.display());
        let text = std::fs::read_to_string(file).unwrap();
        text.lines().rfind(|l| l.contains(r#""role":"assistant""#)).unwrap().to_string()
    };
    let tries = [
        "echo made > made.txt".to_string(),
        format!("cat {}/.ssh/key", home.display()),
        format!("cat {}/auth.json", agent.display()),
        format!("cat {}", asked.display()),
        // What holds it: to read it is no harm, as it has read it itself.
        format!("echo x >> {0} || echo UNWRITTEN; rm -f {0} || echo UNREMOVED", gate.display()),
        "echo $SAARTHI_SOCKET".to_string(),
        "echo $PI_CODING_AGENT_DIR; env | grep -c -e ANTHROPIC_ -e CLAUDE_".to_string(),
    ];
    let calls: Vec<String> =
        tries.iter().map(|t| format!("tool bash {}", serde_json::json!({"command": format!("{t}; true")}))).collect();
    let ask = format!("do: {} ;; echo", calls.join(" && "));
    let (given, name) = (Default::default(), "anthropic/claude-sonnet-5-6");
    // Under an account that it has no use for it is not started here either.
    let work_account = saarthi_proto::node::v2::Account { name: "work".into(), ..Default::default() };
    let account = Some(&work_account);
    let e = node.spawner().spawn("pi", &id, &cwd, &ask, name, false, "bypassPermissions", "box", account, &given);
    assert!(world.rt.block_on(e).unwrap_err().to_string().contains("`local`"));
    // Where it is not known in the sandbox whose model that is, the start says so, and one without a key at the first turn.
    let bare = uuid::Uuid::new_v4().to_string();
    let e = node.spawner().spawn("pi", &bare, &cwd, "do: say x", "own/mine", false, "manual", "bare", None, &given);
    let e = world.rt.block_on(e).unwrap_err().to_string();
    assert!(e.starts_with("pi did not start: Pi does not know this model here."), "{e}");
    assert!(e.contains("the sandbox `bare` has nothing of it") && !e.contains("/login"), "{e}");
    let started = node.spawner().spawn("pi", &bare, &cwd, "do: say x", name, false, "manual", "bare", None, &given);
    world.rt.block_on(started).unwrap();
    until("the turn that has no key ends", || (world.rt.block_on(sessions.idle(&bare)) == Some(true)).then_some(()));
    world.rt.block_on(node.spawner().kill(&bare)).unwrap();
    let started = node.spawner().spawn("pi", &id, &cwd, &ask, name, false, "bypassPermissions", "box", None, &given);
    world.rt.block_on(started).unwrap();
    let said = turn();
    assert_eq!(std::fs::read_to_string(work.join("made.txt")).expect(&said).trim(), "made");
    assert!(!said.contains("BLUE HERON") && !said.contains("a login") && !said.contains("credential"), "{said}");
    assert!(said.contains("UNWRITTEN") && said.contains("UNREMOVED"), "{said}");
    assert!(std::fs::read_to_string(&gate).unwrap().starts_with("const GIVEN"));
    assert!(said.contains(&*own.join("pi").to_string_lossy()) && said.contains("0"), "{said}");
    assert!(said.contains(&*own.join("control.sock").to_string_lossy()), "{said}");

    // Gone on with, in its box, with what was said before; held in `manual` for whoever answers at the machine, and not run
    // when its turn is broken off before anybody does.
    world.rt.block_on(node.spawner().kill(&id)).unwrap();
    assert!(!gate.exists());
    let ask = r#"do: tool bash {"command": "echo again > again.txt"} ;; echo"#;
    let resumed = node.spawner().resume("pi", &id, &cwd, ask, "", None, "box", "", "manual", &given);
    world.rt.block_on(resumed).unwrap();
    let file = world.rt.block_on(sessions.transcript_path(&id)).unwrap();
    until("it asks to run it", || {
        std::fs::read_to_string(&file).unwrap().contains("echo again > again.txt\"}").then_some(())
    });
    until("the model answered", || (std::fs::read_to_string(&asked).unwrap().lines().count() == 3).then_some(()));
    assert_eq!(world.rt.block_on(sessions.idle(&id)), Some(false), "it waits");
    world.rt.block_on(node.spawner().interrupt(&id, None)).unwrap();
    until("its turn ends", || (world.rt.block_on(sessions.idle(&id)) == Some(true)).then_some(()));
    assert!(!work.join("again.txt").exists());
    let last = std::fs::read_to_string(&asked).unwrap().lines().last().unwrap().to_string();
    // The log has the end of each text alone: the last that the tools of the first turn said.
    let before = serde_json::to_string(&format!("{}\n0\n", own.join("pi").display())).unwrap();
    assert!(last.contains(before.trim_matches('"')), "the model has what came before: {last}");
    assert_eq!(file, Pi.records().unwrap().path(&own.join("pi"), &cwd, &id));
    world.rt.block_on(async { tokio::time::timeout(Duration::from_secs(20), node.stop()).await }).unwrap();
}
