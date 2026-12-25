//! yajna's `learn/driver/saarthi.rs` on control v2: every method of its trait, with what each promises.
//! The trait and the three types above the line are yajna's own, from `learn/driver.rs`.

use std::path::Path;
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, PartialEq)]
pub enum Failed {
    Unreached(String),
    Refused(String),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Works {
    Busy,
    Idle,
    Ended,
}
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Held {
    pub id: String,
    pub tool: String,
    pub input: String,
}
pub trait Driver: Send + Sync {
    fn start(&self, cwd: &Path, prompt: &str, labels: &[(&str, &str)]) -> Result<String, Failed>;
    fn find(&self, label: (&str, &str)) -> Result<Vec<String>, Failed>;
    fn prompt(&self, session: &str, text: &str) -> Result<(), Failed>;
    fn resume(&self, session: &str, text: &str) -> Result<(), Failed>;
    fn works(&self, session: &str) -> Option<Works>;
    fn error(&self, session: &str) -> Option<String>;
    fn held(&self, session: &str) -> Vec<Held>;
    fn answer(&self, session: &str, held: &str, allow: bool) -> Result<(), Failed>;
    fn silent(&self) -> Option<String>;
    fn tell(&self, tx: Sender<()>);
    fn check(&self, root: &Path) -> Vec<(bool, String)>;
}

// ---- the driver ----

use std::future::Future;
use std::time::Duration;

use saarthi_proto::control::v2::{Bounds, Filter, Life, NodeAct, State};
use saarthi_proto::event::v2::Reason;
use tonic::{Code, Status};

use crate::sdk::{self, On, Watched, mine};

/// How long a call may take.
const CALL: Duration = Duration::from_secs(30);

pub struct Teachers {
    at: At,
    watched: Watched,
    runtime: tokio::runtime::Runtime,
}

/// Where the hub is and who yajna is there.
#[derive(Clone)]
pub struct At {
    pub hub: String,
    pub token_file: String,
    pub node: String,
    pub model: String,
}

impl From<Status> for Failed {
    fn from(s: Status) -> Failed {
        let said = format!("the hub says: {}", s.message());
        match s.code() {
            Code::Unavailable | Code::DeadlineExceeded | Code::Cancelled | Code::Unknown => Failed::Unreached(said),
            _ => Failed::Refused(said),
        }
    }
}

impl At {
    async fn hub(&self) -> Result<sdk::Hub, Status> {
        // Without what `token_file` says: the token itself may have been put there.
        let unread = |e| Status::failed_precondition(format!("the file that `token_file` names cannot be read: {e}"));
        let token = std::fs::read_to_string(&self.token_file).map_err(unread)?;
        sdk::connect_to(&self.hub, Some(&token)).await
    }
}

impl Teachers {
    pub fn new(at: At) -> Result<Teachers, String> {
        // Anything else may be a token in the wrong place, which a failure to connect would repeat.
        if !at.hub.starts_with("http://") && !at.hub.starts_with("https://") {
            return Err("`hub` is an address, http://<host>:<port>".into());
        }
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build();
        let runtime = runtime.map_err(|e| format!("runtime: {e}"))?;
        let _in = runtime.enter();
        let from = at.clone();
        let connect = move || {
            let at = from.clone();
            async move { at.hub().await }
        };
        let watched = sdk::watched(connect, Filter { life: Life::Both.into(), ..mine() });
        drop(_in);
        Ok(Teachers { at, watched, runtime })
    }

    fn call<T, F>(&self, f: impl FnOnce(sdk::Hub) -> F) -> Result<T, Failed>
    where
        F: Future<Output = Result<T, Status>>,
    {
        let late = |_| Failed::Unreached(format!("{} did not answer", self.at.hub));
        let done = async { f(self.at.hub().await?).await };
        self.runtime.block_on(async { tokio::time::timeout(CALL, done).await.map_err(late)?.map_err(Into::into) })
    }
}

/// What a teacher is held to, on whatever client its session is seen.
fn teacher() -> Bounds {
    Bounds {
        system_prompt: "You teach a lesson. Everything goes through `yajna learn`.".into(),
        allowed_tools: vec!["Bash(yajna learn:*)".into(), "Read".into(), "Grep".into()],
        disallowed_tools: vec!["Edit".into(), "Write".into()],
    }
}

impl Driver for Teachers {
    fn start(&self, cwd: &Path, prompt: &str, labels: &[(&str, &str)]) -> Result<String, Failed> {
        self.call(|hub| async move {
            let on = On::node(&self.at.node).dir(&cwd.to_string_lossy());
            let start = hub.start(on).prompt(prompt).model(&self.at.model).mode("auto").bounds(teacher());
            Ok(labels.iter().fold(start, |s, (k, v)| s.label(k, v)).await?.id)
        })
    }

