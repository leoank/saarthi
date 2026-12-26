//! What a session's connections came to, by host and port, for `saarthi why`: a small file a session in the node's state
//! directory, which no sandbox reaches, and a notice in the session for each host that was refused.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_proto::event::v2::{Fact, Item, Role, fact};
use serde::{Deserialize, Serialize};

use super::rules::Verdict;
use crate::outbox::{Outbox, now_ms};

/// A session can name hosts without an end, and none of this is to grow with them. So many are kept of each kind apart, the
/// first half and the latest: junk that is refused takes no place of what was let through, nor hides what came before it.
const MOST: usize = 500;
/// Of one host so many ports are told apart.
const PORTS: usize = 8;
const MOST_NOTICES: usize = 20;

/// How many sessions' files are kept.
const KEPT: usize = 200;

/// How long counts wait to be written.
const SAVE: Duration = Duration::from_secs(1);

pub fn dir(state: &Path) -> PathBuf {
    state.join("egress")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Allowed,
    Refused,
    /// By an audit, which let it through.
    Would,
    /// It was allowed and could not be reached.
    Failed,
}

/// One host and port, and what became of the connections to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub to: String,
    pub what: What,
    /// The entry of the list that let it through, or why it was refused.
    pub why: String,
    pub times: u64,
    pub first_ms: i64,
    pub last_ms: i64,
}

impl Line {
    fn host(&self) -> &str {
        self.to.rsplit_once(':').map_or(&self.to, |(host, _)| host)
    }
}

/// What a session's file holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// The session, by the id that it is listed by.
    pub session: String,
    pub profile: String,
    pub cwd: String,
    pub audit: bool,
    pub lines: Vec<Line>,
    /// Connections to hosts beyond as many as are told apart.
    pub more: u64,
}

impl Told {
    fn add(&mut self, to: String, what: What, why: String, now: i64) {
        let mut new = Line { to, what, why, times: 1, first_ms: now, last_ms: now };
        if self.counted(&new) {
            return;
        }
        let kind = |l: &Line| l.what == what;
        if self.lines.iter().filter(|l| kind(l) && l.host() == new.host()).count() >= PORTS {
            new.to = format!("{}:*", new.host());
            if self.counted(&new) {
                return;
            }
        }
        let mut of_it = self.lines.iter().enumerate().filter(|(_, l)| kind(l)).map(|(n, _)| n);
        if let Some(middle) = of_it.nth(MOST / 2).filter(|_| of_it.count() + MOST / 2 + 1 >= MOST) {
            self.more += self.lines.remove(middle).times;
        }
        self.lines.push(new);
    }

    /// Whether there was a line of the same already.
    fn counted(&mut self, new: &Line) -> bool {
        let same = |l: &&mut Line| l.to == new.to && l.what == new.what && l.why == new.why;
        let line = self.lines.iter_mut().find(same);
        line.map(|l| (l.times, l.last_ms) = (l.times + 1, new.last_ms)).is_some()
    }
}

pub struct Log {
    told: Mutex<Told>,
    file: PathBuf,
    changed: tokio::sync::Notify,
    noticed: Mutex<Vec<String>>,
    outbox: Outbox,
    /// By which the outbox has the session.
    session: String,
}

impl Log {
    /// For the session `id`, whose file goes into `dir`.
    pub fn new(
        outbox: Outbox,
        id: &str,
        dir: &Path,
        profile: &str,
        cwd: &str,
        audit: bool,
    ) -> std::io::Result<Arc<Self>> {
        crate::sockets::private_dir(dir)?;
        sweep(dir);
        let session = outbox.ids().id(id);
        let file = dir.join(format!("{session}.json"));
        // One that goes on adds to what it had.
        let had: Told = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let told = Told { session, profile: profile.into(), cwd: cwd.into(), audit, ..had };
        let (told, noticed) = (Mutex::new(told), Default::default());
        Ok(Arc::new(Self { told, file, changed: Default::default(), noticed, outbox, session: id.into() }))
    }

    /// Counts a connection to `to`, and tells the session of one that was refused.
    pub async fn told(&self, to: String, host: &str, verdict: &Verdict, failed: Option<String>) {
        let audit = self.count(to.clone(), verdict, failed);
        if let Verdict::Refused(why) = verdict {
            self.notice(&to, host, why, audit).await;
        }
    }

    /// Whether it is an audit's.
    pub fn count(&self, to: String, verdict: &Verdict, failed: Option<String>) -> bool {
        let mut told = self.told.lock().unwrap();
        let (what, why) = match (verdict, failed) {
            (_, Some(e)) => (What::Failed, e),
            (Verdict::Allowed(by), None) => (What::Allowed, by.clone()),
            (Verdict::Refused(why), None) if told.audit => (What::Would, why.clone()),
            (Verdict::Refused(why), None) => (What::Refused, why.clone()),
        };
        told.add(to, what, why, now_ms());
        self.changed.notify_one();
        told.audit
    }

