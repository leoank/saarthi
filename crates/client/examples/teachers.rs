//! yajna's `learn/driver/saarthi.rs`, by which it runs the teachers of its lessons as sessions, on this library: every
//! method of its trait with what each promises (docs/cleanup-plan.md, Appendix F). What is yajna's own is above the line.
//! `crates/hub/tests/teachers.rs` runs it.

use std::path::Path;
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, PartialEq)]
pub enum Failed {
    /// it could not be asked: it may be the next time
    Unreached(String),
    /// it was, and said no
    Refused(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Works {
    Busy,
    Idle,
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub id: String,
    pub tool: String,
    pub input: String,
}

pub trait Driver: Send + Sync {
    /// Start a session in `cwd` on `prompt`; its ID.
    fn start(&self, cwd: &Path, prompt: &str, labels: &[(&str, &str)]) -> Result<String, Failed>;
    /// The sessions that are there with this label, for a start whose answer was lost.
    fn find(&self, label: (&str, &str)) -> Result<Vec<String>, Failed>;
    fn prompt(&self, session: &str, text: &str) -> Result<(), Failed>;
    fn resume(&self, session: &str, text: &str) -> Result<(), Failed>;
    /// Whether a session works, when it is one this started and can be heard of.
    fn works(&self, session: &str) -> Option<Works>;
    /// The error a session's last turn ended on, as its harness said it.
    fn error(&self, session: &str) -> Option<String>;
    fn held(&self, session: &str) -> Vec<Held>;
    fn answer(&self, session: &str, held: &str, allow: bool) -> Result<(), Failed>;
    /// Why nothing is heard of the sessions now.
    fn silent(&self) -> Option<String>;
    /// Say on `tx` whenever a session's state changes, from now on.
    fn tell(&self, tx: Sender<()>);
    /// What a start from `root` would meet: whether each thing is as it should be, and what it is.
    fn check(&self, root: &Path) -> Vec<(bool, String)>;
}

/// Of `~/.config/yajna/learn.toml`.
pub struct Config {
    pub hub: String,
    pub token_file: String,
    pub node: String,
    pub model: String,
}

// ---- the driver ----

use std::future::Future;
use std::time::Duration;

use saarthi_client::facts::Reason;
use saarthi_client::v2::{Bounds, Filter, Life, NodeAct, State};
use saarthi_client::{Failure, Hub, On, Seen, Token, mine};
use tokio::sync::watch::Receiver;

/// How long a call may take.
const CALL: Duration = Duration::from_secs(20);

pub struct Teachers {
    cfg: Config,
    hub: Hub,
    seen: Receiver<Seen>,
    runtime: tokio::runtime::Runtime,
}

impl From<Failure> for Failed {
    fn from(e: Failure) -> Failed {
        match e {
            Failure::Unreached { .. } | Failure::Unsure { .. } | Failure::Away { .. } => {
                Failed::Unreached(e.to_string())
            }
            e => Failed::Refused(format!("the hub says: {e}")),
        }
    }
}

/// What a teacher is held to, on whatever client its session is seen.
fn teacher() -> Bounds {
    Bounds {
        allowed_tools: vec!["Bash(yajna learn:*)".into()],
        disallowed_tools: vec!["Edit".into(), "Write".into()],
        ..Default::default()
    }
}

impl Teachers {
    pub fn new(cfg: Config) -> Result<Teachers, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build();
        let runtime = runtime.map_err(|e| format!("runtime: {e}"))?;
        let _in = runtime.enter();
        let token = Token::File(cfg.token_file.clone().into());
        let hub = Hub::at(&cfg.hub, token).map_err(|e| e.to_string())?.patience(CALL);
        // those that ended too: one is taken up again
        let seen = hub.watch(Filter { life: Life::Both.into(), ..mine() }).keep();
        drop(_in);
        Ok(Teachers { cfg, hub, seen, runtime })
    }

    fn call<T>(&self, made: impl Future<Output = Result<T, Failure>>) -> Result<T, Failed> {
        Ok(self.runtime.block_on(made)?)
    }

    /// Returns once the watch has heard that a session works, which the hub told it before it answered.
    async fn heard(&self, session: &str) {
        let works = |s: &Seen| s.sessions.get(session).is_some_and(|s| s.state() != State::Idle);
        let mut seen = self.seen.clone();
        let _ = tokio::time::timeout(Duration::from_secs(1), seen.wait_for(works)).await;
    }
}

impl Driver for Teachers {
    fn start(&self, cwd: &Path, prompt: &str, labels: &[(&str, &str)]) -> Result<String, Failed> {
        self.call(async {
            let on = On::node(&self.cfg.node).dir(cwd.to_string_lossy());
            let start = self.hub.start(on).prompt(prompt).labels(labels.iter().copied());
            let session = start.model(&self.cfg.model).mode("auto").bounds(teacher()).await?;
            self.heard(session.id()).await;
            Ok(session.id().to_string())
        })
    }

