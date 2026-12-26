//! A hub and a node as processes of their own, which a test kills with SIGKILL when it likes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Killed when it is dropped.
pub struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn log(dir: &Path, name: &str) -> Stdio {
    std::fs::OpenOptions::new().create(true).append(true).open(dir.join(name)).unwrap().into()
}

/// The hub of a [`folder`](super::folder).
pub fn hub(dir: &Path, addr: &str) -> Killed {
    let mut hub = Command::new(std::env::var("CARGO_BIN_EXE_saarthi-hub").expect("a test of the hub's own"));
    hub.args(["--listen", addr, "--db", "hub.db", "--node-tokens", "nodes", "--client-tokens", "clients"]);
    hub.args(["--accounts", "accounts"]);
    Killed(hub.current_dir(dir).stdout(Stdio::null()).stderr(log(dir, "hub.log")).spawn().unwrap())
}

/// Its node: this program again, told by its environment to run `the_node_that_is_killed`, a test that is [`run_node`].
pub fn node(dir: &Path, addr: &str) -> Killed {
    let mut node = Command::new(std::env::current_exe().unwrap());
    node.args(["--exact", "the_node_that_is_killed", "--ignored", "--nocapture"])
        .env("NODE_DIR", dir)
        .env("NODE_HUB", addr);
    Killed(node.stdout(Stdio::null()).stderr(log(dir, "node.log")).spawn().unwrap())
}

pub async fn run_node() {
    let Ok(dir) = std::env::var("NODE_DIR").map(PathBuf::from) else { return };
    tracing_subscriber::fmt().with_ansi(false).with_writer(std::io::stderr).init();
    super::node_of(&dir, &std::env::var("NODE_HUB").unwrap()).await.finished().await;
}

/// What both wrote, for a test that fails.
pub fn logs(dir: &Path) -> String {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    format!("{}\n{}", read("node.log"), read("hub.log"))
}

/// Choices that follow from a seed.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
}

/// Runs stories, four at once, each by a seed of its own: as many as `STORIES` says, or one again by its `SEED`.
pub async fn stories<F: Future<Output = ()> + Send + 'static>(usual: u64, story: fn(u64) -> F) {
    if let Ok(seed) = std::env::var("SEED") {
        return story(seed.parse().unwrap()).await;
    }
    let stories: u64 = std::env::var("STORIES").map_or(usual, |n| n.parse().unwrap());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let mut all = tokio::task::JoinSet::new();
    for n in 0..stories {
        if all.len() == 4 {
            all.join_next().await.unwrap().unwrap();
        }
        all.spawn(story(now + n));
    }
    while let Some(done) = all.join_next().await {
        done.unwrap();
    }
}
