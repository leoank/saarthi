//! What a list is filtered by: the Agents tab's and the History tab's, field by field, and the picker of a field's values.

use saarthi_core::lists::SessionsFilter;

use super::{Key, Mode, State, action::Action, input::typed};

/// A filter field's values, narrowed by what is typed (item 14): stepping through them with
/// ←→ was fine for three machines and hopeless for forty repositories.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pick {
    pub query: String,
    /// Among the values the query keeps.
    pub at: usize,
}

/// A filter value as the picker lists it: what it sets, what it shows, and how many sessions there would be with it and
/// the other fields as they are, where that is known.
pub type FilterChoice = (String, String, Option<usize>);

/// Values a filter's picker shows at once; PgUp and PgDn move by as many.
pub const PICK_ROWS: usize = 12;

/// The Agents tab's filter fields, in the form's order.
pub const FILTER_FIELDS: [&str; 4] = ["machine", "launched by", "repository", "label"];

/// Whether a value typed in a picker can be set though nothing listed has it: a repository,
/// or a label as `key=value` (the hub may hold sessions the client has not loaded).
pub(super) fn typed_value_fits(field: usize, typed: &str) -> bool {
    let t = typed.trim();
    match field {
        2 => !t.is_empty(),
        3 => t.split_once('=').is_some_and(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty()),
        _ => false,
    }
}

/// The filter with one field set to `value` (a label as `key=value`; empty clears it).
pub(super) fn with_field(f: &SessionsFilter, field: usize, value: &str) -> SessionsFilter {
    let mut f = f.clone();
    match field {
        0 => f.node_id = value.to_string(),
        1 => f.launcher = value.to_string(),
        2 => f.repo = value.to_string(),
        _ => {
            f.labels.clear();
            if let Some((k, v)) = value.split_once('=') {
                f.labels.insert(k.to_string(), v.to_string());
            }
        }
    }
    f
}

impl State {
    /// A filter field's value now, on the Agents tab or with `history` the History tab.
    pub fn filter_field(&self, field: usize, history: bool) -> String {
        if history { self.history_filter_value(field) } else { self.filter_value(field) }
    }

    /// A field's values the query keeps (item 14): "any" first, then those whose name or value
    /// holds every word typed, in any case.
    pub fn picked(&self, field: usize, history: bool, query: &str) -> Vec<FilterChoice> {
        let all: Vec<FilterChoice> = if history {
            {
                let kept = |v: &str| self.history_kept(field, v);
                self.history_filter_choices(field)
                    .into_iter()
                    .map(|(v, l)| (kept(&v), v, l))
                    .map(|(n, v, l)| (v, l, n))
                    .collect()
            }
        } else {
            self.filter_choices(field).into_iter().map(|(v, l, n)| (v, l, Some(n))).collect()
        };
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        all.into_iter()
            .filter(|(v, l, _)| {
                let hay = format!("{} {}", l.to_lowercase(), v.to_lowercase());
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect()
    }

    /// Sets one field of a tab's filter; what to do next, as the tab needs it.
    pub(super) fn set_filter_field(&mut self, field: usize, history: bool, value: &str) -> Option<Action> {
        if history {
            let to = with_field(&self.history.filter, field, value);
            return self.set_history_filter(to);
        }
        self.filter = with_field(&self.filter, field, value);
        self.row = 0;
        self.clamp();
        Some(Action::FilterChanged)
    }

    /// A key in the list of a filter field's values.
    pub(super) fn pick_key(&mut self, field: usize, history: bool, mut pick: Pick, key: Key) -> (Mode, Option<Action>) {
        let choices = self.picked(field, history, &pick.query);
        match key {
            Key::Esc => (Mode::Filter { field, history, pick: None }, None),
            Key::Up => {
                pick.at = pick.at.saturating_sub(1);
                (Mode::Filter { field, history, pick: Some(pick) }, None)
            }
            Key::Down => {
                pick.at = (pick.at + 1).min(choices.len().saturating_sub(1));
                (Mode::Filter { field, history, pick: Some(pick) }, None)
            }
            Key::PageUp => {
                pick.at = pick.at.saturating_sub(PICK_ROWS);
                (Mode::Filter { field, history, pick: Some(pick) }, None)
            }
            Key::PageDown => {
                pick.at = (pick.at + PICK_ROWS).min(choices.len().saturating_sub(1));
                (Mode::Filter { field, history, pick: Some(pick) }, None)
            }
            Key::Enter => {
                let value = match choices.get(pick.at) {
                    // It would leave nothing, and says so.
                    Some(c) if c.2 == Some(0) && !c.0.is_empty() => None,
                    Some(c) => Some(c.0.clone()),
                    // A repository or label nothing loaded has yet, as typed.
                    None if typed_value_fits(field, &pick.query) => Some(pick.query.trim().to_string()),
                    None => None,
                };
                match value {
                    Some(v) => (Mode::Filter { field, history, pick: None }, self.set_filter_field(field, history, &v)),
                    None => (Mode::Filter { field, history, pick: Some(pick) }, None),
                }
            }
            Key::Ctrl('w') | Key::Ctrl('l') => (Mode::Filter { field, history, pick: Some(Pick::default()) }, None),
            _ => {
                if typed(&mut pick.query, key, false) {
                    pick.at = 0;
                }
                (Mode::Filter { field, history, pick: Some(pick) }, None)
            }
        }
    }

    /// A key among the filter's fields.
    pub(super) fn filter_key(&mut self, field: usize, history: bool, key: Key) -> (Mode, Option<Action>) {
        match key {
            Key::Up | Key::BackTab | Key::Char('k') => {
                (Mode::Filter { field: field.saturating_sub(1), history, pick: None }, None)
            }
            Key::Down | Key::Tab | Key::Char('j') => {
                (Mode::Filter { field: (field + 1).min(FILTER_FIELDS.len() - 1), history, pick: None }, None)
            }
            // Its values, the one set under the cursor.
            Key::Enter | Key::Right | Key::Char(' ') => {
                let now = self.filter_field(field, history);
                let at = self.picked(field, history, "").iter().position(|c| c.0 == now).unwrap_or(0);
                (Mode::Filter { field, history, pick: Some(Pick { query: String::new(), at }) }, None)
            }
            Key::Backspace | Key::Left => {
                (Mode::Filter { field, history, pick: None }, self.set_filter_field(field, history, ""))
            }
            Key::Char('c') => {
                let action = if history {
                    self.set_history_filter(SessionsFilter::default())
                } else {
                    self.filter = SessionsFilter::default();
                    self.row = 0;
                    self.clamp();
                    Some(Action::FilterChanged)
                };
                (Mode::Filter { field, history, pick: None }, action)
            }
            _ => (Mode::Normal, None),
        }
    }
}
