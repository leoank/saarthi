//! Text typed for a purpose: a prompt, a reason, words to search, a date, labels.

use super::{Key, Mode, State, action::Action, machines::expiry_ms};

#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Prompt {
        node: String,
        session: String,
    },
    Deny {
        node: String,
        pending: String,
    },
    /// Words to search every session's transcript for.
    Search,
    /// When an account's token expires: `YYYY-MM-DD`, or `clear` for a year after first seen.
    Expiry {
        name: String,
    },
    /// A session's labels (ADR-0088): `key=value` to set, `-key` to take off.
    Labels {
        node: String,
        session: String,
    },
}

/// Labels to set, and keys to remove.
pub type LabelChanges = (Vec<(String, String)>, Vec<String>);

/// A key in a text being typed, whichever box that is in: whether the key was for the text. `lines` when
/// it may have more than one, by Ctrl-J.
pub(super) fn typed(text: &mut String, key: Key, lines: bool) -> bool {
    match key {
        Key::Backspace => drop(text.pop()),
        Key::Ctrl('j') if lines => text.push('\n'),
        Key::Pasted('\n') if !lines => text.push(' '),
        Key::Char(c) | Key::Pasted(c) => text.push(c),
        _ => return false,
    }
    true
}

/// `key=value` words to set and `-key` words to remove; an error names a word that is
/// neither.
pub fn parse_labels(text: &str) -> Result<LabelChanges, String> {
    let (mut set, mut remove) = (Vec::new(), Vec::new());
    for w in text.split_whitespace() {
        if let Some(k) = w.strip_prefix('-') {
            remove.push(k.to_string());
        } else if let Some((k, v)) = w.split_once('=') {
            set.push((k.to_string(), v.to_string()));
        } else {
            return Err(format!("{w:?}: key=value to set, -key to remove"));
        }
    }
    Ok((set, remove))
}

pub(super) fn input(purpose: Purpose, mut text: String, key: Key) -> (Mode, Option<Action>) {
    match key {
        Key::Esc => (Mode::Normal, None),
        Key::Enter => {
            let action = match purpose {
                Purpose::Prompt { node, session } => {
                    if text.trim().is_empty() {
                        return (Mode::Normal, None);
                    }
                    Action::Prompt { node, session, text: text.trim().to_string() }
                }
                Purpose::Deny { node, pending } => Action::Deny { node, pending, message: text.trim().to_string() },
                Purpose::Search => Action::Search { query: text.trim().to_string() },
                Purpose::Expiry { name } => match expiry_ms(text.trim()) {
                    Some(expires_ms) => Action::SetExpiry { name, expires_ms },
                    None => return (Mode::Input { purpose: Purpose::Expiry { name }, text }, None),
                },
                Purpose::Labels { node, session } => match parse_labels(&text) {
                    Ok((set, remove)) if !set.is_empty() || !remove.is_empty() => {
                        Action::SetLabels { node, session, set, remove }
                    }
                    Ok(_) => return (Mode::Normal, None),
                    Err(_) => return (Mode::Input { purpose: Purpose::Labels { node, session }, text }, None),
                },
            };
            (Mode::Normal, Some(action))
        }
        _ => {
            typed(&mut text, key, true);
            (Mode::Input { purpose, text }, None)
        }
    }
}

impl State {
    /// A session's labels, as `key=value` words, from the live list or the history.
    pub fn labels_of(&self, node: &str, session: &str) -> String {
        let from_history = || {
            let listed =
                self.history.items.iter().map(|h| &h.session).chain(self.history.hits.iter().map(|h| &h.session));
            listed.into_iter().find(|s| s.node_id == node && s.id == session).map(|s| s.labels.clone())
        };
        let labels = self
            .sessions
            .get(&(node.to_string(), session.to_string()))
            .map(|s| s.labels.clone())
            .or_else(from_history)
            .unwrap_or_default();
        let sorted: std::collections::BTreeMap<_, _> = labels.into_iter().collect();
        sorted.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
    }

    /// Asks for a session's labels to change; the box shows what it has.
    pub(super) fn labels_input(&self, node: String, session: String) -> Mode {
        Mode::Input { purpose: Purpose::Labels { node, session }, text: String::new() }
    }
}