    fn find(&self, label: (&str, &str)) -> Result<Vec<String>, Failed> {
        let labels = [(label.0.to_string(), label.1.to_string())].into();
        let there = Filter { life: Life::Live.into(), labels, ..mine() };
        self.call(|hub| async move { Ok(hub.list(there).await?.into_iter().map(|s| s.id).collect()) })
    }

    fn prompt(&self, session: &str, text: &str) -> Result<(), Failed> {
        self.call(|hub| async move { hub.session(session).send(text).await })
    }

    fn resume(&self, session: &str, text: &str) -> Result<(), Failed> {
        self.call(|hub| async move { hub.session(session).resume(text, &self.at.model).await.map(|_| ()) })
    }

    fn works(&self, session: &str) -> Option<Works> {
        self.watched.get(|seen| {
            // What was last heard may be long over.
            let s = seen.away.is_none().then(|| seen.sessions.get(session))??;
            Some(match s.state() {
                State::Ended => Works::Ended,
                State::Idle => Works::Idle,
                _ => Works::Busy,
            })
        })
    }

    fn error(&self, session: &str) -> Option<String> {
        self.watched.get(|seen| {
            let s = seen.sessions.get(session).filter(|s| matches!(s.state(), State::Idle | State::Ended))?;
            let last = s.last_turn.as_ref().filter(|t| t.reason() == Reason::Error)?;
            Some(last.error.clone())
        })
    }

    fn held(&self, session: &str) -> Vec<Held> {
        self.watched.get(|seen| {
            let its = seen.requests.values().filter(|r| r.session == session).cloned();
            its.map(|r| Held { id: r.id, tool: r.tool.unwrap_or_default().name, input: r.input_json }).collect()
        })
    }

    fn answer(&self, session: &str, held: &str, allow: bool) -> Result<(), Failed> {
        if !self.held(session).iter().any(|h| h.id == held) {
            return Err(Failed::Refused("that is no longer asked".into()));
        }
        let no = "the learner, whose machine this is, does not allow it";
        self.call(|hub| async move { if allow { hub.allow(held).await } else { hub.deny(held, no).await } })
    }

    fn silent(&self) -> Option<String> {
        self.watched.get(|seen| seen.away.clone())
    }

    fn tell(&self, tx: Sender<()>) {
        let mut watched = self.watched.clone();
        self.runtime.spawn(async move { while watched.next().await && tx.send(()).is_ok() {} });
    }

    fn check(&self, root: &Path) -> Vec<(bool, String)> {
        let asked = self.call(|hub| async move { Ok((hub.hello().await?, hub.nodes().await?)) });
        let (hello, nodes) = match asked {
            Ok(asked) => asked,
            Err(Failed::Unreached(why) | Failed::Refused(why)) => return vec![(false, why)],
        };
        let you = hello.you.unwrap_or_default().launcher;
        let mut out = vec![(true, format!("the hub {} answers, and yajna is {you} there", self.at.hub))];
        #[cfg(unix)]
        if let Ok(m) = std::fs::metadata(&self.at.token_file) {
            use std::os::unix::fs::PermissionsExt;
            let open = m.permissions().mode() & 0o077 != 0;
            let file = &self.at.token_file;
            let others = "is there, and others on this machine can read it: chmod 600 it";
            out.push((true, format!("the token file {file} {}", if open { others } else { "is there" })));
        }
        let name = &self.at.node;
        let node = nodes.iter().find(|n| n.name == *name || n.id == *name);
        let there = |n: &saarthi_proto::control::v2::Node| n.spawn_roots.iter().any(|r| root.starts_with(r));
        out.push(match node {
            None => (false, format!("the hub knows no node {name}")),
            Some(n) if !n.connected => (false, format!("the node {name} is not connected")),
            Some(n) if !n.can.contains(&NodeAct::Start.into()) => (false, format!("yajna may start nothing on {name}")),
            Some(n) if !there(n) => {
                let roots = n.spawn_roots.join(", ");
                (false, format!("the node {name} starts sessions under {roots}, and this notebook is not there"))
            }
            Some(_) => (true, format!("the node {name} is connected, and may start sessions here")),
        });
        out
    }
}
