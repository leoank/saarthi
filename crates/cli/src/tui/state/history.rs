//! The History tab: pages by day, a search, and what is done with a session of the past.

use saarthi_core::lists::SessionsFilter;
use saarthi_core::{HistoryItem, HistoryPage, SearchHit};

use super::{Key, Mode, PAGE_ROWS, State, Tab, action::Action, filter::with_field, input::Purpose, input::typed};

/// The History tab (phase item 9): the sessions the hub pages out, newest first, by day, or a
/// search's hits; on one machine or all.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub items: Vec<HistoryItem>,
    /// What the next page is asked for by; empty when there is none.
    pub next: String,
    pub loading: bool,
    /// Asked for at least once.
    pub asked: bool,
    pub error: Option<String>,
    /// What it shows (phase PHS-20261214-rk9bm8 item 9): the machine, launcher and label go
    /// to the hub with each page, the repository is kept here.
    pub filter: SessionsFilter,
    /// How many sessions the hub has for the filter, and for each other choice in it; none until it has said, and of a
    /// hub before 0.32.
    pub counts: Option<saarthi_core::SessionCounts>,
    /// The pages by day as listed, worked out when they change, not at each key and frame.
    pub days: Vec<saarthi_core::lists::HistoryDay>,
    /// The latest load or search asked for; an answer to an older one is dropped.
    pub asked_gen: u64,
    /// What was searched for; empty for the pages.
    pub query: String,
    pub hits: Vec<SearchHit>,
    /// The session under the cursor, among those listed.
    pub row: usize,
    /// Those marked, by node and id, to be filed together.
    pub marked: std::collections::BTreeSet<(String, String)>,
}

/// A session the History tab lists, as the cursor moves over them.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub node: String,
    pub session: String,
    pub ended: bool,
    pub cwd: String,
    /// Whether it can be resumed, and forked, from here.
    pub resume: bool,
    pub fork: bool,
}

impl State {
    /// The history's first page, or the statistics, the first time their tab shows.
    pub(super) fn first_history(&mut self) -> Option<Action> {
        if self.tab == Tab::Stats && !self.stats.asked {
            self.stats.asked = true;
            if self.stats.range == 0 && self.stats.by == 0 {
                self.stats.range = 1;
            }
            return Some(Action::StatsLoad);
        }
        (self.tab == Tab::History && !self.history.asked).then(|| {
            self.history.asked = true;
            Action::HistoryLoad { more: false }
        })
    }

    /// The sessions the History tab lists, in its order: a search's hits, else the pages by
    /// day with each copy under what it continues.
    pub fn listed(&self) -> Vec<Listed> {
        let it = |s: &saarthi_core::SessionInfo| Listed {
            node: s.node_id.clone(),
            session: s.id.clone(),
            ended: s.ended_ms.is_some(),
            cwd: s.cwd.clone(),
            resume: s.caps.resume,
            fork: s.caps.fork,
        };
        if !self.history.query.is_empty() {
            return self.history.hits.iter().map(|h| it(&h.session)).collect();
        }
        self.history
            .days
            .iter()
            .flat_map(|d| &d.groups)
            .flat_map(|g| std::iter::once(&g.item).chain(&g.continued))
            .map(|h| it(&h.session))
            .collect()
    }

