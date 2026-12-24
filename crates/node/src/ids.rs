//! What each session is called everywhere but here (`docs/cleanup-plan.md`, section 4 rule 1): one id,
//! kept for good, for a harness's own. Inside the node a session goes by its harness's id, as its files
//! and hooks do; the link gives the other to all it sends, and takes it from all it is sent. A session
//! found here is named here, the hub away or not; one the hub starts comes with its id; and a node that
//! lost its state is told them as it registers.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct Ids(Mutex<Known>);

#[derive(Default)]
struct Known {
    /// The one id by the harness's, and back.
    ids: HashMap<String, String>,
    own: HashMap<String, String>,
    /// A line for each, `<the harness's> <the id>`, the last of a session's counting.
    file: Option<PathBuf>,
}

impl Known {
    fn bind(&mut self, own: &str, id: &str) {
        if self.ids.get(own).is_some_and(|known| known == id) {
            return;
        }
        if let Some(old) = self.ids.insert(own.into(), id.into()) {
            self.own.remove(&old);
        }
        self.own.insert(id.into(), own.into());
        if let Some(file) = &self.file {
            let line = format!("{own} {id}\n");
            let open = std::fs::OpenOptions::new().create(true).append(true).open(file);
            if let Err(e) = open.and_then(|mut f| f.write_all(line.as_bytes())) {
                tracing::warn!(file = %file.display(), error = %e, "a session's id is not kept over a restart");
            }
        }
    }
}

impl Ids {
    /// Keeps them in `file`, with those an earlier run kept there.
    pub fn remember_in(&self, file: PathBuf) {
        let mut known = self.0.lock().unwrap();
        for line in std::fs::read_to_string(&file).unwrap_or_default().lines() {
            if let Some((own, id)) = line.split_once(' ') {
                known.bind(own, id);
            }
        }
        known.file = Some(file);
    }

    /// The id of the harness's session `own`, a new one when it has none.
    pub fn id(&self, own: &str) -> String {
        let mut known = self.0.lock().unwrap();
        if let Some(id) = known.ids.get(own) {
            return id.clone();
        }
        let id = format!("s_{}", &uuid::Uuid::new_v4().simple().to_string()[..24]);
        known.bind(own, &id);
        id
    }

    /// The harness's session called `id`.
    pub fn own(&self, id: &str) -> Option<String> {
        self.0.lock().unwrap().own.get(id).cloned()
    }

    pub fn bind(&self, own: &str, id: &str) {
        self.0.lock().unwrap().bind(own, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_keeps_its_id_over_a_restart_and_takes_the_one_it_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session-ids");
        let ids = Ids::default();
        ids.remember_in(file.clone());
        let id = ids.id("a");
        assert!(id.starts_with("s_") && id.len() == 26, "{id}");
        assert_eq!((ids.id("a"), ids.own(&id).as_deref()), (id.clone(), Some("a")));
        let made = ids.id("b");
        ids.bind("b", "s_known");
        assert_eq!(ids.own(&made), None);
        let again = Ids::default();
        again.remember_in(file);
        assert_eq!((again.id("a"), again.id("b")), (id, "s_known".into()));
    }
}
