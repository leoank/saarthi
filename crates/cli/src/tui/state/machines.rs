//! The Machines and Accounts tabs, and the pickers they open.

use std::collections::HashMap;

use super::{Key, Mode, State, action::Action, input::Purpose};

/// A day typed for a token's expiry, `YYYY-MM-DD` from its start in UTC as `saarthi ctl`
/// takes it, or `clear` (0).
pub fn expiry_ms(text: &str) -> Option<i64> {
    if text == "clear" {
        return Some(0);
    }
    let d: jiff::civil::Date = text.parse().ok()?;
    Some(d.to_zoned(jiff::tz::TimeZone::UTC).ok()?.timestamp().as_millisecond())
}

impl State {
    /// A machine's default account: the hub's accounts, or its own login.
    pub fn default_choices(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> =
            self.live.accounts.iter().map(|t| (t.name.clone(), t.name.clone())).collect();
        out.push(("its own login".into(), String::new()));
        out
    }

    /// The latest value of each of a machine's metrics over the samples fetched: a sample
    /// carries only some (the usage poller's, keep-awake's own).
    pub fn latest_health(&self, node: &str) -> HashMap<String, f64> {
        let mut out = HashMap::new();
        for p in self.health.get(node).into_iter().flatten() {
            for m in &p.metrics {
                out.insert(m.name.clone(), m.value);
            }
        }
        out
    }

    pub(super) fn machine_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let nodes: Vec<String> = self.sorted_nodes().iter().map(|n| n.id.clone()).collect();
        let row = self.machine_row.min(nodes.len().saturating_sub(1));
        let moved = match key {
            Key::Up | Key::Char('k') => Some(row.saturating_sub(1)),
            Key::Down | Key::Char('j') => Some((row + 1).min(nodes.len().saturating_sub(1))),
            _ => None,
        };
        if let Some(to) = moved {
            self.machine_row = to;
            // Its health, the first time the cursor comes to it.
            return (
                Mode::Normal,
                nodes.get(to).filter(|n| !self.health.contains_key(*n)).map(|n| Action::Health { node: n.clone() }),
            );
        }
        let Some(node) = nodes.get(row).cloned() else { return (Mode::Normal, None) };
        match key {
            Key::Enter => (Mode::Normal, Some(Action::Health { node })),
            Key::Char('w') => {
                let on = self.latest_health(&node).get("node.keep_awake_enabled") != Some(&1.0);
                (Mode::Normal, Some(Action::SetKeepAwake { node, on }))
            }
            Key::Char('a') => {
                let now = self.live.nodes.get(&node).map(|n| n.default_claude_token.clone()).unwrap_or_default();
                let at = self.default_choices().iter().position(|c| c.1 == now).unwrap_or(0);
                (Mode::DefaultAccount { node, at }, None)
            }
            _ => (Mode::Normal, None),
        }
    }

    pub(super) fn account_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let row = self.account_row.min(self.live.accounts.len().saturating_sub(1));
        match key {
            Key::Up | Key::Char('k') => self.account_row = row.saturating_sub(1),
            Key::Down | Key::Char('j') => self.account_row = (row + 1).min(self.live.accounts.len().saturating_sub(1)),
            _ => {}
        }
        let Some(t) = self.live.accounts.get(row) else { return (Mode::Normal, None) };
        if matches!(key, Key::Char('e' | 'm')) && !t.can_set {
            let whose = format!("nothing of {} is yours to change: it is {}'s", t.name, t.person);
            self.say(&whose, false);
            return (Mode::Normal, None);
        }
        match key {
            Key::Char('e') => {
                let text = if t.expiry_set { saarthi_core::format::date(t.expires_ms) } else { String::new() };
                (Mode::Input { purpose: Purpose::Expiry { name: t.name.clone() }, text }, None)
            }
            Key::Char('m') => {
                let at = self.account_models(&t.name).iter().position(|c| c.value == t.default_model).unwrap_or(0);
                (Mode::AccountModel { name: t.name.clone(), at }, None)
            }
            _ => (Mode::Normal, None),
        }
    }

    /// A key in the picker of a machine's default account.
    pub(super) fn default_account_key(&mut self, node: String, at: usize, key: Key) -> (Mode, Option<Action>) {
        let choices = self.default_choices();
        match key {
            Key::Up | Key::Char('k') => (Mode::DefaultAccount { node, at: at.saturating_sub(1) }, None),
            Key::Down | Key::Char('j') => {
                (Mode::DefaultAccount { node, at: (at + 1).min(choices.len().saturating_sub(1)) }, None)
            }
            Key::Enter => {
                (Mode::Normal, choices.get(at).map(|c| Action::SetDefaultAccount { node, name: c.1.clone() }))
            }
            _ => (Mode::Normal, None),
        }
    }

    /// A key in the picker of an account's default model.
    pub(super) fn account_model_key(&mut self, name: String, at: usize, key: Key) -> (Mode, Option<Action>) {
        let choices = self.account_models(&name);
        match key {
            Key::Up | Key::Char('k') => (Mode::AccountModel { name, at: at.saturating_sub(1) }, None),
            Key::Down | Key::Char('j') => {
                (Mode::AccountModel { name, at: (at + 1).min(choices.len().saturating_sub(1)) }, None)
            }
            Key::Enter => {
                let model = choices.get(at).map(|c| c.value.clone()).unwrap_or_default();
                (Mode::Normal, Some(Action::SetAccountModel { name, model }))
            }
            _ => (Mode::Normal, None),
        }
    }
}
