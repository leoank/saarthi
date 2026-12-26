//! Whatever is killed and when, the hub has in the end every line that a transcript has, each file's in its
//! order, and with them the same of the agents that work within the sessions, live and when it reads its record
//! again. The hub and a node run as processes of their own and are killed with SIGKILL at random, the hub's
//! database is put back to an earlier one, and sessions begin, go on and end meanwhile, some while no node
//! runs. `STEPS=2000 cargo test -p saarthi-hub --test nothing_is_lost` runs it for longer, `SEED=` with
//! the choices of an earlier run.

mod common;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::{Harness, ParseState, claude::Claude, wire};
use saarthi_hub::db::Db;
use saarthi_hub::record::Arrival;
use saarthi_node::outbox::Outbox;
use saarthi_node::registry::Record;
use saarthi_node::sessions::Sessions;
use saarthi_node::transcript::line_record;
use saarthi_node::{link, pending::Pending};
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{Agent, AgentState, Event, Record as Kept, RecordKind};
use serde_json::{Value, json};

/// A node that lives until it is killed: this program again, told by its environment to run
/// `the_node_that_is_killed`. What runs on its machine is in the file `live`.
fn node(dir: &Path, addr: &str) -> Killed {
    let mut node = Command::new(std::env::current_exe().unwrap());
    node.args(["--exact", "the_node_that_is_killed", "--ignored"]).env("NODE_DIR", dir).env("NODE_HUB", addr);
    Killed(node.stdout(Stdio::null()).stderr(log(dir, "node.log")).spawn().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by the test beside it, as a process of its own"]
async fn the_node_that_is_killed() {
    let Ok(dir) = std::env::var("NODE_DIR").map(PathBuf::from) else { return };
    tracing_subscriber::fmt().with_ansi(false).with_writer(std::io::stderr).init();
    let (outbox, rx) = Outbox::new(1024);
    outbox.remember_in(dir.join("transcripts.json"));
    outbox.ids().remember_in(dir.join("session-ids"));
    let sessions = Arc::new(Sessions::new(dir.join(".claude"), outbox.clone(), Duration::from_millis(10), Vec::new()));
    let hub = std::env::var("NODE_HUB").unwrap();
    let cfg = link::Config {
        hub: saarthi_node::hub_client::HubClient::new(format!("http://{hub}").into(), "t-node".into()),
        name: "test-node".into(),
        buffer_cap: 60,
        unacked: Some(dir.join("unacked")),
        asked: None,
        terminal: None,
        shells: Default::default(),
    };
    let parts = common::parts(&cfg.hub, &sessions, &Pending::new(outbox));
    let scan = || {
        let live = std::fs::read_to_string(dir.join("live")).unwrap_or_default();
        let record = |id: &str| Record {
            pid: std::process::id(),
            session_id: id.into(),
            cwd: "/w".into(),
            started_at: 1,
            status: "busy".into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        live.lines().map(record).collect::<Vec<_>>()
    };
    sessions.apply_registry(&scan()).await;
    tokio::spawn(link::run(cfg, rx, parts));
    loop {
        tokio::time::sleep(Duration::from_millis(15)).await;
        sessions.apply_registry(&scan()).await;
    }
}

fn log(dir: &Path, name: &str) -> Stdio {
    std::fs::OpenOptions::new().create(true).append(true).open(dir.join(name)).unwrap().into()
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn hub(dir: &Path, addr: &str) -> Killed {
    let mut hub = Command::new(env!("CARGO_BIN_EXE_saarthi-hub"));
    hub.args(["--listen", addr, "--db", "db/hub.db", "--node-tokens", "nodes", "--client-tokens", "clients"]);
    Killed(hub.current_dir(dir).stdout(Stdio::null()).stderr(log(dir, "hub.log")).spawn().unwrap())
}

/// Copies the hub's database, all of its files, over what is there. The hub's socket is beside them, and is none.
fn copy_db(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten().filter(|f| f.file_type().unwrap().is_file()) {
        std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
    }
}

/// Choices that follow from a seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
}

/// Every transcript there is, by its lines' common name, with the ids the hub is to have.
#[derive(Default)]
struct Said {
    files: BTreeMap<String, (PathBuf, Vec<String>)>,
    now_ms: i64,
}

/// The id of a session's `k`th agent.
fn agent(session: &str, k: usize) -> String {
    format!("a{:0>12x}{k:04x}", session[1..].parse::<u64>().unwrap())
}

impl Said {
    /// Writes lines to a transcript, one of them in two halves, each under an id of its own unless it is not for
    /// the hub.
    fn append(&mut self, dir: &Path, session: &str, sub: Option<usize>, lines: Vec<Value>, dice: &mut Dice) {
        let (name, path) = match sub {
            None => (session.to_string(), format!("{session}.jsonl")),
            Some(k) => (format!("{session}.{k}"), format!("{session}/subagents/agent-{}.jsonl", agent(session, k))),
        };
        let path = dir.join(".claude/projects/-w").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (path, ids) = self.files.entry(name.clone()).or_insert((path, Vec::new()));
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        let half = lines.len() / 2;
        for (i, mut line) in lines.into_iter().enumerate() {
            if line["type"] != "file-history-snapshot" {
                let id = format!("{name}/{}", ids.len());
                if line["type"] == "assistant" {
                    line["message"]["id"] = id.clone().into();
                }
                // Each a little later than the last, as no two are written at once.
                self.now_ms = (self.now_ms + 1).max(saarthi_node::outbox::now_ms());
                line["timestamp"] = jiff::Timestamp::from_millisecond(self.now_ms).unwrap().to_string().into();
                (line["uuid"], line["sessionId"], line["cwd"]) = (id.clone().into(), session.into(), "/w".into());
                if let Some(k) = sub {
                    (line["isSidechain"], line["agentId"]) = (true.into(), agent(session, k).into());
                }
                ids.push(id);
            }
            let line = format!("{line}\n");
            let (a, b) = line.split_at(line.len() / 2);
            file.write_all(a.as_bytes()).unwrap();
            if i == half {
                std::thread::sleep(Duration::from_millis(dice.roll(15) as u64));
            }
            file.write_all(b.as_bytes()).unwrap();
        }
    }

    /// `n` lines more of a session or of an agent of it, which is started by its first; some are not for the hub.
    fn write(&mut self, dir: &Path, session: &str, sub: Option<usize>, n: usize, dice: &mut Dice) {
        let name = sub.map_or(session.to_string(), |k| format!("{session}.{k}"));
        // A transcript begins with what was asked, by which the node knows where its session is.
        let mut first = !self.files.contains_key(&name);
        if let Some(k) = sub.filter(|_| first) {
            let (call, id) = (format!("start-{k}"), agent(session, k));
            let beside = dir.join(".claude/projects/-w").join(session).join("subagents");
            std::fs::create_dir_all(&beside).unwrap();
            // Its model is said here alone.
            let about = json!({"agentType": "Explore", "model": "haiku", "toolUseId": call});
            std::fs::write(beside.join(format!("agent-{id}.meta.json")), about.to_string()).unwrap();
            let input = json!({"description": format!("the {k}th"), "subagent_type": "Explore"});
            let result = json!({"status": "async_launched", "agentId": id});
            let start = vec![called("Agent", &call, input), returned(&call, result)];
            self.append(dir, session, None, start, dice);
        }
        let mut lines = Vec::new();
        for _ in 0..n {
            let size = if dice.roll(40) == 0 { 300_000 } else { dice.roll(300) };
            lines.push(match dice.roll(6) {
                0 if !first => json!({"type": "file-history-snapshot", "messageId": "f"}),
                1 if !first => called("Bash", &format!("{name}-{}", dice.roll(1 << 30)), json!({"command": "ls"})),
                _ => json!({"type": "user", "message": {"content": "x".repeat(size)}}),
            });
            first = false;
        }
        self.append(dir, session, sub, lines, dice);
    }

    /// Something becomes of an agent, which is said in its session's own lines.
    fn becomes(&mut self, dir: &Path, session: &str, k: usize, dice: &mut Dice) -> &'static str {
        let id = agent(session, k);
        let note = |status: &str, summary: &str| {
            let text = format!(
                "<task-notification><task-id>{id}</task-id><status>{status}</status><summary>{summary}</summary><result>So.</result></task-notification>"
            );
            json!({"type": "user", "origin": {"kind": "task-notification"}, "message": {"content": text}})
        };
        let (what, lines) = match dice.roll(5) {
            0 => ("is woken", vec![returned("wake", json!({"resumedAgentId": id}))]),
            1 => ("waits", vec![note("completed", "it is waiting on its own background work")]),
            2 => ("fails", vec![note("failed", "it failed")]),
            _ => ("is done", vec![note("completed", "it finished")]),
        };
        self.append(dir, session, None, lines, dice);
        what
    }

    /// The agents of every session, by their files read one after the other, whole and in no hurry.
    async fn agents(&self, dir: &Path) -> BTreeMap<String, Vec<Agent>> {
        let db = Db::open(&dir.join("wanted.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        let records = Claude.records().unwrap();
        let mut states: BTreeMap<String, ParseState> = BTreeMap::new();
        for (name, (path, _)) in &self.files {
            let (session, sub) = name.split_once('.').map_or((name.as_str(), None), |(s, k)| (s, Some(k)));
            let live =
                Session { id: session.into(), harness: "claude-code".into(), started_ms: 1, ..Default::default() };
            db.store_session(&node, &live).await.unwrap();
            let st = states.entry(session.to_string()).or_default();
            let of = |time_ms, facts, record| Arrival {
                event: Event { session: session.into(), time_ms, facts, ..Default::default() },
                record: Some(record),
                ..Default::default()
            };
            let mut all = Vec::new();
            for raw in std::fs::read_to_string(path).unwrap().lines() {
                let line = records.read(raw, sub.is_none()).unwrap();
                let facts = records.facts(&line, st);
                let time_ms = facts.first().and_then(|f| f.time_ms).unwrap_or(1);
                if line.kept {
                    all.push(of(time_ms, wire::of_record(&line, &facts), line_record(&line)));
                }
            }
            if let Some(k) = sub {
                let id = agent(session, k.parse().unwrap());
                let about = std::fs::read_to_string(path.with_extension("meta.json")).unwrap();
                let fact = wire::of_agent(&records.agent(&id, &about).unwrap()).unwrap();
                all.push(of(1, vec![fact], Kept { kind: RecordKind::Agent.into(), id, body: about.into() }));
            }
            db.ingest(&node, all).await.unwrap();
        }
        let out = agents(&db).await;
        db.close().await;
        out
    }
}

fn called(name: &str, id: &str, input: Value) -> Value {
    let usage = json!({"input_tokens": 3, "output_tokens": 5});
    let call = json!([{"type": "tool_use", "id": id, "name": name, "input": input}]);
    json!({"type": "assistant", "message": {"model": "claude-haiku-5-5", "usage": usage, "content": call}})
}

fn returned(id: &str, more: Value) -> Value {
    let result = json!([{"type": "tool_result", "tool_use_id": id, "content": "ok"}]);
    json!({"type": "user", "toolUseResult": more, "message": {"content": result}})
}

/// What the hub at `db` says of the agents of each session, by the harness's name for that. That its session
/// ended first, and when, no line says.
async fn agents(db: &Db) -> BTreeMap<String, Vec<Agent>> {
    let mut out = BTreeMap::new();
    for s in db.sessions(&Default::default()).await.unwrap() {
        let mut agents = db.agents(&s.id).await.unwrap();
        for a in &mut agents {
            if matches!(a.state(), AgentState::Working | AgentState::Waiting | AgentState::Lost) {
                (a.state, a.since_ms, a.silent) = (AgentState::Working.into(), 0, false);
            }
        }
        if !agents.is_empty() {
            out.insert(if s.harness_session.is_empty() { s.id } else { s.harness_session }, agents);
        }
    }
    out
}

/// What the hub at `db` has, by each transcript's name.
async fn stored(db: &Db) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (s, ..) in db.history(i64::MAX, 9999, &Default::default()).await.unwrap() {
        for (_, raw) in db.transcript(&s.id, 0, 1_000_000).await.unwrap() {
            let id = serde_json::from_str::<Value>(&raw).unwrap()["uuid"].as_str().unwrap().to_string();
            let (file, _) = id.rsplit_once('/').unwrap();
            assert_eq!(file.split('.').next().unwrap(), s.harness_session, "{id} is in the wrong session");
            out.entry(file.to_string()).or_default().push(id);
        }
    }
    out
}

/// What it does not see: anything of an event but its line's id and place, so no turn, hook, count or title; a
/// kill in the middle of a write, or a machine that loses its power; a transcript that is rewritten, a session
/// that is deleted, a node that loses its state; and what happens after the first moment at which all is there.
#[tokio::test(flavor = "multi_thread")]
async fn the_hub_has_every_line_in_the_end_whatever_was_killed() {
    let from_env = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let seed = from_env("SEED").unwrap_or_else(|| saarthi_node::outbox::now_ms() as u64);
    let steps = from_env("STEPS").unwrap_or(120);
    println!("SEED={seed} STEPS={steps}");
    let mut dice = Dice(seed | 1);
    let home = tempfile::tempdir().unwrap();
    let dir = &if std::env::var("KEEP").is_ok() { home.keep() } else { home.path().to_path_buf() };
    println!("{}", dir.display());
    std::fs::create_dir(dir.join("db")).unwrap();
    std::fs::write(dir.join("nodes"), "test-node t-node\n").unwrap();
    std::fs::write(dir.join("clients"), "c t-client\n").unwrap();
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();

    let (mut said, mut live, mut begun) = (Said::default(), Vec::<String>::new(), 0);
    let (mut a_node, mut a_hub) = (Some(node(dir, &addr)), Some(hub(dir, &addr)));
    // What was there before the first node is not looked for.
    while !dir.join("transcripts.json").exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let (mut did, mut kept) = (Vec::new(), false);
    for step in 0..steps {
        let what = match dice.roll(20) {
            0..=1 => {
                begun += 1;
                live.push(format!("s{begun}"));
                std::fs::write(dir.join("live"), live.join("\n")).unwrap();
                said.write(dir, &format!("s{begun}"), None, 1 + dice.roll(80), &mut dice);
                format!("s{begun} begins")
            }
            2 if !live.is_empty() => {
                let id = live.remove(dice.roll(live.len()));
                std::fs::write(dir.join("live"), live.join("\n")).unwrap();
                format!("{id} ends")
            }
            // One that runs as a command does, over before anybody looks twice.
            3 => {
                begun += 1;
                let id = format!("s{begun}");
                std::fs::write(dir.join("live"), [live.clone(), vec![id.clone()]].concat().join("\n")).unwrap();
                said.write(dir, &id, None, 1 + dice.roll(80), &mut dice);
                tokio::time::sleep(Duration::from_millis(30)).await;
                std::fs::write(dir.join("live"), live.join("\n")).unwrap();
                format!("{id} begins and ends")
            }
            4..=6 => {
                a_node = if a_node.is_some() { None } else { Some(node(dir, &addr)) };
                format!("node {}", if a_node.is_some() { "starts" } else { "is killed" })
            }
            7..=9 => {
                a_hub = if a_hub.is_some() { None } else { Some(hub(dir, &addr)) };
                format!("hub {}", if a_hub.is_some() { "starts" } else { "is killed" })
            }
            10 => {
                let runs = a_hub.take().is_some();
                let back = kept && dice.roll(2) == 0;
                let (db, copy) = (dir.join("db"), dir.join("copy"));
                if back {
                    copy_db(&copy, &db)
                } else {
                    copy_db(&db, &copy)
                }
                kept = true;
                a_hub = runs.then(|| hub(dir, &addr));
                format!("database {}", if back { "put back" } else { "copied" })
            }
            // Resumed as it ends.
            11 if !live.is_empty() => {
                let id = live.remove(dice.roll(live.len()));
                std::fs::write(dir.join("live"), live.join("\n")).unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
                live.push(id.clone());
                std::fs::write(dir.join("live"), live.join("\n")).unwrap();
                format!("{id} ends and is gone on with")
            }
            12..=13 => {
                // Of one whose session goes on: nothing writes in another's transcript.
                let of = |name: &String| name.split_once('.').is_some_and(|(s, _)| live.iter().any(|l| l == s));
                let all: Vec<String> = said.files.keys().filter(|name| of(name)).cloned().collect();
                if all.is_empty() {
                    continue;
                }
                let (id, k) = all[dice.roll(all.len())].split_once('.').unwrap();
                format!("{id} Some({k}) {}", said.becomes(dir, id, k.parse().unwrap(), &mut dice))
            }
            _ if !live.is_empty() => {
                let id = live[dice.roll(live.len())].clone();
                let sub = (dice.roll(3) == 0).then(|| dice.roll(3));
                let n = 1 + dice.roll(40);
                said.write(dir, &id, sub, n, &mut dice);
                format!("{id} {sub:?} goes on by {n}")
            }
            _ => continue,
        };
        did.push(format!("{step}: {what}"));
        tokio::time::sleep(Duration::from_millis([0, 5, 20, 100, 250][dice.roll(5)])).await;
    }
    let _node = a_node.unwrap_or_else(|| node(dir, &addr));
    let last_hub = a_hub.unwrap_or_else(|| hub(dir, &addr));
    let wanted = said.agents(dir).await;
    let all: BTreeMap<String, Vec<String>> = said
        .files
        .iter()
        .filter(|(_, (_, ids))| !ids.is_empty())
        .map(|(n, (_, ids))| (n.clone(), ids.clone()))
        .collect();
    let mut has = BTreeMap::new();
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(db) = Db::open(&dir.join("db/hub.db")).await {
            has = stored(&db).await;
            db.close().await;
        }
        if has == all {
            break;
        }
    }
    if has == all {
        // Its files beside the lines may come after those.
        let mut has = BTreeMap::new();
        for _ in 0..50 {
            let db = Db::open(&dir.join("db/hub.db")).await.unwrap();
            has = agents(&db).await;
            db.close().await;
            if has == wanted {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let same = |has: &BTreeMap<String, Vec<Agent>>, when: &str| {
            let sessions: std::collections::BTreeSet<&String> = has.keys().chain(wanted.keys()).collect();
            let wrong = sessions.into_iter().filter(|s| has.get(*s) != wanted.get(*s));
            let wrong = wrong.map(|s| format!("{s} has {:#?}\nwanted {:#?}", has.get(s), wanted.get(s)));
            let wrong: Vec<String> = wrong.collect();
            assert!(wrong.is_empty(), "{when}, SEED={seed}\n{}\n{}", did.join("\n"), wrong.join("\n"));
        };
        same(&has, "live");
        drop(last_hub);
        let db = Db::open(&dir.join("db/hub.db")).await.unwrap();
        saarthi_hub::reindex::run(&db, None).await.unwrap();
        same(&agents(&db).await, "read again");
        return;
    }
    let wrong = all.iter().filter_map(|(file, ids)| {
        let has = has.get(file).cloned().unwrap_or_default();
        let at = ids.iter().zip(&has).position(|(a, b)| a != b).unwrap_or(ids.len().min(has.len()));
        (has != *ids).then(|| {
            format!(
                "{file}: {} of {}, unlike from {at}: {:?}",
                has.len(),
                ids.len(),
                has.get(at..has.len().min(at + 5))
            )
        })
    });
    panic!("SEED={seed}\n{}\n{}", did.join("\n"), wrong.collect::<Vec<_>>().join("\n"));
}
