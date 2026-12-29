//! Claude Code's session registry, `sessions/<pid>.json` in its config directory (EXP-20261016-rq1405),
//! and the messaging socket each entry names (`spikes/10-messaging-socket/PROTOCOL.md`).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::fact::Status;
use crate::{Dialog, Files, Found, Letter};

/// Far above any entry or key.
const MAX: usize = 1 << 20;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    pid: u32,
    session_id: String,
    cwd: String,
    #[serde(default)]
    started_at: i64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    waiting_for: String,
    #[serde(default)]
    messaging_socket_path: PathBuf,
}

pub fn status(said: &str) -> Status {
    match said {
        "idle" => Status::Idle,
        "busy" => Status::Busy,
        // A permission dialog's or a question's, for as long as it is open ([[EXP-20261224-n6p7bs]]).
        "waiting" => Status::Waiting,
        _ => Status::Unknown,
    }
}

pub(super) fn discover(config: &Path, files: &dyn Files) -> Vec<Found> {
    let read = |p: PathBuf| -> Option<Found> {
        let e: Entry = serde_json::from_str(&files.head(&p, MAX)?).ok()?;
        if super::commands::is_beside(&e.session_id) {
            return None;
        }
        Some(Found {
            pid: e.pid,
            session: e.session_id,
            cwd: e.cwd,
            started_ms: e.started_at,
            status: status(&e.status),
            // Its menus say `dialog open`; a call `permission prompt`, a question `input needed`
            // ([[EXP-20261224-rb1yjt]]). A word not known is taken for a call's.
            dialog: (e.status == "waiting").then_some(match e.waiting_for.as_str() {
                "dialog open" => Dialog::Menu,
                "input needed" => Dialog::Question,
                _ => Dialog::Call,
            }),
            mailbox: e.messaging_socket_path,
        })
    };
    let listed = files.list(&config.join("sessions"));
    listed.into_iter().filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(read).collect()
}

/// One `user` line, after an `auth` line when the session has a key. With the session's id, a pid that
/// another session has now drops the message instead of taking it.
pub(super) fn letter(to: &Found, config: &Path, mode: &str, text: &str, files: &dyn Files) -> Option<Letter> {
    let mut lines = String::new();
    if let Some(token) = peer_token(&config.join("sessions"), to.pid, files) {
        lines = format!("{}\n", json!({"type": "auth", "token": token}));
    }
    let user = json!({"type": "user", "session_id": to.session, "message": {"role": "user", "content": text}});
    lines.push_str(&format!("{user}\n"));
    // Its receipt goes only to a socket registered as a session's, which the node does not fake, so a
    // hold is told from the mode the hooks last gave.
    let note = if mode == "bypassPermissions" {
        "the session bypasses permissions, so Claude Code holds the prompt until it is approved at the terminal"
    } else {
        "sent over the messaging socket: the session was not started by saarthi run, so Claude sees it as a \
         message from another session"
    };
    Some(Letter { lines, note })
}

/// The `peerToken` from `<pid>.<64 hex>.key` beside the entry. Never logged.
fn peer_token(sessions: &Path, pid: u32, files: &dyn Files) -> Option<String> {
    let prefix = format!("{pid}.");
    let ours = |p: &PathBuf| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        name.strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".key"))
            .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let key = files.list(sessions).into_iter().find(ours)?;
    let key: Value = serde_json::from_str(&files.head(&key, MAX)?).ok()?;
    key["peerToken"].as_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct Made(BTreeMap<PathBuf, String>);

    impl Files for Made {
        fn head(&self, path: &Path, _: usize) -> Option<String> {
            self.0.get(path).cloned()
        }
        fn list(&self, dir: &Path) -> Vec<PathBuf> {
            self.0.keys().filter(|p| p.parent() == Some(dir)).cloned().collect()
        }
    }

    fn files(of: &[(&str, &str)]) -> Made {
        Made(of.iter().map(|(name, text)| (Path::new("/c/sessions").join(name), text.to_string())).collect())
    }

    #[test]
    fn an_entry_is_a_session_and_a_broken_one_none() {
        let entry = r#"{"pid":7,"sessionId":"s","cwd":"/w","startedAt":1,"status":"busy","kind":"interactive",
            "messagingSocketPath":"/tmp/cc-socks/7.sock"}"#;
        // One that saarthi run asks for the commands is nobody's session.
        let beside = entry.replace(r#""s""#, r#""00000000-5aa2-4000-8000-000000000007""#);
        let all = [("7.json", entry), ("1.json", "{not json"), ("7.x.key", "secret"), ("8.json", &beside)];
        let found = discover(Path::new("/c"), &files(&all));
        let wanted = Found {
            pid: 7,
            session: "s".into(),
            cwd: "/w".into(),
            started_ms: 1,
            status: Status::Busy,
            mailbox: "/tmp/cc-socks/7.sock".into(),
            dialog: None,
        };
        assert_eq!(found, [wanted]);
        let dialog = |entry: &str| discover(Path::new("/c"), &files(&[("7.json", entry)]))[0].dialog;
        let at = |what: &str| entry.replace("\"busy\"", &format!("\"waiting\",\"waitingFor\":\"{what}\""));
        assert_eq!(dialog(&at("permission prompt")), Some(Dialog::Call));
        assert_eq!(dialog(&at("input needed")), Some(Dialog::Question));
        assert_eq!(dialog(&at("dialog open")), Some(Dialog::Menu));
    }

    #[test]
    fn a_prompt_is_one_user_line_after_the_sessions_own_key() {
        let to = Found { pid: 4242, session: "s1".into(), ..Default::default() };
        let (ours, other) = (format!("4242.{}.key", "ab".repeat(32)), format!("42.{}.key", "cd".repeat(32)));
        let keys = files(&[(&ours, r#"{"peerToken":"tok"}"#), (&other, r#"{"peerToken":"other"}"#)]);
        let send = |mode, files: &Made| letter(&to, Path::new("/c"), mode, "run the tests", files).unwrap();
        let sent = send("default", &keys);
        let lines: Vec<Value> = sent.lines.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let user = json!({"type": "user", "session_id": "s1", "message": {"role": "user", "content": "run the tests"}});
        assert_eq!(lines, [json!({"type": "auth", "token": "tok"}), user]);
        assert!(sent.note.contains("from another session"), "{}", sent.note);
        let held = send("bypassPermissions", &files(&[]));
        assert_eq!(held.lines.lines().count(), 1, "no key, no auth");
        assert!(held.note.contains("approved at the terminal"), "{}", held.note);
    }
}