    pub(super) fn history_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let listed = self.listed();
        let h = &mut self.history;
        let at = listed.get(h.row.min(listed.len().saturating_sub(1))).cloned();
        match key {
            Key::Up | Key::Char('k') => h.row = h.row.saturating_sub(1),
            Key::Down | Key::Char('j') => {
                if h.row + 1 < listed.len() {
                    h.row += 1;
                } else if h.query.is_empty() && !h.next.is_empty() && !h.loading {
                    return (Mode::Normal, Some(Action::HistoryLoad { more: true }));
                }
            }
            Key::PageUp => h.row = h.row.saturating_sub(PAGE_ROWS),
            Key::PageDown => h.row = (h.row + PAGE_ROWS).min(listed.len().saturating_sub(1)),
            // Marked, and on to the next.
            Key::Char(' ') => {
                if let Some(l) = at {
                    let key = (l.node, l.session);
                    if !h.marked.remove(&key) {
                        h.marked.insert(key);
                    }
                    h.row = (h.row + 1).min(listed.len().saturating_sub(1));
                }
            }
            Key::Esc if !h.marked.is_empty() => h.marked.clear(),
            Key::Char('P') => {
                let these = match h.marked.is_empty() {
                    true => at.map(|l| (l.node, l.session)).into_iter().collect(),
                    false => h.marked.iter().cloned().collect(),
                };
                return (self.ask_project(these), None);
            }
            Key::Char('/') => return (Mode::Input { purpose: Purpose::Search, text: h.query.clone() }, None),
            Key::Esc if !h.query.is_empty() => {
                h.query.clear();
                h.hits.clear();
                h.row = 0;
            }
            // The next machine, then all of them again.
            Key::Char('m') => {
                let nodes: Vec<String> = self.sorted_nodes().iter().map(|n| n.id.clone()).collect();
                let i = nodes.iter().position(|n| *n == self.history.filter.node_id).map_or(0, |i| i + 1);
                let to = with_field(&self.history.filter, 0, nodes.get(i).map(String::as_str).unwrap_or_default());
                return (Mode::Normal, self.set_history_filter(to));
            }
            Key::Char('f') => return (Mode::Filter { field: 0, history: true, pick: None }, None),
            Key::Enter => {
                if let Some(l) = at {
                    return (Mode::Normal, Some(Action::Open { node: l.node, session: l.session }));
                }
            }
            Key::Char('R') => match at {
                Some(l) if l.ended && !l.resume => self.say("it cannot be resumed from here", true),
                Some(l) if l.ended => {
                    let key = (l.node, l.session);
                    let prompt = self.draft(&key).text.clone();
                    return (Mode::Resume { node: key.0, session: key.1, account: 0, prompt }, None);
                }
                Some(_) => self.say("it is running: open it to prompt it", false),
                None => {}
            },
            // Onto a machine, this or another (ADR-0087).
            Key::Char('F') => match at {
                Some(l) if l.fork => return (self.open_fork(l.node, l.session, l.cwd), None),
                Some(_) => self.say("it cannot be forked from here", true),
                None => {}
            },
            Key::Char('L') => {
                if let Some(l) = at {
                    return (self.labels_input(l.node, l.session), None);
                }
            }
            Key::Char('D') => match at {
                Some(l) if l.ended => return (Mode::ConfirmDelete { node: l.node, session: l.session }, None),
                Some(_) => self.say("only an ended session is deleted: end it first", false),
                None => {}
            },
            _ => {}
        }
        (Mode::Normal, None)
    }

    /// A page of history as the hub sent it: the first replaces what was loaded.
    pub fn history_page(&mut self, page: HistoryPage, more: bool) {
        let h = &mut self.history;
        h.loading = false;
        h.error = None;
        if !more {
            h.items.clear();
            h.row = 0;
        }
        h.next = page.next;
        h.items.extend(page.items);
        self.refresh_days();
        if more {
            let n = self.listed().len();
            self.history.row = (self.history.row + 1).min(n.saturating_sub(1));
        }
    }

    /// The History tab's days, from its pages and the repository it keeps to.
    pub fn refresh_days(&mut self) {
        let h = &self.history;
        let items: Vec<HistoryItem> = h
            .items
            .iter()
            .filter(|i| h.filter.repo.is_empty() || saarthi_core::lists::in_repo(&i.session, &h.filter.repo))
            .cloned()
            .collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.history.days = saarthi_core::lists::history_days(items, now, self.offset_s);
        let n = self.listed().len();
        self.history.row = self.history.row.min(n.saturating_sub(1));
    }

    /// Sets the History tab's filter: the repository applies at once to what is loaded, the
    /// rest asks the hub again (or searches again).
    pub(super) fn set_history_filter(&mut self, to: SessionsFilter) -> Option<Action> {
        let h = &mut self.history;
        let asks = (to.node_id.as_str(), to.launcher.as_str(), &to.labels)
            != (h.filter.node_id.as_str(), h.filter.launcher.as_str(), &h.filter.labels);
        h.filter = to;
        h.row = 0;
        self.refresh_days();
        let h = &self.history;
        match (asks, h.query.is_empty()) {
            (false, _) => None,
            (true, true) => Some(Action::HistoryLoad { more: false }),
            (true, false) => Some(Action::Search { query: h.query.clone() }),
        }
    }

    /// How many sessions the history would have with `value` in one field, the others kept. None where the hub does not say
    /// it: it knows no repository as it is kept here, and one that is set keeps to what is loaded.
    pub fn history_kept(&self, field: usize, value: &str) -> Option<usize> {
        let (f, c) = (&self.history.filter, self.history.counts.as_ref()?);
        if !f.repo.is_empty() {
            return None;
        }
        let of =
            |all: &[saarthi_core::LabelValue], v: &str| all.iter().find(|x| x.value == v).map_or(0, |x| x.sessions);
        let n = match (field, value.split_once('=')) {
            (0, _) if value.is_empty() => c.nodes.iter().map(|x| x.sessions).sum(),
            (0, _) => of(&c.nodes, value),
            (1, _) if !value.is_empty() => {
                let to = SessionsFilter { launcher: value.into(), ..Default::default() };
                saarthi_core::lists::counted_by(
                    &c.launchers,
                    &saarthi_core::lists::filter_launcher(&to, self.you.clone()),
                )
            }
            (1, _) if f.launcher.is_empty() => c.total,
            (3, None) if f.labels.is_empty() => c.total,
            // Another label takes the place of the one that is set, and the hub counted with that one.
            (3, Some((key, v))) if f.labels.keys().all(|k| k == key) => {
                of(&c.labels.iter().find(|l| l.key == key)?.values, v)
            }
            _ => return None,
        };
        Some(n as usize)
    }

    /// The History filter's choices for a field: every machine; the launchers, repositories
    /// and labels of what is loaded and live, with the usual launcher kinds.
    pub fn history_filter_choices(&self, field: usize) -> Vec<(String, String)> {
        let mut infos: Vec<saarthi_core::SessionInfo> = self.history.items.iter().map(|i| i.session.clone()).collect();
        infos.extend(self.live.sessions.values().cloned());
        let mut values: Vec<(String, String)> = vec![(String::new(), "any".into())];
        let uniq = |mut v: Vec<String>| {
            v.retain(|x| !x.is_empty());
            v.sort();
            v.dedup();
            v
        };
        match field {
            0 => values.extend(self.sorted_nodes().iter().map(|n| (n.id.clone(), n.name.clone()))),
            1 => {
                values.extend([
                    (saarthi_core::lists::YOU.to_string(), "you".to_string()),
                    ("node:".into(), "by hand".into()),
                    ("client:".into(), "clients".into()),
                    ("session:".into(), "a session".into()),
                ]);
                let of = infos.iter().map(|s| s.launched_by.clone()).filter(|l| !l.starts_with("session:"));
                let by = uniq(of.collect());
                values.extend(by.into_iter().map(|l| (l.clone(), saarthi_core::lists::launcher_label(&l, &self.you))));
            }
            2 => values.extend(
                uniq(infos.iter().map(saarthi_core::lists::repo_of).collect()).into_iter().map(|r| (r.clone(), r)),
            ),
            _ => values.extend(
                uniq(infos.iter().flat_map(|s| s.labels.iter().map(|(k, v)| format!("{k}={v}"))).collect())
                    .into_iter()
                    .map(|l| (l.clone(), l)),
            ),
        }
        // What is set stays a choice even when nothing loaded has it.
        let now = self.history_filter_value(field);
        if !values.iter().any(|v| v.0 == now) {
            values.push((now.clone(), now));
        }
        values
    }

    pub fn history_filter_value(&self, field: usize) -> String {
        let f = &self.history.filter;
        match field {
            0 => f.node_id.clone(),
            1 => f.launcher.clone(),
            2 => f.repo.clone(),
            _ => f.labels.iter().next().map(|(k, v)| format!("{k}={v}")).unwrap_or_default(),
        }
    }

    /// The accounts an ended session can be resumed under: as it last ran first.
    pub fn resume_choices(&self) -> Vec<(String, Option<String>)> {
        let mut out = vec![("as it last ran".to_string(), None)];
        out.extend(self.live.accounts.iter().map(|t| (t.name.clone(), Some(t.name.clone()))));
        out.push(("the machine's own login".into(), Some(String::new())));
        out
    }

    /// A key in the form that resumes an ended session.
    pub(super) fn resume_key(
        &mut self,
        node: String,
        session: String,
        mut account: usize,
        mut prompt: String,
        key: Key,
    ) -> (Mode, Option<Action>) {
        let n = self.resume_choices().len();
        match key {
            Key::Esc => (Mode::Normal, None),
            Key::Left => {
                account = (account + n - 1) % n;
                (Mode::Resume { node, session, account, prompt }, None)
            }
            Key::Right | Key::Tab => {
                account = (account + 1) % n;
                (Mode::Resume { node, session, account, prompt }, None)
            }
            Key::Enter => {
                let account = self.resume_choices().get(account).and_then(|c| c.1.clone());
                (Mode::Normal, Some(Action::Resume { node, session, prompt: prompt.trim().to_string(), account }))
            }
            _ => {
                typed(&mut prompt, key, true);
                (Mode::Resume { node, session, account, prompt }, None)
            }
        }
    }
}
