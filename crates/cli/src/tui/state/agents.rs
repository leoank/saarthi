//! The Agents tab: its list, what waits for the person, and the preview beside it.

use std::collections::BTreeSet;
use std::time::Instant;

use saarthi_core::lists::{Arranged, Kin, Placed};
use saarthi_core::{NodeInfo, PendingInfo, SessionInfo};

use super::{
    Key, Mode, PAGE_ROWS, State, Tab, action::Action, at_work, filter::with_field, input::Purpose, screen::SETTLES,
};

/// A line of the agents list: a section's heading, a request waiting for the person, or a
/// live session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// "waiting for you", "working", "ready", and how many are under it.
    Section(&'static str, usize),
    Waiting(String, String),
    Session(String, String),
}

impl State {
    /// Nodes, connected first then by name, but for those whose way in is over.
    pub fn sorted_nodes(&self) -> Vec<&NodeInfo> {
        let mut nodes: Vec<&NodeInfo> = self.live.nodes.values().filter(|n| !n.over).collect();
        nodes.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
        nodes
    }

    /// A node's live sessions, newest first.
    pub fn sessions_of(&self, node: &str) -> Vec<&SessionInfo> {
        let mut s: Vec<&SessionInfo> = self.live.sessions.values().filter(|s| s.node_id == node).collect();
        s.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then(a.id.cmp(&b.id)));
        s
    }

    /// The agents list, as the app's home: what waits for the person first, then the live
    /// sessions at work, then those ready for a prompt, each newest first.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let waiting: Vec<_> =
            self.waiting().iter().filter(|p| self.shown(&p.node_id, self.live.sessions.get(&p.session_id))).collect();
        if !waiting.is_empty() {
            rows.push(Row::Section("waiting for you", waiting.len()));
            rows.extend(waiting.iter().map(|p| Row::Waiting(p.node_id.clone(), p.id.clone())));
        }
        let arranged = self.arranged();
        for (label, these) in [("working", arranged.working), ("ready", arranged.ready)] {
            if !these.is_empty() {
                rows.push(Row::Section(label, these.len()));
                let row = |p: Placed| self.live.sessions.get(&p.id).map(|s| Row::Session(s.node_id.clone(), p.id));
                rows.extend(these.into_iter().filter_map(row));
            }
        }
        rows
    }

    /// The live sessions in the order that every client has them in.
    pub fn arranged(&self) -> Arranged {
        let asks = |id: &str| self.waiting().iter().filter(|p| p.session_id == id).map(|p| p.created_ms.max(1)).min();
        let kin = |s: &SessionInfo| Kin {
            id: s.id.clone(),
            title: crate::tui::view::card_title(s),
            launched_by: s.launched_by.clone(),
            launcher_title: s.launcher_title.clone(),
            started_ms: s.started_ms,
            working: at_work(s),
            shown: self.shown(&s.node_id, Some(s)),
            asks_ms: asks(&s.id).unwrap_or(0),
        };
        saarthi_core::lists::arrange(self.live.sessions.values().map(kin).collect())
    }

    /// Whether the filter keeps a session, or a request whose session this client does not
    /// know (None: kept unless the filter needs the session to say), as the app's Home does.
    pub fn shown(&self, node: &str, s: Option<&SessionInfo>) -> bool {
        let f = &self.filter;
        if !f.node_id.is_empty() && node != f.node_id {
            return false;
        }
        match s {
            None => f.repo.is_empty() && f.launcher.is_empty() && f.labels.is_empty(),
            Some(s) => saarthi_core::lists::filter_matches(f, s, self.you.clone(), true),
        }
    }

    /// Each filter field's values, with how many live sessions each would keep: `(value,
    /// label, kept)`; the first of each is "any".
    pub fn filter_choices(&self, field: usize) -> Vec<(String, String, usize)> {
        let infos: Vec<&SessionInfo> = self.live.sessions.values().collect();
        let mut values: Vec<(String, String)> = vec![(String::new(), "any".into())];
        match field {
            0 => values.extend(self.sorted_nodes().iter().map(|n| (n.id.clone(), n.name.clone()))),
            1 => {
                values.extend([
                    (saarthi_core::lists::YOU.to_string(), "you".to_string()),
                    ("node:".into(), "by hand".into()),
                    ("client:".into(), "clients".into()),
                    ("session:".into(), "a session".into()),
                ]);
                let mut by: Vec<String> = infos
                    .iter()
                    .map(|s| s.launched_by.clone())
                    .filter(|l| !l.is_empty() && !l.starts_with("session:"))
                    .collect();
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
    pub fn waiting(&self) -> &[PendingInfo] {
        &self.live.pending
    }

    pub fn waiting_for(&self, session: &str) -> usize {
        self.live.pending.iter().filter(|p| p.session_id == session).count()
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
        self.waiting = self.waiting.min(self.live.pending.len().saturating_sub(1));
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
            Row::Waiting(_, id) => {
                let p = self.live.pending.iter().find(|p| &p.id == id)?;
                Some((p.node_id.clone(), p.session_id.clone()))
            }
            Row::Section(..) => None,
        }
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

    /// The request that `a` and `d` would decide: the one under the cursor, or the first of the session that is.
    pub(super) fn request_here(&self) -> Option<String> {
        match self.rows().get(self.row)? {
            Row::Waiting(_, id) => Some(id.clone()),
            Row::Session(_, s) => self.waiting().iter().find(|p| p.session_id == *s).map(|p| p.id.clone()),
            Row::Section(..) => None,
        }
    }

    /// A request under the cursor: Enter opens its session, where the box asks it (or asks
    /// it here when its session is not listed); `a` allows or answers it, `d` denies it.
    pub(super) fn request_key(&mut self, id: String, key: Key) -> (Mode, Option<Action>) {
        self.waiting = self.waiting().iter().position(|p| p.id == id).unwrap_or(0);
        // What has just moved under the cursor is not what the key was meant for.
        if matches!(key, Key::Char('a' | 'd')) && self.slipped.is_some_and(|at| at.elapsed() < SETTLES) {
            self.slipped = Some(Instant::now());
            return (Mode::Normal, None);
        }
        match key {
            Key::Enter => match self.selected_session() {
                Some((node, session)) if self.live.sessions.contains_key(&session) => {
                    (Mode::Normal, Some(Action::Open { node, session }))
                }
                // Its session is not listed here.
                _ => self.request_key(id, Key::Char('a')),
            },
            // It is allowed from its row when that has all of it, else where it can be read.
            Key::Char('a') => match self.waiting().get(self.waiting).map(|p| (p.question, p.id.clone())) {
                Some((false, id)) if !self.shown_whole.borrow().contains(&id) => match self.selected_session() {
                    Some((node, session)) if self.live.sessions.contains_key(&session) => {
                        (Mode::Normal, Some(Action::Open { node, session }))
                    }
                    _ => {
                        self.say("not all of it is in view: saarthi ctl pending has it, and saarthi ctl allow", true);
                        (Mode::Normal, None)
                    }
                },
                _ => self.waiting_key(Key::Enter),
            },
            Key::Char('d') => self.waiting_key(Key::Char('d')),
            Key::Char('P') => {
                let from = self.selected_session();
                (self.ask_project(from.into_iter().collect()), None)
            }
            // Its session has no row but this one.
            _ => match self.selected_session().filter(|(_, s)| self.live.sessions.contains_key(s)) {
                Some((node, session)) => self.session_key(node, session, key),
                None => (Mode::Normal, None),
            },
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
            Key::Char('T') => self.trust_of(node, &session),
            Key::Char('L') => (self.labels_input(node, session), None),
            Key::Char('P') => (self.ask_project(vec![(node, session)]), None),
            Key::Char('a') | Key::Char('d') => {
                let first = self.waiting().iter().find(|p| p.session_id == session).map(|p| p.id.clone());
                match first {
                    Some(id) => self.request_key(id, key),
                    None => (Mode::Normal, None),
                }
            }
            _ => (Mode::Normal, None),
        }
    }

    pub(super) fn waiting_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let Some(p) = self.waiting().get(self.waiting).cloned() else {
            return (Mode::Normal, None);
        };
        // What was given and not taken.
        let kept = self.answers.get(&p.id);
        let again = match key {
            Key::Char('d') => matches!(kept, Some(Mode::Input { .. })),
            Key::Enter => matches!(kept, Some(Mode::Answer { .. })),
            _ => false,
        };
        if again && let Some(mode) = self.answers.remove(&p.id) {
            return (mode, None);
        }
        let (node, question) = (p.node_id, p.question);
        match key {
            Key::Char('a') if !question => (Mode::Normal, Some(Action::Allow { node, pending: p.id })),
            Key::Char('d') => {
                (Mode::Input { purpose: Purpose::Deny { node, pending: p.id }, text: String::new() }, None)
            }
            Key::Enter if question => {
                let questions = p.questions;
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