    fn find(&self, (key, value): (&str, &str)) -> Result<Vec<String>, Failed> {
        let labels = [(key.to_string(), value.to_string())].into();
        let there = self.call(self.hub.sessions(Filter { life: Life::Live.into(), labels, ..mine() }))?;
        Ok(there.into_iter().map(|s| s.id).collect())
    }

    fn prompt(&self, session: &str, text: &str) -> Result<(), Failed> {
        self.call(async {
            self.hub.session(session).send(text).await?;
            self.heard(session).await;
            Ok(())
        })
    }

    fn resume(&self, session: &str, text: &str) -> Result<(), Failed> {
        self.call(async {
            self.hub.session(session).resume().prompt(text).model(&self.cfg.model).await?;
            self.heard(session).await;
            Ok(())
        })
    }

    fn works(&self, session: &str) -> Option<Works> {
        let seen = self.seen.borrow();
        // what was last heard may be long over
        let s = seen.sessions.get(session).filter(|_| seen.away.is_none())?;
        Some(match s.state() {
            State::Ended => Works::Ended,
            State::Idle => Works::Idle,
            _ => Works::Busy,
        })
    }

    fn error(&self, session: &str) -> Option<String> {
        let seen = self.seen.borrow();
        let s = seen.sessions.get(session).filter(|s| matches!(s.state(), State::Idle | State::Ended))?;
        let last = s.last_turn.as_ref().filter(|t| t.reason() == Reason::Error)?;
        Some(last.error.clone())
    }

    fn held(&self, session: &str) -> Vec<Held> {
        let seen = self.seen.borrow();
        let its = seen.requests.values().filter(|r| r.session == session).cloned();
        its.map(|r| Held { id: r.id, tool: r.tool.unwrap_or_default().name, input: r.input_json }).collect()
    }

    fn answer(&self, session: &str, held: &str, allow: bool) -> Result<(), Failed> {
        if !self.held(session).iter().any(|h| h.id == held) {
            return Err(Failed::Refused("that is no longer asked".into()));
        }
        self.call(async {
            match allow {
                true => self.hub.allow(held).await,
                false => self.hub.deny(held, "the learner, whose machine this is, does not allow it").await,
            }
        })
    }

    fn silent(&self) -> Option<String> {
        self.seen.borrow().away.clone()
    }

    fn tell(&self, tx: Sender<()>) {
        let mut seen = self.seen.clone();
        self.runtime.spawn(async move { while seen.changed().await.is_ok() && tx.send(()).is_ok() {} });
    }

    fn check(&self, root: &Path) -> Vec<(bool, String)> {
        let asked = self.call(async { Ok((self.hub.hello().await?, self.hub.nodes().await?)) });
        let (hello, nodes) = match asked {
            Ok(asked) => asked,
            Err(Failed::Unreached(why) | Failed::Refused(why)) => return vec![(false, why)],
        };
        let mut out = Vec::new();
        let file = &self.cfg.token_file;
        if others_read(file) {
            out.push((true, format!("others on this machine can read the token file {file}: chmod 600 it")));
        }
        let you = hello.you.unwrap_or_default().launcher;
        out.push((true, format!("the hub {} answers, and yajna is {you} there", self.cfg.hub)));
        let name = &self.cfg.node;
        out.push(match nodes.iter().find(|n| n.name == *name || n.id == *name) {
            None => (false, format!("the hub knows no node {name}")),
            Some(n) if !n.connected => (false, format!("the node {name} is not connected")),
            Some(n) if !n.can.contains(&NodeAct::Start.into()) => {
                (false, format!("yajna may start no session on the node {name}"))
            }
            Some(n) if !n.spawn_roots.iter().any(|r| root.starts_with(r)) => {
                let roots = n.spawn_roots.join(", ");
                (false, format!("the node {name} starts sessions under {roots}, and this notebook is not there"))
            }
            Some(_) => (true, format!("the node {name} is connected, and may start sessions here")),
        });
        out
    }
}

#[cfg(unix)]
fn others_read(file: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o077 != 0)
}

#[cfg(not(unix))]
fn others_read(_: &str) -> bool {
    false
}

// ---- yajna's `doctor`, for the example ----

fn main() {
    let mut args = std::env::args().skip(1);
    let mut arg = || args.next().expect("<hub> <token file> <node> <directory>");
    let cfg = Config { hub: arg(), token_file: arg(), node: arg(), model: String::new() };
    let root = arg();
    for (ok, what) in Teachers::new(cfg).expect("a hub").check(Path::new(&root)) {
        println!("{} {what}", if ok { "ok " } else { "not" });
    }
}
