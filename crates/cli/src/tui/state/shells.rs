//! A session's background shells: their sheet, and what one wrote.

use saarthi_proto::event::v1::{BackgroundTask, Session};

use super::{Key, Mode, PAGE_ROWS, State, action::Action, now_ms};

/// How many shells Claude runs in the background for a session now.
pub fn running_shells(s: &Session) -> usize {
    s.background_tasks.iter().filter(|t| t.status == "running").count()
}

/// `1 shell`, `3 shells`.
pub fn shells(n: usize) -> String {
    if n == 1 { "1 shell".into() } else { format!("{n} shells") }
}

impl State {
    /// A session's background shells, as the hub last said.
    /// A session's background shells: the running first, then the latest started (item 8).
    pub fn tasks(&self, node: &str, session: &str) -> Vec<BackgroundTask> {
        let mut tasks = self
            .sessions
            .get(&(node.to_string(), session.to_string()))
            .map(|s| s.background_tasks.clone())
            .unwrap_or_default();
        tasks.sort_by_key(|t| (t.status != "running", std::cmp::Reverse(t.started_ms)));
        tasks
    }

    /// The shell under the sheet's cursor, when its output is to be fetched for the detail pane
    /// (item 28): it is not the one shown, or it runs and three seconds have passed; one fetch
    /// at a time. Taken as asked.
    pub fn due_sheet(&mut self, now_ms: i64) -> Option<(String, String, String)> {
        let Mode::Tasks { node, session, at } = self.mode() else { return None };
        let (node, session, at) = (node.clone(), session.clone(), *at);
        let t = self.tasks(&node, &session).into_iter().nth(at)?;
        let key = (node, session, t.id.clone());
        if self.sheet_asked.is_some() {
            return None;
        }
        let shown = self.sheet_output.as_ref().is_some_and(|(k, _)| *k == key);
        if shown && (t.status != "running" || now_ms - self.sheet_fetched_ms < 3_000) {
            return None;
        }
        self.sheet_asked = Some(key.clone());
        self.sheet_fetched_ms = now_ms;
        Some(key)
    }

    /// A detail fetch's answer: kept for the pane, an error said in its place.
    pub fn sheet_arrived(&mut self, key: (String, String, String), got: Result<(String, bool), String>) {
        if self.sheet_asked.as_ref() == Some(&key) {
            self.sheet_asked = None;
        }
        let text = got.map(|(t, _)| t).unwrap_or_else(|e| format!("its output could not be read: {e}"));
        self.sheet_output = Some((key, text));
    }

    /// A shell's output is being fetched in the background.
    pub fn asked_output(&mut self, node: &str, session: &str, task: &str) {
        self.output_asked = Some((node.to_string(), session.to_string(), task.to_string()));
        self.output_fetched_ms = now_ms();
    }

    /// A background fetch's answer: shown when its output is still open, or when its sheet is
    /// still where it was asked from; otherwise dropped, so Esc before it arrives stays put.
    pub fn output_arrived(&mut self, node: String, session: String, task: String, got: Result<(String, bool), String>) {
        if self.output_asked.as_ref() != Some(&(node.clone(), session.clone(), task.clone())) {
            return;
        }
        self.output_asked = None;
        let waiting = match self.mode() {
            Mode::Output { node: n, session: s, task: t, .. } => n == &node && s == &session && t == &task,
            Mode::Tasks { node: n, session: s, .. } => n == &node && s == &session,
            _ => false,
        };
        if !waiting {
            return;
        }
        match got {
            Ok((text, truncated)) => self.show_output(node, session, task, text, truncated),
            Err(e) => self.say(e, true),
        }
    }

    pub fn show_output(&mut self, node: String, session: String, task: String, text: String, truncated: bool) {
        let back = match self.mode() {
            Mode::Output { task: shown, back, .. } if *shown == task => *back,
            _ => 0,
        };
        self.mode = Some(Mode::Output { node, session, task, text, truncated, back });
        self.output_fetched_ms = now_ms();
    }

    /// What a running shell shown in full wrote, asked again every few seconds, so its
    /// output moves as a terminal's would (item 8).
    pub fn due_output(&mut self, now_ms: i64) -> Option<Action> {
        let Mode::Output { node, session, task, .. } = self.mode() else { return None };
        let (node, session, task) = (node.clone(), session.clone(), task.clone());
        let running = self.tasks(&node, &session).iter().any(|t| t.id == task && t.status == "running");
        if !running || self.output_asked.is_some() || now_ms - self.output_fetched_ms < 3_000 {
            return None;
        }
        self.output_fetched_ms = now_ms;
        Some(Action::TaskOutput { node, session, task })
    }

