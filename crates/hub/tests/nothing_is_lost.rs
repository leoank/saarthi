//! Whatever is killed and when, the hub has in the end every line that a transcript has, each file's in its
//! order. The hub and a node run as processes of their own and are killed with SIGKILL at random, the hub's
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

use saarthi_hub::db::Db;
use saarthi_node::outbox::Outbox;
use saarthi_node::registry::Record;
use saarthi_node::sessions::Sessions;
use saarthi_node::{link, pending::Pending};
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

/// Copies the hub's database, all of its files, over what is there.
fn copy_db(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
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
}

impl Said {
    /// Writes `n` lines more to a transcript, some not for the hub, one of them in two halves.
    fn write(&mut self, dir: &Path, session: &str, sub: Option<usize>, n: usize, dice: &mut Dice) {
        let (name, path) = match sub {
            None => (session.to_string(), format!("{session}.jsonl")),
            Some(k) => (format!("{session}.{k}"), format!("{session}/subagents/agent-{k}.jsonl")),
        };
        let path = dir.join(".claude/projects/-w").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (path, ids) = self.files.entry(name.clone()).or_insert((path, Vec::new()));
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        for i in 0..n {
            let id = format!("{name}/{}", ids.len());
            let size = if dice.roll(40) == 0 { 300_000 } else { dice.roll(300) };
            let mut line = json!({"type": "user", "uuid": id, "sessionId": session, "cwd": "/w",
                "isSidechain": sub.is_some(), "message": {"content": "x".repeat(size)}});
            // A transcript begins with what was asked, by which the node knows where its session is.
            if dice.roll(6) == 0 && !ids.is_empty() {
                line = json!({"type": "file-history-snapshot", "messageId": id});
            } else {
                ids.push(id);
            }
            let line = format!("{line}\n");
            let (a, b) = line.split_at(line.len() / 2);
            file.write_all(a.as_bytes()).unwrap();
            if i == n / 2 {
                std::thread::sleep(Duration::from_millis(dice.roll(15) as u64));
            }
            file.write_all(b.as_bytes()).unwrap();
        }
    }
}

/// What the hub at `db` has, by each transcript's name.
async fn stored(db: &Db) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (s, ..) in db.history("", i64::MAX, 9999, &Default::default()).await.unwrap() {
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
    let _hub = a_hub.unwrap_or_else(|| hub(dir, &addr));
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
            return;
        }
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