    /// Tells it in the session, once for a host.
    async fn notice(&self, to: &str, host: &str, why: &str, audit: bool) {
        let text = {
            let mut noticed = self.noticed.lock().unwrap();
            if noticed.len() > MOST_NOTICES || noticed.iter().any(|h| h == host) {
                return;
            }
            noticed.push(host.to_string());
            match (noticed.len() > MOST_NOTICES, audit) {
                (true, _) => "More hosts were refused, and are not told here: saarthi why has them.".to_string(),
                (_, true) => format!("Not refused yet, as the profile only looks on: {to}. {}", sentence(why)),
                (_, false) => format!("The sandbox refused a connection to {to}: {why}."),
            }
        };
        let id = format!("egress-{}", uuid::Uuid::new_v4().simple());
        let item = Item { id, role: Role::Notice.into(), text, ..Default::default() };
        self.outbox.said(&self.session, vec![Fact { body: Some(fact::Body::Item(item)) }]).await;
    }

    fn save(&self) {
        let told = self.told.lock().unwrap().clone();
        let new = self.file.with_extension("new");
        let done = std::fs::write(&new, serde_json::to_vec(&told).unwrap_or_default());
        if let Err(e) = done.and_then(|()| std::fs::rename(&new, &self.file)) {
            tracing::warn!(file = %self.file.display(), error = %e, "what a sandbox reached was not written down");
        }
    }

    /// Writes it down as it changes, for as long as it is run.
    pub async fn keep(self: Arc<Self>) {
        loop {
            self.changed.notified().await;
            self.save();
            tokio::time::sleep(SAVE).await;
        }
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        if !self.told.lock().unwrap().lines.is_empty() {
            self.save();
        }
    }
}

fn sentence(s: &str) -> String {
    let mut all = s.chars();
    let first = all.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}.", all.as_str())
}

/// Every session's file, the newest first.
pub fn all(dir: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut files: Vec<_> = files.filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    files
}

fn sweep(dir: &Path) {
    for old in all(dir).into_iter().skip(KEPT) {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::node::v2::node_message::Body;

    #[tokio::test]
    async fn a_host_is_told_once_and_counted_each_time_and_neither_grows_without_end() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1024);
        let log = |audit| Log::new(outbox.clone(), "s", dir.path(), "box", "/w", audit).unwrap();
        let one = log(false);
        let no = Verdict::Refused("it is not on this profile's list".into());
        for port in [443, 443, 80] {
            one.told(format!("evil.example:{port}"), "evil.example", &no, None).await;
        }
        one.told("github.com:443".into(), "github.com", &Verdict::Allowed("github: github.com:443".into()), None).await;
        let mut notices = || {
            let mut out = Vec::new();
            while let Ok(m) = rx.try_recv() {
                let Some(Body::Event(e)) = m.body else { continue };
                for f in e.event.unwrap().facts {
                    let Some(fact::Body::Item(i)) = f.body else { panic!() };
                    assert_eq!(i.role(), Role::Notice);
                    out.push(i.text);
                }
            }
            out
        };
        assert_eq!(
            notices(),
            ["The sandbox refused a connection to evil.example:443: it is not on this profile's list."]
        );
        for n in 0..2 * MOST {
            one.told(format!("h{n}.example:443"), &format!("h{n}.example"), &no, None).await;
        }
        let all_of_it = notices();
        assert_eq!(all_of_it.len(), MOST_NOTICES);
        assert!(all_of_it.last().unwrap().contains("saarthi why"));
        let file = one.file.clone();
        drop(one);
        let read = || -> Told { serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap() };
        let told = read();
        // The first of what was refused, the latest, and what was let through.
        let is = |to: &str| told.lines.iter().any(|l| l.to == to);
        assert_eq!((told.lines[0].times, told.lines.len(), told.more as usize), (2, MOST + 1, MOST + 2));
        assert!(is("github.com:443") && is("evil.example:80") && is(&format!("h{}.example:443", 2 * MOST - 1)));
        assert!(!is(&format!("h{MOST}.example:443")));

        // It goes on where it was, and an audit says what it would do.
        let more = log(true);
        more.told("evil.example:443".into(), "evil.example", &no, None).await;
        let said = "Not refused yet, as the profile only looks on: evil.example:443. It is not on this profile's list.";
        assert_eq!(notices(), [said]);
        drop(more);
        let told = read();
        assert_eq!((told.audit, told.more as usize, told.lines.last().unwrap().what), (true, MOST + 2, What::Would));

        // One host's ports are told together from some on.
        let ports = log(false);
        for port in 1..=100 {
            ports.told(format!("[::1]:{port}"), "[::1]", &no, None).await;
        }
        drop(ports);
        let told = read();
        let of_it: Vec<_> = told.lines.iter().filter(|l| l.host() == "[::1]").collect();
        assert_eq!((of_it.len(), of_it[PORTS].to.as_str(), of_it[PORTS].times), (PORTS + 1, "[::1]:*", 92));
    }
}
