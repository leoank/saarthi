//! Sessions in sandboxes, each with a directory of its own (ADR-0105), under a real hub and two real nodes: history, a
//! resume in place, one from the hub's copy when the directory is lost, and forks in a profile, out of it, into it
//! and onto the other machine. Its nodes start real sandboxes, so it runs where one can start; with `SAARTHI_BOXES` it
//! has to.

#[path = "../../node/tests/common/program.rs"]
mod program;

use std::path::{Path, PathBuf};
use std::time::Duration;

use saarthi_node::containment::Profiles;
use saarthi_node::node::{Hub, Machine, Node, Options};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use saarthi_proto::control::v2;
use saarthi_proto::event::v1::Session;
use tonic::transport::Channel;

/// A stand-in for claude, in the sandbox and on the host: answers a prompt in its session's transcript, chained to what is
/// there, and notes what it was asked in its project's memory. Its lines have whole seconds, so the first waits for one to
/// pass: none may be from before the session was started, as a copied one is. What is in `cmd` of its directory it runs first.
const CLAUDE: &str = r##"#!/bin/sh
while [ $# -gt 0 ]; do case "$1" in --resume|--session-id) id=$2 ;; esac; shift; done
project="$CLAUDE_CONFIG_DIR/projects/$(pwd | sed 's/[^A-Za-z0-9]/-/g')"
file="$project/$id.jsonl"
# Not its pid, which in a namespace of its own is the same each time.
began=$(date +%s)
n=0
add() {
  last=$(tail -1 "$file" 2>/dev/null | sed 's/.*"uuid":"\([^"]*\)".*/\1/')
  [ $n = 0 ] && sleep 1.1
  n=$((n + 1))
  printf '{"parentUuid":"%s","isSidechain":false,%s,"uuid":"%s","timestamp":"%s","cwd":"%s","sessionId":"%s"}\n' \
    "$last" "$1" "$id-$n-$began" "$(date -u +%Y-%m-%dT%H:%M:%S.000Z)" "$(pwd)" "$id" >> "$file"
}
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  [ -f ./cmd ] && { sh ./cmd > "./part.$id" 2>&1; mv "./part.$id" "./said.$id"; }
  mkdir -p "$project/memory"
  said=$(printf '%s' "$line" | sed 's/.*"content":"\([^"]*\)".*/\1/')
  echo "$said" > "$project/memory/$said.md"
  add '"type":"user","message":{"role":"user","content":"'"$said"'"}'
  add '"type":"assistant","message":{"id":"m-'"$id-$n-$began"'","model":"claude-haiku-4-5","role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"did '"$said"'"}],"usage":{"input_tokens":10,"output_tokens":7}}'
  add '"type":"system","subtype":"turn_duration","durationMs":5'
  echo '{"type":"result","subtype":"success"}'
done
"##;

/// A turn's lines.
const TURN: usize = 3;

struct Fleet {
    dir: PathBuf,
    c: ControlServiceClient<Channel>,
    nodes: Vec<Node>,
}

fn req<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    r
}

