//! The Agents tab: its list, what waits for the person, and the preview beside it.

use std::collections::BTreeSet;

use saarthi_proto::control::v1::Node;
use saarthi_proto::event::v1::{PendingKind, PendingRequest, Session};

use super::{Key, Mode, PAGE_ROWS, State, Tab, action::Action, at_work, filter::with_field, input::Purpose};

/// A line of the agents list: a section's heading, a request waiting for the person, or a
/// live session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// "waiting for you", "working", "ready", and how many are under it.
    Section(&'static str, usize),
    Waiting(String, String),
    Session(String, String),
}

/// A request in one line, `Bash  ls -la`, as the core puts it.
pub fn summary(p: &PendingRequest) -> String {
    saarthi_core::lists::pending_line(&p.tool_name, &p.tool_input_json)
}

impl State {
    /// Nodes, connected first then by name.
    pub fn sorted_nodes(&self) -> Vec<&Node> {
        let mut nodes: Vec<&Node> = self.nodes.values().collect();
        nodes.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
        nodes
    }

    /// A node's live sessions, newest first.
    pub fn sessions_of(&self, node: &str) -> Vec<&Session> {
        let mut s: Vec<&Session> = self.sessions.values().filter(|s| s.node_id == node).collect();
        s.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then(a.id.cmp(&b.id)));
        s
    }

    /// The agents list, as the app's home: what waits for the person first, then the live
    /// sessions at work, then those ready for a prompt, each newest first.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let waiting: Vec<_> = self
            .waiting()
            .into_iter()
            .filter(|(n, p)| self.shown(n, self.sessions.get(&(n.clone(), p.session_id.clone()))))
            .collect();
        if !waiting.is_empty() {
            rows.push(Row::Section("waiting for you", waiting.len()));
            rows.extend(waiting.iter().map(|(n, p)| Row::Waiting(n.clone(), p.id.clone())));
        }
        let mut live: Vec<&Session> = self.sessions.values().filter(|s| self.shown(&s.node_id, Some(s))).collect();
        live.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then(a.id.cmp(&b.id)));
        for (label, working) in [("working", true), ("ready", false)] {
            let these: Vec<&&Session> = live.iter().filter(|s| at_work(s) == working).collect();
            if !these.is_empty() {
                rows.push(Row::Section(label, these.len()));
                rows.extend(these.iter().map(|s| Row::Session(s.node_id.clone(), s.id.clone())));
            }
        }
        rows
    }

    /// Whether the filter keeps a session, or a request whose session this client does not
    /// know (None: kept unless the filter needs the session to say), as the app's Home does.
    pub fn shown(&self, node: &str, s: Option<&Session>) -> bool {
        let f = &self.filter;
        if !f.node_id.is_empty() && node != f.node_id {
            return false;
        }
        match s {
            None => f.repo.is_empty() && f.launcher.is_empty() && f.labels.is_empty(),
            Some(s) => {
                saarthi_core::lists::filter_matches(f, &saarthi_core::session_info(s.clone()), self.you.clone(), true)
            }
        }
    }

    /// Each filter field's values, with how many live sessions each would keep: `(value,
    /// label, kept)`; the first of each is "any".
    pub fn filter_choices(&self, field: usize) -> Vec<(String, String, usize)> {
        let live: Vec<&Session> = self.sessions.values().collect();
        let infos: Vec<saarthi_core::SessionInfo> =
            live.iter().map(|s| saarthi_core::session_info((*s).clone())).collect();
        let mut values: Vec<(String, String)> = vec![(String::new(), "any".into())];
        match field {
            0 => values.extend(self.sorted_nodes().iter().map(|n| (n.id.clone(), n.name.clone()))),
            1 => {
                values.extend([
                    (saarthi_core::lists::YOU.to_string(), "you".to_string()),
                    ("node:".into(), "by hand".into()),
                    ("client:".into(), "clients".into()),
                ]);
                let mut by: Vec<String> =
                    infos.iter().map(|s| s.launched_by.clone()).filter(|l| !l.is_empty()).collect();
                by.sort();
                by.dedup();
                values.extend(by.into_iter().map(|l| (l.clone(), saarthi_core::lists::launcher_label(&l, &self.you))));
            }
            2 => {
                let mut repos: Vec<String> = infos
                    .iter()
                    .map(|s| saarthi_core::lists::session_repo(&s.cwd, &s.git_branch))
                    .filter(|r| !r.is_empty())
                    .collect();
                repos.sort();
                repos.dedup();
                values.extend(repos.into_iter().map(|r| (r.clone(), r)));
            }
            _ => {
                let mut labels: Vec<String> =
                    infos.iter().flat_map(|s| s.labels.iter().map(|(k, v)| format!("{k}={v}"))).collect();
                labels.sort();
                labels.dedup();
                values.extend(labels.into_iter().map(|l| (l.clone(), l)));
            }
        }
        values
            .into_iter()
            .map(|(value, label)| {
                let f = with_field(&self.filter, field, &value);
                let kept =
                    infos.iter().filter(|s| saarthi_core::lists::filter_matches(&f, s, self.you.clone(), true)).count();
                (value, label, kept)
            })
            .collect()
    }

    /// The value a filter field has now.
    pub fn filter_value(&self, field: usize) -> String {
        let f = &self.filter;
        match field {
            0 => f.node_id.clone(),
            1 => f.launcher.clone(),
            2 => f.repo.clone(),
            _ => f.labels.iter().next().map(|(k, v)| format!("{k}={v}")).unwrap_or_default(),
        }
    }

    /// Held requests, oldest first: the one waiting longest is on top.
    pub fn waiting(&self) -> Vec<&(String, PendingRequest)> {
        let mut w: Vec<&(String, PendingRequest)> = self.pending.iter().collect();
        w.sort_by_key(|(_, p)| p.created_ms);
        w
    }

    pub fn waiting_for(&self, node: &str, session: &str) -> usize {
        self.pending.iter().filter(|(n, p)| n == node && p.session_id == session).count()
    }

    /// Keeps the cursor on a row it can be on: not a section's heading.
    pub(super) fn clamp(&mut self) {
        let rows = self.rows();
        self.row = self.row.min(rows.len().saturating_sub(1));
        if matches!(rows.get(self.row), Some(Row::Section(..))) {
            self.row = (self.row + 1..rows.len())
                .find(|i| !matches!(rows[*i], Row::Section(..)))
                .or_else(|| (0..self.row).rev().find(|i| !matches!(rows[*i], Row::Section(..))))
                .unwrap_or(0);
        }
        self.waiting = self.waiting.min(self.pending.len().saturating_sub(1));
    }

    /// Moves the cursor a row, over sections' headings.
    pub(super) fn step(&mut self, down: bool) {
        let rows = self.rows();
        let next = if down {
            (self.row + 1..rows.len()).find(|i| !matches!(rows[*i], Row::Section(..)))
        } else {
            (0..self.row).rev().find(|i| !matches!(rows[*i], Row::Section(..)))
        };
        if let Some(i) = next {
            self.row = i;
        }
    }

    /// The session under the cursor: a session's row, or the session a request is from.
    pub fn selected_session(&self) -> Option<(String, String)> {
        match self.rows().get(self.row)? {
            Row::Session(n, s) => Some((n.clone(), s.clone())),
            Row::Waiting(n, id) => self
                .pending
                .iter()
                .find(|(pn, p)| pn == n && &p.id == id)
                .map(|(n, p)| (n.clone(), p.session_id.clone())),
            Row::Section(..) => None,
        }
    }

    pub(super) fn selected_pending(&self) -> Option<(String, PendingRequest)> {
        self.waiting().get(self.waiting).map(|(n, p)| (n.clone(), p.clone()))
    }

    /// The session the Agents tab previews, when the preview shows: its conversation is
    /// followed while the cursor rests on it (item 12).
    pub fn preview_wanted(&self) -> Option<(String, String)> {
        if self.tab != Tab::Agents || self.screen.is_some() || self.no_preview || !self.preview_shown.get() {
            return None;
        }
        self.selected_session()
    }

    /// Keys while the preview has them (item 12); None leaves the key to the dashboard.
    pub(super) fn preview_key(&mut self, key: Key) -> Option<(Mode, Option<Action>)> {
        let max = self.preview_max.get();
        // kept within what was last drawn before any step, so nothing overflows (T12)
        let back = self.preview_back.get().min(max);
        let to = match key {
            Key::Esc | Key::Left | Key::Char('h') => {
                self.preview_focus = false;
                back
            }
            Key::Up | Key::Char('k') => (back + 1).min(max),
            Key::Down | Key::Char('j') => back.saturating_sub(1),
            Key::PageUp => (back + PAGE_ROWS).min(max),
            Key::PageDown => back.saturating_sub(PAGE_ROWS),
            // its very top, however far that is; the drawing stops it there
            Key::Home | Key::Char('g') => usize::MAX,
            Key::End | Key::Char('G') => 0,
            Key::Char('y') => return Some((Mode::Normal, Some(Action::CopyPreview))),
            Key::Char('V') => return Some((Mode::Normal, Some(Action::SelectPreview))),
            _ => return None,
        };
        self.preview_back.set(to);
        Some((Mode::Normal, None))
    }

    /// A request under the cursor: Enter opens its session, where the box asks it (or asks
    /// it here when its session is not listed); `a` allows or answers it, `d` denies it.
    pub(super) fn request_key(&mut self, node: String, id: String, key: Key) -> (Mode, Option<Action>) {
        self.waiting = self.waiting().iter().position(|(n, p)| n == &node && p.id == id).unwrap_or(0);
        match key {
            Key::Enter => match self.selected_session() {
                Some((node, session)) if self.sessions.contains_key(&(node.clone(), session.clone())) => {
                    (Mode::Normal, Some(Action::Open { node, session }))
                }
                _ => self.waiting_key(Key::Enter),
            },
            Key::Char('a') => self.waiting_key(Key::Enter),
            Key::Char('d') => self.waiting_key(Key::Char('d')),
            Key::Char('P') => {
                let from = self.selected_session();
                (self.ask_project(from.into_iter().collect()), None)
            }
            _ => (Mode::Normal, None),
        }
    }

    pub(super) fn session_key(&mut self, node: String, session: String, key: Key) -> (Mode, Option<Action>) {
        match key {
            Key::Enter => (Mode::Normal, Some(Action::Open { node, session })),
            Key::Char('t') => self.account_mode(node, session),
            Key::Char('p') => {
                let text = self.draft(&(node.clone(), session.clone())).text.clone();
                (Mode::Input { purpose: Purpose::Prompt { node, session }, text }, None)
            }
            Key::Char('i') => (Mode::Normal, self.interrupt(node, session)),
            Key::Char('x') => (Mode::ConfirmKill { node, session }, None),
            Key::Char('L') => (self.labels_input(node, session), None),
            Key::Char('P') => (self.ask_project(vec![(node, session)]), None),
            Key::Char('a') | Key::Char('d') => {
                let first = self
                    .waiting()
                    .iter()
                    .find(|(n, p)| n == &node && p.session_id == session)
                    .map(|(_, p)| p.id.clone());
                match first {
                    Some(id) => self.request_key(node, id, key),
                    None => (Mode::Normal, None),
                }
            }
            _ => (Mode::Normal, None),
        }
    }

    pub(super) fn waiting_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let Some((node, p)) = self.selected_pending() else {
            return (Mode::Normal, None);
        };
        let question = p.kind() == PendingKind::Question;
        match key {
            Key::Char('a') if !question => (Mode::Normal, Some(Action::Allow { node, pending: p.id })),
            Key::Char('d') => {
                (Mode::Input { purpose: Purpose::Deny { node, pending: p.id }, text: String::new() }, None)
            }
            Key::Enter if question => {
                let questions = saarthi_core::lists::questions_of(&p.tool_input_json);
                if questions.is_empty() {
                    self.say("the question could not be read; deny it with d", true);
                    return (Mode::Normal, None);
                }
                let picks = vec![BTreeSet::new(); questions.len()];
                let own = vec![String::new(); questions.len()];
                (Mode::Answer { node, pending: p.id, questions, at: 0, cursor: 0, picks, own }, None)
            }
            Key::Enter => (Mode::Normal, Some(Action::Allow { node, pending: p.id })),
            _ => (Mode::Normal, None),
        }
    }
}
