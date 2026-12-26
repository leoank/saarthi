//! A question's answer, as Claude Code takes it.

use std::collections::BTreeSet;

use saarthi_core::Question;

use super::{Key, Mode, State, action::Action, input::typed};

/// The box as it was when `action` was sent from it, the last pick made.
pub(super) fn answered(from: Mode, action: &Action) -> Mode {
    match (from, action) {
        (
            Mode::Answer { node, pending, questions, at, cursor, mut picks, own },
            Action::Answer { answers, .. } | Action::AnswerQuestion { answers, .. },
        ) => {
            let (options, last) =
                (&questions[at].options, answers.last().map(|(_, a)| a.as_slice()).unwrap_or_default());
            let taken: BTreeSet<usize> = (0..options.len()).filter(|i| last.contains(&options[*i])).collect();
            // By its number one is taken wherever the cursor was.
            let cursor =
                if questions[at].multi_select { cursor } else { taken.first().copied().unwrap_or(options.len()) };
            picks[at] = taken;
            Mode::Answer { node, pending, questions, at, cursor, picks, own }
        }
        (from, _) => from,
    }
}

impl State {
    /// An action that the hub did not take, and why. An answer or a denial stands again where it was given, if nothing
    /// else is open there by now, or when its request is gone to again.
    pub fn not_taken(&mut self, action: &Action, why: String) {
        self.say(why, true);
        let Some(id) = action.answers() else { return };
        let waits = match action {
            Action::AnswerQuestion { session, .. } => {
                self.screen.as_ref().is_some_and(|sc| sc.session == *session && sc.open_question.is_some())
            }
            _ => self.live.pending.iter().any(|p| p.id == id),
        };
        if waits && *self.mode() == Mode::Normal {
            self.mode = self.answers.remove(&id);
        } else if !waits && !matches!(action, Action::AnswerQuestion { .. }) {
            // Somebody else decided it.
            self.answers.remove(&id);
        }
    }
}

/// As Claude Code asks: ↑↓ move over the options and, after them, the person's own answer;
/// a number picks its option; space ticks one of a multi-select; on the own answer, typing
/// writes it. Enter takes the option under the cursor (or the ticked ones, or what was
/// typed) and moves to the next question; after the last it sends every answer.
#[allow(clippy::too_many_arguments)]
pub(super) fn answer(
    node: String,
    pending: String,
    questions: Vec<Question>,
    mut at: usize,
    mut cursor: usize,
    mut picks: Vec<BTreeSet<usize>>,
    mut own: Vec<String>,
    key: Key,
) -> (Mode, Option<Action>) {
    let q = &questions[at];
    let typing = cursor == q.options.len();
    let mut take = false;
    match key {
        Key::Esc => return (Mode::Normal, None),
        Key::Up => cursor = cursor.saturating_sub(1),
        Key::Down => cursor = (cursor + 1).min(q.options.len()),
        Key::Backspace | Key::Char(_) | Key::Pasted(_) if typing => drop(typed(&mut own[at], key, false)),
        Key::Char(' ') if q.multi_select => {
            if !picks[at].remove(&cursor) {
                picks[at].insert(cursor);
            }
        }
        Key::Char(c @ '1'..='9') => {
            let i = c as usize - '1' as usize;
            if i < q.options.len() {
                cursor = i;
                if q.multi_select {
                    if !picks[at].remove(&i) {
                        picks[at].insert(i);
                    }
                } else {
                    take = true;
                }
            }
        }
        Key::Enter => take = !typing || !own[at].trim().is_empty(),
        _ => {}
    }
    if take {
        if typing {
            picks[at].clear();
        } else if !q.multi_select || picks[at].is_empty() {
            picks[at] = BTreeSet::from([cursor]);
        }
        if at + 1 < questions.len() {
            at += 1;
            cursor = 0;
        } else {
            let answers = questions
                .iter()
                .zip(picks.iter().zip(&own))
                .map(|(q, (p, own))| {
                    let labels = if own.trim().is_empty() {
                        p.iter().filter_map(|i| q.options.get(*i)).cloned().collect()
                    } else {
                        vec![own.trim().to_string()]
                    };
                    (q.question.clone(), labels)
                })
                .collect();
            return (Mode::Normal, Some(Action::Answer { node, pending, answers }));
        }
    }
    (Mode::Answer { node, pending, questions, at, cursor, picks, own }, None)
}
