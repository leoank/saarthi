//! Keeps the machine from idle-sleeping while a session is busy (ADR-0031, ADR-0045): a
//! child process holds the machine up while any known session is busy and is dropped when
//! none is or has only waited an hour for a person, so a laptop whose screen turned off still finishes the turn and keeps its hub
//! link. On macOS the child is `caffeinate -i`; on Linux it is `systemd-inhibit` holding a
//! blocking `idle:sleep` lock around `cat`, which logind grants only where polkit allows
//! it, so the node checks once at start. Where no hold is possible the node reports no
//! keep-awake metrics and a client offers no switch. The state goes out as the health
//! metric `node.keep_awake` (1 while held), and whether the hold is switched on as
//! `node.keep_awake_enabled`. Switched on at start by `--keep-awake`, and from a client at
//! any time (ADR-0034).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::pending::Pending;
use crate::sessions::{Busy, Sessions};

/// How long a session holds the machine that only waits for a person: for a permission, an answer or a choice
/// in a dialog. A phone can answer only a machine that is awake; a night on battery is too long for that.
const WAIT_MOST: Duration = Duration::from_secs(3600);

/// A wait that is seen again so soon after is the same one: a request the node held goes on as a dialog at the
/// terminal.
const SAME_WAIT: Duration = Duration::from_secs(60);

/// The wait of each session that has one.
#[derive(Default)]
struct Waits(HashMap<String, Wait>);

struct Wait {
    since: Instant,
    seen: Instant,
    /// When the session had last written: an answer, as any work, writes, and what waits after it waits anew.
    written_ms: Option<i64>,
}

impl Waits {
    /// Whether one of these holds the machine at `now`.
    fn hold(&mut self, busy: &[Busy], now: Instant) -> bool {
        self.0.retain(|_, w| now.duration_since(w.seen) < SAME_WAIT);
        let mut hold = false;
        for b in busy {
            if !b.waits {
                hold = true;
                continue;
            }
            let new = || Wait { since: now, seen: now, written_ms: b.written_ms };
            let wait = self.0.entry(b.id.clone()).or_insert_with(new);
            if wait.written_ms != b.written_ms {
                *wait = new();
            }
            wait.seen = now;
            hold |= now.duration_since(wait.since) < WAIT_MOST;
        }
        hold
    }
}

/// Whether the hold is on, shared with the health sampler.
pub type Held = Arc<AtomicBool>;

/// What holds the machine up.
#[derive(Clone, Debug)]
pub enum Hold {
    /// macOS: `caffeinate -i`.
    Caffeinate,
    /// Linux: this `systemd-inhibit`.
    Inhibit(PathBuf),
}

const INHIBIT: [&str; 4] = ["--what=idle:sleep", "--who=saarthi", "--mode=block", "--why"];

impl Hold {
    /// The hold this machine allows, if any: on Linux a `systemd-inhibit` found on PATH
    /// that logind lets this user take (no polkit, or a rule that refuses, means none).
    pub async fn detect() -> Option<Self> {
        if cfg!(target_os = "macos") {
            return Some(Self::Caffeinate);
        }
        if !cfg!(target_os = "linux") {
            return None;
        }
        let path = std::env::var_os("PATH")?;
        let inhibit = std::env::split_paths(&path).map(|d| d.join("systemd-inhibit")).find(|p| p.is_file())?;
        Self::check(inhibit).await
    }

    /// Takes the lock once around `true`: the hold is offered only if that succeeds.
    pub async fn check(inhibit: PathBuf) -> Option<Self> {
        let out = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::process::Command::new(&inhibit)
                .args(INHIBIT)
                .arg("checking that keep-awake can hold")
                .arg("true")
                .stdin(Stdio::null())
                .output(),
        )
        .await;
        match out {
            Ok(Ok(o)) if o.status.success() => Some(Self::Inhibit(inhibit)),
            Ok(Ok(o)) => {
                let why = String::from_utf8_lossy(&o.stderr).trim().to_string();
                tracing::info!(error = %why, "keep-awake unavailable: logind refused the lock (a polkit rule allows it)");
                None
            }
            Ok(Err(e)) => {
                tracing::info!(error = %e, "keep-awake unavailable: systemd-inhibit did not run");
                None
            }
            Err(_) => {
                tracing::info!("keep-awake unavailable: systemd-inhibit did not answer");
                None
            }
        }
    }

    /// The child that holds the machine up for as long as it runs. Dropping it kills it;
    /// on Linux `cat` also ends when the node's end of its stdin closes, so neither child
    /// outlives the node.
    fn spawn(&self) -> std::io::Result<tokio::process::Child> {
        let mut cmd = match self {
            Self::Caffeinate => {
                let mut c = tokio::process::Command::new("/usr/bin/caffeinate");
                c.arg("-i").stdin(Stdio::null());
                c
            }
            Self::Inhibit(inhibit) => {
                let mut c = tokio::process::Command::new(inhibit);
                c.args(INHIBIT).arg("a Claude Code session is working").arg("cat").stdin(Stdio::piped());
                c
            }
        };
        cmd.stdout(Stdio::null()).kill_on_drop(true).spawn()
    }
}