    /// A key in the sheet of a session's background shells.
    pub(super) fn tasks_key(&mut self, node: String, session: String, at: usize, key: Key) -> (Mode, Option<Action>) {
        let tasks = self.tasks(&node, &session);
        let task = tasks.get(at).map(|t| t.id.clone());
        // The detail pane, with the keys: ↑↓ PgUp PgDn scroll it, ← h Esc back to the list.
        let in_detail = self.sheet_focus
            && matches!(
                key,
                Key::Up | Key::Down | Key::Char('k' | 'j' | 'h') | Key::PageUp | Key::PageDown | Key::Left | Key::Esc
            );
        if in_detail {
            // lines up from the output's end, which the drawing keeps within it
            match key {
                Key::Up | Key::Char('k') => self.sheet_scroll.set(self.sheet_scroll.get() + 1),
                Key::Down | Key::Char('j') => self.sheet_scroll.set(self.sheet_scroll.get().saturating_sub(1)),
                Key::PageUp => self.sheet_scroll.set(self.sheet_scroll.get() + PAGE_ROWS),
                Key::PageDown => self.sheet_scroll.set(self.sheet_scroll.get().saturating_sub(PAGE_ROWS)),
                _ => self.sheet_focus = false,
            }
            (Mode::Tasks { node, session, at }, None)
        } else {
            match (key, task) {
                (Key::Right | Key::Char('l'), Some(_)) => {
                    self.sheet_focus = true;
                    (Mode::Tasks { node, session, at }, None)
                }
                (Key::Char('y'), Some(_)) => {
                    let t = &tasks[at];
                    let text = if t.command.is_empty() { t.description.clone() } else { t.command.clone() };
                    (
                        Mode::Tasks { node: node.clone(), session: session.clone(), at },
                        Some(Action::Copy { text, what: "its command".into() }),
                    )
                }
                (Key::Char('V'), Some(_)) => {
                    let t = &tasks[at];
                    let mut lines: Vec<String> = Vec::new();
                    if !t.description.is_empty() && t.description != t.command {
                        lines.push(t.description.clone());
                        lines.push(String::new());
                    }
                    lines.extend(t.command.lines().map(str::to_string));
                    lines.push(String::new());
                    lines.push(format!("{} {}", t.kind, t.id));
                    // on the command's first line
                    let first = if !t.description.is_empty() && t.description != t.command { 2 } else { 0 };
                    let back = Box::new(Mode::Tasks { node, session, at });
                    (Mode::Select { title: "the shell".into(), lines, anchor: first, at: first, back }, None)
                }
                (Key::Up | Key::Char('k'), _) => {
                    self.sheet_scroll.set(0);
                    (Mode::Tasks { node, session, at: at.saturating_sub(1) }, None)
                }
                (Key::Down | Key::Char('j'), _) => {
                    self.sheet_scroll.set(0);
                    (Mode::Tasks { at: (at + 1).min(tasks.len().saturating_sub(1)), node, session }, None)
                }
                (Key::Enter, Some(task)) => (
                    Mode::Tasks { node: node.clone(), session: session.clone(), at },
                    Some(Action::TaskOutput { node, session, task }),
                ),
                (Key::Char('s'), Some(task)) if tasks[at].status == "running" => (
                    Mode::Tasks { node: node.clone(), session: session.clone(), at },
                    Some(Action::StopTask { node, session, task }),
                ),
                (Key::Esc | Key::Ctrl('b') | Key::Char('q'), _) => {
                    self.sheet_scroll.set(0);
                    self.sheet_focus = false;
                    (Mode::Normal, None)
                }
                (Key::Char('e'), _) => {
                    self.shell_whole = !self.shell_whole;
                    (Mode::Tasks { node, session, at }, None)
                }
                _ => (Mode::Tasks { node, session, at }, None),
            }
        }
    }

    /// A key over what a background shell wrote.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn output_key(
        &mut self,
        node: String,
        session: String,
        task: String,
        text: String,
        truncated: bool,
        back: usize,
        key: Key,
    ) -> (Mode, Option<Action>) {
        match key {
            Key::Up | Key::Char('k') => (Mode::Output { node, session, task, text, truncated, back: back + 1 }, None),
            Key::PageUp => (Mode::Output { node, session, task, text, truncated, back: back + PAGE_ROWS }, None),
            Key::Down | Key::Char('j') => {
                (Mode::Output { node, session, task, text, truncated, back: back.saturating_sub(1) }, None)
            }
            Key::PageDown => {
                (Mode::Output { node, session, task, text, truncated, back: back.saturating_sub(PAGE_ROWS) }, None)
            }
            Key::Home => (Mode::Output { node, session, task, back: text.lines().count(), text, truncated }, None),
            Key::End => (Mode::Output { node, session, task, text, truncated, back: 0 }, None),
            Key::Char('r') => (
                Mode::Output {
                    node: node.clone(),
                    session: session.clone(),
                    task: task.clone(),
                    text,
                    truncated,
                    back,
                },
                Some(Action::TaskOutput { node, session, task }),
            ),
            Key::Char('s') => (
                Mode::Output {
                    node: node.clone(),
                    session: session.clone(),
                    task: task.clone(),
                    text,
                    truncated,
                    back,
                },
                Some(Action::StopTask { node, session, task }),
            ),
            Key::Char('e') => {
                self.shell_whole = !self.shell_whole;
                (Mode::Output { node, session, task, text, truncated, back }, None)
            }
            Key::Char('y') => {
                let copy = Action::Copy { text: text.clone(), what: "its output".into() };
                (Mode::Output { node, session, task, text, truncated, back }, Some(copy))
            }
            Key::Char('V') => {
                let lines: Vec<String> = text.lines().map(str::to_string).collect();
                let at = lines.len().saturating_sub(1 + back);
                let back_to = Box::new(Mode::Output { node, session, task, text, truncated, back });
                (Mode::Select { title: "its output".into(), lines, anchor: at, at, back: back_to }, None)
            }
            _ => {
                let at = self.tasks(&node, &session).iter().position(|t| t.id == task).unwrap_or(0);
                (Mode::Tasks { node, session, at }, None)
            }
        }
    }
}
