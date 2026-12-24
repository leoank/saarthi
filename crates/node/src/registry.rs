//! The sessions a harness itself lists as running (EXP-20261016-rq1405). An entry can outlive its
//! process, so each is checked against a live pid before it counts.

use std::path::Path;

use saarthi_harness::fact::Status;
use saarthi_harness::{Found, Harness};

use crate::disk::Disk;

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    pub started_at: i64,
    pub status: String,
    /// The session's cross-session messaging socket, where a prompt can be delivered.
    pub messaging_socket_path: String,
    /// The config directory whose registry holds the record, when it is not the node's own
    /// (a sandboxed profile's).
    pub claude_dir: Option<std::path::PathBuf>,
    /// The launch profile that config directory belongs to; empty for the node's own.
    pub profile: String,
}

impl Record {
    /// An entry of the registry in the harness's directory `dir`, of the launch `profile`.
    fn of(found: Found, dir: Option<&Path>, profile: &str) -> Self {
        Self {
            pid: found.pid,
            session_id: found.session,
            cwd: found.cwd,
            started_at: found.started_ms,
            status: match found.status {
                Status::Idle => "idle",
                Status::Busy => "busy",
                Status::Waiting => "waiting",
                Status::Unknown => "",
            }
            .into(),
            messaging_socket_path: found.mailbox.to_string_lossy().into_owned(),
            claude_dir: dir.map(Path::to_path_buf),
            profile: profile.into(),
        }
    }
}

/// Every session listed under the harness's directory `config` whose process is alive.
pub fn running(harness: &dyn Harness, config: &Path, profile: Option<&str>) -> Vec<Record> {
    let Some(observer) = harness.observer() else { return Vec::new() };
    let found = observer.discover(config, &Disk).into_iter().filter(|f| alive(f.pid));
    found.map(|f| Record::of(f, profile.map(|_| config), profile.unwrap_or_default())).collect()
}

fn alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // Signal 0 checks for existence; EPERM means it exists under another user.
    let ok = unsafe { libc::kill(pid, 0) } == 0;
    ok || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_live_records_and_skips_dead_and_unreadable_ones() {
        let config = tempfile::tempdir().unwrap();
        let dir = config.path().join("sessions");
        std::fs::create_dir(&dir).unwrap();
        let me = std::process::id();
        let record = |pid: u32| {
            format!(
                r#"{{"pid":{pid},"sessionId":"s-{pid}","cwd":"/w","startedAt":1,"status":"busy",
                    "kind":"interactive","messagingSocketPath":"/tmp/cc-socks/{pid}.sock"}}"#
            )
        };
        std::fs::write(dir.join(format!("{me}.json")), record(me)).unwrap();
        // pid_max is far below this on macOS and Linux, so it is never alive.
        std::fs::write(dir.join("99999999.json"), record(99_999_999)).unwrap();
        std::fs::write(dir.join("1.json"), "{not json").unwrap();
        std::fs::write(dir.join(format!("{me}.{}.key", "0".repeat(64))), "secret").unwrap();

        let live = running(&saarthi_harness::claude::Claude, config.path(), None);
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].session_id, format!("s-{me}"));
        assert_eq!(live[0].status, "busy");
        assert_eq!(live[0].messaging_socket_path, format!("/tmp/cc-socks/{me}.sock"));
    }
}