/// Watches the sessions and holds or releases the machine while `enabled`; runs until the
/// node exits. Each change of the switch or the hold goes to `report` at once as a sample
/// of the two keep-awake metrics, so a client sees it in seconds rather than at the next
/// health sample.
pub async fn keep(
    hold: Hold,
    sessions: Arc<Sessions>,
    pending: Arc<Pending>,
    enabled: Arc<AtomicBool>,
    held: Held,
    every: Duration,
    report: Option<crate::outbox::Outbox>,
) {
    let mut child: Option<tokio::process::Child> = None;
    let mut tick = tokio::time::interval(every);
    let (mut reported, mut waits) = (None, Waits::default());
    loop {
        if let Some(outbox) = &report {
            let now = (enabled.load(Ordering::Relaxed), held.load(Ordering::Relaxed));
            if reported != Some(now) {
                reported = Some(now);
                outbox.health(sample(now.0, now.1)).await;
            }
        }
        tick.tick().await;
        let mut busy = sessions.busy_ones().await;
        let asked = pending.snapshot().await;
        busy.iter_mut().for_each(|b| b.waits |= asked.iter().any(|p| p.session_id == b.id));
        let busy = waits.hold(&busy, Instant::now()) && enabled.load(Ordering::Relaxed);
        match (busy, child.as_mut()) {
            (true, None) => match hold.spawn() {
                Ok(c) => {
                    child = Some(c);
                    held.store(true, Ordering::Relaxed);
                    tracing::info!("keeping the machine awake: a session is busy");
                }
                Err(e) => tracing::warn!(error = %e, ?hold, "the keep-awake hold failed to start"),
            },
            (false, Some(c)) => {
                let _ = c.start_kill();
                let _ = c.wait().await;
                child = None;
                held.store(false, Ordering::Relaxed);
                tracing::info!(
                    "letting the machine sleep: no session works, or one only waits for an answer for an hour now, or keep-awake is off"
                );
            }
            (true, Some(c)) => {
                // The child died (killed by hand, or the lock was refused): take it again
                // on the next tick.
                if let Ok(Some(_)) = c.try_wait() {
                    child = None;
                    held.store(false, Ordering::Relaxed);
                }
            }
            (false, None) => {}
        }
    }
}