impl Fleet {
    async fn start(dir: &Path) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let tokens = |text| saarthi_hub::tokens::Tokens::parse(text).unwrap();
        let cfg =
            saarthi_hub::config::Config::new(dir.join("hub.db"), tokens("a t-a\nb t-b\n"), tokens("me t-client\n"));
        tokio::spawn(saarthi_hub::serve(listener, saarthi_hub::node_service::Hub::build(cfg).await.unwrap()));
        let mut nodes = Vec::new();
        for name in ["a", "b"] {
            nodes.push(Node::start(options(&dir.join(name), name, &addr)).await.unwrap());
        }
        Self { dir: dir.into(), c: ControlServiceClient::connect(addr).await.unwrap(), nodes }
    }

    async fn node(&self, name: &str) -> String {
        loop {
            let nodes = self.c.clone().list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
            if let Some(n) = nodes.into_iter().find(|n| n.name == name && n.connected) {
                return n.id;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn app(&self, node: &str) -> String {
        self.dir.join(node).join("work/app").to_string_lossy().into_owned()
    }

    /// The session, once it is as `is` says.
    async fn session(&self, id: &str, is: impl Fn(&Session) -> bool) -> Session {
        for _ in 0..1000 {
            let all = ListSessionsRequest { include_ended: true, ..Default::default() };
            let all = self.c.clone().list_sessions(req(all)).await.unwrap().into_inner().sessions;
            if let Some(s) = all.into_iter().find(|s| s.id == id && is(s)) {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{id} never came to that");
    }

    /// Where the transcript of a session is, once its turn that makes it so many lines long is over.
    async fn transcript(&self, id: &str, lines: usize) -> PathBuf {
        let s = self.session(id, |s| !s.transcript_path.is_empty()).await;
        let path = PathBuf::from(s.transcript_path);
        let has = || std::fs::read_to_string(&path).unwrap_or_default().lines().count();
        for _ in 0..1000 {
            if has() == lines {
                let about = SessionAboutRequest { node_id: s.node_id.clone(), session_id: id.into() };
                let wait = AwaitTurnRequest { node_id: s.node_id.clone(), session_id: id.into(), ..Default::default() };
                self.c.clone().await_turn(req(AwaitTurnRequest { timeout_s: 20, ..wait })).await.unwrap();
                // A fork's own begin after those it inherited.
                if self.c.clone().session_about(req(about)).await.unwrap().into_inner().transcript_lines > 0 {
                    return path;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{} has {} lines and not {lines}", path.display(), has());
    }

    async fn spawn(&self, node: &str, cwd: &str, profile: &str, prompt: &str) -> String {
        let spawn = SpawnRequest {
            node_id: node.into(),
            cwd: cwd.into(),
            profile: profile.into(),
            prompt: prompt.into(),
            ..Default::default()
        };
        let r = self.c.clone().spawn(req(spawn)).await.unwrap().into_inner();
        assert!(r.ok, "{}", r.error);
        r.session_id
    }

    async fn end(&self, node: &str, id: &str) {
        let kill = KillRequest { node_id: node.into(), session_id: id.into() };
        assert!(self.c.clone().kill(req(kill)).await.unwrap().into_inner().ok);
        self.session(id, |s| s.ended_ms.is_some()).await;
    }

    async fn resume(&self, node: &str, id: &str, prompt: &str) {
        let resume =
            ResumeRequest { node_id: node.into(), session_id: id.into(), prompt: prompt.into(), ..Default::default() };
        let r = self.c.clone().resume(req(resume)).await.unwrap().into_inner();
        assert!(r.ok && r.session_id.is_empty(), "{r:?}");
    }

    async fn fork(&self, from: (&str, &str), to: (&str, String), profile: Option<&str>, prompt: &str) -> String {
        let fork = ForkRequest {
            node_id: from.0.into(),
            session_id: from.1.into(),
            to_node_id: to.0.into(),
            cwd: to.1,
            profile: profile.map(str::to_string),
            prompt: prompt.into(),
            ..Default::default()
        };
        let r = self.c.clone().fork(req(fork)).await.unwrap().into_inner();
        assert!(r.ok, "{}", r.error);
        r.session_id
    }
}

impl Fleet {
    /// By its socket, as anything in its sandbox can: a directory that it cannot read is not to be had by another's hand.
    async fn starts_others_in_its_own_directory_alone(&self, home: &Path, id: &str) {
        let work = home.join("work");
        for d in ["other", "app2", "app/sub"] {
            std::fs::create_dir_all(work.join(d)).unwrap();
        }
        std::os::unix::fs::symlink(work.join("other"), work.join("app/link")).unwrap();
        let by = |own: String| {
            let socket = home.join("st/box/s").join(&own.replace('-', "")[..16]).join("control.sock");
            saarthi_client::Hub::over(saarthi_client::over_socket(&socket), saarthi_client::Token::None)
        };
        let known = async |id: &str| self.session(id, |s| !s.harness_session.is_empty()).await;
        let its = by(known(id).await.harness_session);
        let start = async |by: &saarthi_client::Hub, dir: PathBuf, create: bool, from: Option<&str>| {
            let from = from.map(|s| v2::From { session: s.into(), ..Default::default() });
            let r = v2::StartRequest { cwd: dir.to_string_lossy().into(), create, from, ..Default::default() };
            by.ask(r, |c, r| async move { c.sessions().start(r).await }).await.map(|s| s.session)
        };
        let not = [
            ("other", false),
            ("app2", false),
            ("", false),
            ("app/link", false),
            ("app/../other", false),
            ("new", true),
            ("app/link/new", true),
            ("nowhere", false),
        ];
        for (dir, create) in not {
            for from in [None, Some(id)] {
                let e =
                    start(&its, work.join(dir), create, from).await.expect_err(&format!("{dir} {from:?}")).to_string();
                assert!(e.contains("in its own directory alone") && e.contains("ask your person"), "{dir}: {e}");
            }
        }
        assert!(!work.join("new").exists() && !work.join("other/new").exists(), "nor is one made");
        let app = work.join("app");
        let there = start(&its, app.clone(), false, None).await.unwrap();
        let fork = start(&its, app.join("sub"), false, Some(id)).await.unwrap();
        let below = start(&its, app.join("made/here"), true, None).await.unwrap();
        assert!(app.join("made/here").is_dir());
        // The one below has only that.
        let s = known(&below).await;
        let e = start(&by(s.harness_session), app, false, None).await.unwrap_err().to_string();
        assert!(e.contains("app/made/here, or below it"), "{e}");
        for id in [there, fork, below] {
            self.end(&s.node_id, &id).await;
        }
    }
}

fn options(home: &Path, name: &str, hub: &str) -> Options {
    let mut o = Options::new(name, home.join("st"));
    o.hub = Some(Hub::direct(hub, format!("t-{name}")));
    o.claude = "claude".into();
    o.spawn_roots = vec![home.join("work")];
    o.tuning.shell = "/bin/sh".into();
    o.tuning.transcript_poll = Duration::from_millis(20);
    let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
    // What the script calls is where the tests' own PATH has it.
    let path: Vec<String> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| format!("{:?}", d.to_string_lossy()))
        .collect();
    let profiles = format!(
        "[profiles.box]\nbackend = \"{backend}\"\nstate_dir = \"~/st/box\"\ntoken_file = \"~/token\"\n\
         readonly = [\"~/bin\"]\npath = [\"~/bin\", {}]\n",
        path.join(", ")
    );
    o.profiles = Profiles::parse(&profiles, home).unwrap();
    o.machine = Some(Machine { wrapper_socket: home.join("w.sock"), ..Machine::of(home) });
    o
}

fn own(home: &Path, id: &str) -> PathBuf {
    home.join("st/box/s").join(&id.replace('-', "")[..16]).join("claude")
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_of_a_sandbox_go_on_and_are_forked_each_in_a_directory_of_its_own() {
    if std::env::var_os("SAARTHI_BOXES").is_none() && !can_box() {
        return eprintln!("no sandbox can start here, skipping");
    }
    let tmp = tempfile::Builder::new().prefix("c").tempdir_in(Path::new("/tmp").canonicalize().unwrap()).unwrap();
    let dir = tmp.path();
    // SAFETY: this file has one test, and nothing of it reads them yet.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", dir) };
    for name in ["a", "b"] {
        let home = dir.join(name);
        std::fs::create_dir_all(home.join("work/app")).unwrap();
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("token"), "tok").unwrap();
        // On the host it is told no config directory.
        let host = format!(": \"${{CLAUDE_CONFIG_DIR:={}}}\"\n", home.join(".claude").display());
        program::write_program(home.join("bin/claude"), CLAUDE.replacen('\n', &format!("\n{host}"), 1));
    }
    // One of the time when a profile's sessions shared a directory, which no node has read yet.
    let (a_home, b_home) = (dir.join("a"), dir.join("b"));
    let cwd = a_home.join("work/app").to_string_lossy().into_owned();
    let old = uuid();
    let before = saarthi_node::sessions::transcript_path(&a_home.join("st/box/claude"), &cwd, &old);
    std::fs::create_dir_all(before.parent().unwrap()).unwrap();
    let line = |id: &str, kind: &str, more: &str| {
        format!(
            r#"{{"parentUuid":null,"isSidechain":false,"type":"{kind}",{more},"uuid":"{id}","timestamp":"2026-12-01T10:00:00.000Z","cwd":"{cwd}","sessionId":"{old}"}}"#
        )
    };
    let asked = line("o1", "user", r#""message":{"role":"user","content":"long ago"}"#);
    let over = line("o2", "system", r#""subtype":"turn_duration","durationMs":5"#);
    std::fs::write(&before, format!("{asked}\n{over}\n")).unwrap();
    // A node looks for what was written since it last did, and these have never.
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options().append(true).open(&before).unwrap().set_modified(later).unwrap();

    // Found on the host by the PATH that the login shell's profile sets, in a home that is the test's: a session has not the
    // PATH that the node was started with where the system's own profile sets another, and would find the real one.
    std::fs::write(a_home.join(".profile"), format!("PATH=\"{}:$PATH\"\n", a_home.join("bin").display())).unwrap();
    unsafe { std::env::set_var("HOME", &a_home) };
    let f = Fleet::start(dir).await;
    let (a, b) = (f.node("a").await, f.node("b").await);

    // Each asks who it is, by its own socket and from inside, and says with that that it is somebody else.
    let app = a_home.join("work/app");
    std::fs::write(app.join("nothing"), [0; 5]).unwrap();
    let hello = "curl -s --http2-prior-knowledge --unix-socket \"$SAARTHI_SOCKET\" -H 'content-type: application/grpc' \
                 -H 'te: trailers' -H 'authorization: Bearer t-client' -H 'saarthi-session: s_another' --data-binary @nothing \
                 http://x/saarthi.control.v2.Hub/Hello";
    std::fs::write(app.join("cmd"), hello).unwrap();
    let (one, two) = (f.spawn(&a, &cwd, "box", "first").await, f.spawn(&a, &cwd, "box", "second").await);
    for id in [&one, &two] {
        let own = f.session(id, |s| !s.harness_session.is_empty()).await.harness_session;
        f.transcript(id, TURN).await;
        let said = std::fs::read(app.join(format!("said.{own}"))).unwrap();
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains(&format!("session:{id}")), "{said:?}");
    }
    std::fs::remove_file(app.join("cmd")).unwrap();
    f.starts_others_in_its_own_directory_alone(&a_home, &two).await;
    for id in [&one, &two] {
        let path = f.transcript(id, TURN).await;
        let s = f.session(id, |_| true).await;
        assert_eq!(
            path,
            saarthi_node::sessions::transcript_path(&own(&a_home, &s.harness_session), &cwd, &s.harness_session)
        );
        let all = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten();
        assert_eq!(all.filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")).count(), 1, "its own alone");
        // What the first noted of the project.
        assert!(path.with_file_name("memory").join("first.md").exists());
    }

    // In history, under their profile, the one of before too; resumed in place; and from the hub's copy.
    let mut names = Vec::new();
    for _ in 0..1000 {
        let all = HistoryRequest { limit: 10, ..Default::default() };
        let all = f.c.clone().history(req(all)).await.unwrap().into_inner().sessions;
        names = all.into_iter().map(|h| (h.first_prompt, h.session.unwrap())).collect();
        if names.iter().any(|(first, _)| first == "long ago") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for said in ["first", "second", "long ago"] {
        let (_, s) =
            names.iter().find(|(first, _)| first == said).unwrap_or_else(|| panic!("{said} is not in history"));
        assert_eq!(s.profile, "box", "{said}");
    }
    let old = names.into_iter().find(|(first, _)| first == "long ago").unwrap().1;
    f.resume(&a, &old.id, "again").await;
    let now = f.transcript(&old.id, 2 + TURN).await;
    assert!(now.starts_with(own(&a_home, &old.harness_session)) && !before.exists(), "{}", now.display());

    f.end(&a, &one).await;
    f.resume(&a, &one, "third").await;
    let path = f.transcript(&one, 2 * TURN).await;
    f.end(&a, &one).await;
    let its = f.session(&one, |_| true).await.harness_session;
    std::fs::remove_dir_all(own(&a_home, &its).parent().unwrap()).unwrap();
    f.resume(&a, &one, "fourth").await;
    assert_eq!(f.transcript(&one, 3 * TURN).await, path);

    // A fork in its profile, out of it, into it again, and onto the other machine in its own there. Each begins with the
    // conversation and one line that says where it goes on.
    let whole = 3 * TURN + 1 + TURN;
    let same = f.fork((&a, &one), (&a, cwd.clone()), None, "fifth").await;
    let id = f.session(&same, |s| !s.harness_session.is_empty()).await.harness_session;
    assert!(f.transcript(&same, whole).await.starts_with(own(&a_home, &id)));
    let out = f.fork((&a, &one), (&a, cwd.clone()), Some(""), "sixth").await;
    let path = f.transcript(&out, whole).await;
    assert!(path.starts_with(a_home.join(".claude")), "{}", path.display());
    let known = |config: &Path| {
        let memory = saarthi_node::sessions::transcript_path(config, &cwd, "x").with_file_name("memory");
        memory.join("fourth.md").exists()
    };
    assert!(known(&a_home.join(".claude")), "the profile's memory went with it");
    let back = f.fork((&a, &out), (&a, cwd.clone()), Some("box"), "seventh").await;
    let id = f.session(&back, |s| !s.harness_session.is_empty()).await.harness_session;
    assert!(f.transcript(&back, whole + 1 + TURN).await.starts_with(own(&a_home, &id)));
    assert_eq!(f.session(&back, |_| true).await.profile, "box");
    let there = f.fork((&a, &one), (&b, f.app("b")), None, "eighth").await;
    let id = f.session(&there, |s| !s.harness_session.is_empty()).await.harness_session;
    assert!(f.transcript(&there, whole).await.starts_with(own(&b_home, &id)));
    let memory = saarthi_node::sessions::transcript_path(&b_home.join("st/box/claude"), &f.app("b"), "x");
    assert!(memory.with_file_name("memory").join("first.md").exists(), "the memory went along");

    for n in f.nodes {
        n.stop().await;
    }
}

fn uuid() -> String {
    let mut b = [0u8; 16];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").unwrap(), &mut b).unwrap();
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-4{}-8{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..])
}

fn can_box() -> bool {
    // Inside another sandbox, as a Nix build is on macOS, one that allows all starts and one that denies does not.
    const DENIES: &str = "(version 1)(deny default)(allow process*)(allow file-read*)";
    if cfg!(target_os = "linux") {
        return saarthi_node::containment::bubblewrap::ready(saarthi_node::containment::Network::Open).is_ok();
    }
    let mut tried = std::process::Command::new("/usr/bin/sandbox-exec");
    tried.args(["-p", DENIES, "/usr/bin/true"]).status().is_ok_and(|s| s.success())
}
