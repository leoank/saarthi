//! The Stats tab (ADR-0088).

use super::{Key, Mode, State, action::Action};

/// What the Stats tab groups by, and over how long (ADR-0088).
pub const STATS_BY: [&str; 6] = ["label:project", "account", "model", "node", "directory", "launcher"];

pub const STATS_RANGE: [(&str, i64); 4] = [("7 days", 7), ("30 days", 30), ("90 days", 90), ("all time", 0)];

/// The Stats tab: the hub's answer, and the grouping and period it was asked for.
#[derive(Clone, Debug, Default)]
pub struct StatsView {
    pub data: Option<saarthi_core::StatsInfo>,
    pub by: usize,
    /// Into [`STATS_RANGE`]; 30 days at first.
    pub range: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub asked: bool,
    pub row: usize,
    /// The latest load asked for; an older answer is dropped.
    pub asked_gen: u64,
}

impl State {
    /// The Stats tab: `g` the next grouping, `t` the next period, ↑↓ a group.
    pub(super) fn stats_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let st = &mut self.stats;
        let n = st.data.as_ref().map(|d| d.groups.len()).unwrap_or(0);
        match key {
            Key::Up | Key::Char('k') => st.row = st.row.saturating_sub(1),
            Key::Down | Key::Char('j') => st.row = (st.row + 1).min(n.saturating_sub(1)),
            Key::Char('g') => {
                st.by = (st.by + 1) % STATS_BY.len();
                st.row = 0;
                return (Mode::Normal, Some(Action::StatsLoad));
            }
            Key::Char('t') => {
                st.range = (st.range + 1) % STATS_RANGE.len();
                st.row = 0;
                return (Mode::Normal, Some(Action::StatsLoad));
            }
            _ => {}
        }
        (Mode::Normal, None)
    }
}