/// The two keep-awake metrics as a sample of their own.
pub fn sample(enabled: bool, held: bool) -> saarthi_proto::event::v1::HealthSample {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let metric = |name: &str, value| saarthi_proto::event::v1::Metric { name: name.into(), value };
    saarthi_proto::event::v1::HealthSample {
        time_ms: crate::outbox::now_ms(),
        metrics: vec![metric("node.keep_awake", flag(held)), metric("node.keep_awake_enabled", flag(enabled))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use crate::registry::Record;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in `systemd-inhibit`: records its arguments, refuses when told to, then runs
    /// the command it was given, as the real one does.
    const FAKE: &str = r#"#!/bin/sh
echo "$*" >> LOG
[ -e REFUSE ] && { echo "Failed to inhibit: Access denied" >&2; exit 1; }
shift 5
exec "$@"
"#;

    fn fake(dir: &std::path::Path) -> PathBuf {
        let path = dir.join("systemd-inhibit");
        let script = FAKE
            .replace("LOG", &dir.join("log").display().to_string())
            .replace("REFUSE", &dir.join("refuse").display().to_string());
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// `Hold::check` on the stand-in, again while it fails: on Linux a script just written
    /// can fail to run ("Text file busy") while another test's thread forks with the
    /// file still open for writing.
    async fn held_by(inhibit: PathBuf) -> Hold {
        for _ in 0..50 {
            if let Some(h) = Hold::check(inhibit.clone()).await {
                return h;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the stand-in never ran");
    }

    async fn until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never {what}");
    }

    /// A session at a dialog holds the machine for an hour and no longer; one that works, for as long as it
    /// does; and an answer gives the next dialog an hour of its own.
    #[test]
    fn a_session_that_only_waits_holds_for_an_hour() {
        let start = Instant::now();
        let mut now = 0;
        let mut waits = Waits::default();
        // Looks every 30 seconds for so many minutes, and says for how many of them it held.
        let mut held = |minutes: u64, busy: &[(&str, bool, i64)]| {
            let one =
                |(id, waits, at): &(&str, bool, i64)| Busy { id: id.to_string(), waits: *waits, written_ms: Some(*at) };
            let busy: Vec<Busy> = busy.iter().map(one).collect();
            let mut looks = 0;
            for _ in 0..2 * minutes {
                looks += u64::from(waits.hold(&busy, start + Duration::from_secs(30 * now)));
                now += 1;
            }
            looks / 2
        };
        assert_eq!(held(300, &[("a", false, 1)]), 300, "it works, however long");
        assert_eq!(held(9, &[("a", true, 1)]), 9);
        assert_eq!(held(100, &[("a", true, 1)]), 51);
        // Another's wait is its own, and one that works holds beside it.
        assert_eq!(held(70, &[("a", true, 1), ("b", true, 1)]), 60);
        assert_eq!(held(20, &[("a", true, 1), ("b", false, 1)]), 20);
        // Answered, and at once at the next dialog.
        assert_eq!(held(70, &[("a", true, 2)]), 60);
        assert_eq!(held(10, &[]), 0);
    }

    #[tokio::test]
    async fn a_refused_lock_offers_no_hold() {
        let dir = tempfile::tempdir().unwrap();
        let inhibit = fake(dir.path());
        std::fs::write(dir.path().join("refuse"), "").unwrap();
        assert!(Hold::check(inhibit.clone()).await.is_none());
        std::fs::remove_file(dir.path().join("refuse")).unwrap();
        assert!(matches!(held_by(inhibit).await, Hold::Inhibit(_)));
    }

    #[tokio::test]
    async fn the_lock_is_held_while_a_session_is_busy_and_only_then() {
        let dir = tempfile::tempdir().unwrap();
        let hold = held_by(fake(dir.path())).await;
        let (outbox, _rx) = Outbox::new(64);
        let sessions =
            Arc::new(Sessions::new(dir.path().join(".claude"), outbox, Duration::from_millis(10), Vec::new()));
        let (enabled, held) = (Arc::new(AtomicBool::new(true)), Held::default());
        let (report, mut reports) = Outbox::new(64);
        tokio::spawn(keep(
            hold,
            sessions.clone(),
            Pending::new(Outbox::new(1).0),
            enabled.clone(),
            held.clone(),
            Duration::from_millis(20),
            Some(report),
        ));
        let record = |status: &str| Record {
            pid: std::process::id(),
            session_id: "s1".into(),
            cwd: "/w".into(),
            started_at: 1,
            status: status.into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        };
        let log = dir.path().join("log");
        let holds = || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.contains("a Claude Code session is working"))
                .count()
        };

        sessions.apply_registry(&[record("busy")]).await;
        until("held while busy", || held.load(Ordering::Relaxed)).await;
        // The hold counts as taken once the stand-in starts; its log line can come later.
        until("the hold logged", || holds() == 1).await;
        let line = std::fs::read_to_string(&log).unwrap();
        assert!(line.contains("--what=idle:sleep --who=saarthi --mode=block"), "{line}");

        // At a dialog it is busy still, and known to wait.
        sessions.apply_registry(&[record("waiting")]).await;
        assert!(sessions.busy_ones().await[0].waits);
        sessions.apply_registry(&[record("idle")]).await;
        until("released when idle", || !held.load(Ordering::Relaxed)).await;

        // Switched off, a busy session takes no lock.
        enabled.store(false, Ordering::Relaxed);
        sessions.apply_registry(&[record("busy")]).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(!held.load(Ordering::Relaxed));
        assert_eq!(holds(), 1);

        // Every change went out at once as (switched on, held).
        let mut seen = Vec::new();
        while let Ok(m) = reports.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Health(h)) = m.body {
                let get = |n: &str| h.metrics.iter().find(|m| m.name == n).unwrap().value == 1.0;
                seen.push((get("node.keep_awake_enabled"), get("node.keep_awake")));
            }
        }
        assert_eq!(seen, [(true, false), (true, true), (true, false), (false, false)]);
    }
}
