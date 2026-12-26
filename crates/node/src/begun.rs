//! How each session that this node started was begun (ADR-0109): what it is held to, under which profile, mode and account.
//! No record of its harness says any of that, so without this a node that was killed has it back as anybody's, and one
//! that goes on with it while the hub is away would hold it to less. What a session is lent may be secret: here are its
//! names alone.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use saarthi_proto::control::v2::{Bounds, Extras};
use saarthi_proto::node::v2::Begun;
use saarthi_proto::prost::{self, Message};

use crate::identity::write_whole;
use crate::outbox::now_ms;

/// How many are kept at most, the latest.
const MOST: usize = 5000;

#[derive(Clone, PartialEq, Message)]
#[prost(prost_path = "prost")]
pub struct Kept {
    /// The harness's own id.
    #[prost(string, tag = "1")]
    pub session: String,
    #[prost(message, required, tag = "2")]
    pub how: Begun,
    /// One of the hub's accounts; empty for the machine's own.
    #[prost(string, tag = "3")]
    pub account: String,
    #[prost(int64, tag = "4")]
    pub began_ms: i64,
    /// It was started at the machine while the hub was away, and that is yet to be said.
    #[prost(bool, tag = "5")]
    pub untold: bool,
}

#[derive(Default)]
struct All {
    of: HashMap<String, Kept>,
    file: Option<PathBuf>,
}

#[derive(Default)]
pub struct Ledger(Mutex<All>);

/// What a session is lent, by the names alone.
pub fn names(extras: &Extras) -> Vec<String> {
    let variables = extras.env.keys().map(|k| format!("the variable {k}"));
    let mut all: Vec<String> = variables.chain(extras.mcp_servers.keys().map(|k| format!("the server {k}"))).collect();
    all.sort();
    all
}

impl Ledger {
    /// Keeps them in `file`, with those an earlier run kept there.
    pub fn remember_in(&self, file: PathBuf) {
        let kept = std::fs::read(&file).unwrap_or_default();
        let (mut all, mut left) = (self.0.lock().expect("not poisoned"), kept.as_slice());
        while !left.is_empty()
            && let Ok(k) = Kept::decode_length_delimited(&mut left)
        {
            all.of.insert(k.session.clone(), k);
        }
        all.file = Some(file);
    }

    pub fn get(&self, session: &str) -> Option<Kept> {
        self.0.lock().expect("not poisoned").of.get(session).cloned()
    }

    /// Those that the hub is yet to be told of.
    pub fn untold(&self) -> Vec<Kept> {
        self.0.lock().expect("not poisoned").of.values().filter(|k| k.untold).cloned().collect()
    }

    /// Writes down how a session is begun, before it is; gives back what was known of it.
    pub fn begins(
        &self,
        session: &str,
        (profile, mode, account): (&str, &str, &str),
        bounds: &Option<Bounds>,
        extras: &Option<Extras>,
        // The labels, of one that is started here.
        here: Option<HashMap<String, String>>,
    ) -> Option<Kept> {
        let how = Begun {
            bounds: bounds.clone(),
            lent: extras.as_ref().map(names).unwrap_or_default(),
            profile: profile.into(),
            permission_mode: mode.into(),
            labels: here.clone().unwrap_or_default(),
        };
        let account = account.to_string();
        let new = Kept { session: session.into(), how, account, began_ms: now_ms(), untold: here.is_some() };
        self.change(|of| {
            let before = of.get(session).cloned();
            let began_ms = before.as_ref().map_or(new.began_ms, |k| k.began_ms);
            // One that goes on is told of as it was begun.
            let untold = new.untold || before.as_ref().is_some_and(|k| k.untold);
            of.insert(session.into(), Kept { began_ms, untold, ..new });
            before
        })
    }

    /// It came to nothing: as it was before.
    pub fn takes_back(&self, session: &str, before: Option<Kept>) {
        self.change(|of| match before {
            Some(k) => drop(of.insert(session.into(), k)),
            None => drop(of.remove(session)),
        });
    }

    pub fn told(&self, session: &str) {
        self.change(|of| of.get_mut(session).map(|k| k.untold = false));
    }

    /// The session is under this account from its next start.
    pub fn runs_under(&self, session: &str, account: &str) {
        self.change(|of| of.get_mut(session).map(|k| k.account = account.into()));
    }

    fn change<T>(&self, change: impl FnOnce(&mut HashMap<String, Kept>) -> T) -> T {
        let mut all = self.0.lock().expect("not poisoned");
        let done = change(&mut all.of);
        if all.of.len() > MOST {
            let mut by_age: Vec<(i64, String)> = all.of.values().map(|k| (k.began_ms, k.session.clone())).collect();
            by_age.sort();
            let over = by_age.len() - MOST * 9 / 10;
            by_age.drain(..over).for_each(|(_, id)| drop(all.of.remove(&id)));
        }
        if let Some(file) = &all.file {
            let bytes: Vec<u8> = all.of.values().flat_map(|k| k.encode_length_delimited_to_vec()).collect();
            if let Err(e) = write_whole(file, &bytes) {
                tracing::warn!(error = %format!("{e:#}"), "how a session was begun is not kept over a restart");
            }
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_a_session_was_begun_is_known_after_a_restart_and_what_it_was_lent_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("begun");
        let open = || {
            let ledger = Ledger::default();
            ledger.remember_in(file.clone());
            ledger
        };
        let bounds = Some(Bounds { disallowed_tools: vec!["Bash".into()], ..Default::default() });
        let extras = Some(Extras { env: HashMap::from([("KEY".into(), "a secret".into())]), ..Default::default() });
        let labels = HashMap::from([("job".to_string(), "7".to_string())]);
        assert!(open().begins("a", ("box", "dontAsk", ""), &bounds, &extras, Some(labels)).is_none());
        let kept = open().get("a").unwrap();
        assert_eq!((kept.how.bounds.clone(), kept.how.lent.clone()), (bounds, vec!["the variable KEY".to_string()]));
        assert_eq!(
            (kept.how.profile.as_str(), kept.how.permission_mode.as_str(), kept.untold),
            ("box", "dontAsk", true)
        );
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains("a secret"));
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&file.metadata().unwrap().permissions()) & 0o777, 0o600);
        // Begun again it was untold still, and a start that comes to nothing leaves it as it was.
        let ledger = open();
        let before = ledger.begins("a", ("", "", "work"), &None, &None, None);
        assert!(ledger.get("a").unwrap().untold);
        ledger.takes_back("a", before);
        ledger.told("a");
        assert_eq!(open().get("a"), Some(Kept { untold: false, ..kept }));
        let before = ledger.begins("b", ("", "", ""), &None, &None, None);
        ledger.takes_back("b", before);
        assert!(open().get("b").is_none() && open().untold().is_empty());
    }
}
