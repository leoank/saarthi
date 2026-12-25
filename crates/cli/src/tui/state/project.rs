//! The project a session is filed under: its `project` label, asked for where it has none, picked or typed.

use saarthi_core::SessionInfo;
use saarthi_core::projects::{PROJECT, likely_project, project_choices, project_of};

use super::{Key, Mode, PAGE_ROWS, State, action::Action, input::typed};

/// What picking a project goes by: every project the hub's statistics have, and its last sessions, as
/// loaded after connecting.
#[derive(Clone, Debug, Default)]
pub struct Projects {
    pub known: Vec<String>,
    pub recent: Vec<SessionInfo>,
}

/// A line of the box: a project to file under, or none.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectRow {
    /// Empty takes the project off.
    pub name: String,
    pub note: &'static str,
}

impl State {
    /// A session as it was last heard of, live or ended.
    pub fn info_of(&self, node: &str, session: &str) -> Option<SessionInfo> {
        if let Some(s) = self.sessions.get(&(node.to_string(), session.to_string())) {
            return Some(saarthi_core::session_info(s.clone()));
        }
        let past = self.history.items.iter().map(|h| &h.session).chain(self.history.hits.iter().map(|h| &h.session));
        past.chain(&self.projects.recent).find(|s| s.node_id == node && s.id == session).cloned()
    }

    /// Whether it is known of a session that it has no project.
    pub fn unfiled(&self, node: &str, session: &str) -> bool {
        self.info_of(node, session).is_some_and(|s| project_of(&s).is_empty())
    }

    /// The sessions a folder's likely project is told from.
    fn filed(&self) -> Vec<SessionInfo> {
        let live = self.sessions.values().map(|s| saarthi_core::session_info(s.clone()));
        live.chain(self.projects.recent.iter().cloned()).collect()
    }

    /// The project to start a session in `cwd` under, until another is typed.
    pub fn likely_project(&self, node: &str, cwd: &str) -> String {
        likely_project(node, cwd, "", &self.filed()).unwrap_or_default()
    }

    /// The names a new session's project steps through.
    pub(super) fn project_names(&self, node: &str, cwd: &str) -> Vec<String> {
        project_choices(node, cwd, "", &self.filed(), &self.projects.known).into_iter().map(|c| c.name).collect()
    }

    /// Asks what to file sessions under; nothing to ask when there are none.
    pub(super) fn ask_project(&mut self, sessions: Vec<(String, String)>) -> Mode {
        if sessions.is_empty() {
            return Mode::Normal;
        }
        Mode::Project { sessions, query: String::new(), at: 0 }
    }

    /// The box's lines: the projects that have every word typed, the likely one first; what is typed, when
    /// no project is called so; and none, for sessions that have one.
    pub fn project_rows(&self, sessions: &[(String, String)], query: &str) -> Vec<ProjectRow> {
        let s = sessions.first().and_then(|(n, s)| self.info_of(n, s)).unwrap_or_default();
        let now: Vec<String> =
            sessions.iter().filter_map(|(n, s)| self.info_of(n, s)).map(|s| project_of(&s)).collect();
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let all = project_choices(&s.node_id, &s.cwd, &s.git_branch, &self.filed(), &self.projects.known);
        let typed = query.trim();
        let there = all.iter().any(|c| c.name == typed);
        let mut rows: Vec<ProjectRow> = all
            .into_iter()
            .filter(|c| words.iter().all(|w| c.name.to_lowercase().contains(w.as_str())))
            .map(|c| ProjectRow {
                note: match () {
                    _ if now.iter().all(|p| *p == c.name) => "now",
                    _ if c.new => "new, as its folder is called",
                    _ => "",
                },
                name: c.name,
            })
            .collect();
        if !typed.is_empty() && !there {
            rows.push(ProjectRow { name: typed.to_string(), note: "new" });
        }
        if typed.is_empty() && now.iter().any(|p| !p.is_empty()) {
            rows.push(ProjectRow { name: String::new(), note: "" });
        }
        rows
    }

    /// A key in the box that asks for a project.
    pub(super) fn project_key(
        &mut self,
        sessions: Vec<(String, String)>,
        mut query: String,
        mut at: usize,
        key: Key,
    ) -> (Mode, Option<Action>) {
        let rows = self.project_rows(&sessions, &query);
        let last = rows.len().saturating_sub(1);
        match key {
            Key::Esc => return (Mode::Normal, None),
            Key::Up => at = at.saturating_sub(1),
            Key::Down => at = (at + 1).min(last),
            Key::PageUp => at = at.saturating_sub(PAGE_ROWS),
            Key::PageDown => at = (at + PAGE_ROWS).min(last),
            Key::Enter => {
                if let Some(row) = rows.get(at) {
                    self.history.marked.clear();
                    return (Mode::Normal, Some(Action::SetProject { sessions, project: row.name.clone() }));
                }
            }
            _ => {
                if typed(&mut query, key, false) {
                    at = 0;
                }
            }
        }
        (Mode::Project { sessions, query, at }, None)
    }

    /// Labels the hub took, put on the session wherever it is shown: it tells of a live one's alone.
    pub fn relabel(&mut self, node: &str, session: &str, set: &[(String, String)], remove: &[String]) {
        let change = |labels: &mut std::collections::HashMap<String, String>| {
            labels.retain(|k, _| !remove.contains(k));
            labels.extend(set.iter().cloned());
        };
        if let Some(s) = self.sessions.get_mut(&(node.to_string(), session.to_string())) {
            change(&mut s.labels);
        }
        let h = &mut self.history;
        let past = h.items.iter_mut().map(|h| &mut h.session).chain(h.hits.iter_mut().map(|h| &mut h.session));
        past.chain(&mut self.projects.recent)
            .filter(|s| s.node_id == node && s.id == session)
            .for_each(|s| change(&mut s.labels));
        let new = set.iter().filter(|(k, v)| k == PROJECT && !self.projects.known.contains(v)).map(|(_, v)| v.clone());
        let new: Vec<String> = new.collect();
        self.projects.known.extend(new);
        self.refresh_days();
    }
}
