//! A session's background shells: their list with how each goes on, and a page for what one wrote.

use std::cell::Cell;
use std::sync::Arc;

use saarthi_core::format::span;
use saarthi_core::written::{Written, WrittenLine};
use saarthi_core::{BackgroundTask, SessionInfo, TaskOutput};

use super::{Key, Mode, State, action::Action, input::typed};

/// How many shells Claude runs in the background for a session now.
pub fn running_shells(s: &SessionInfo) -> usize {
    s.background_tasks.iter().filter(|t| t.running()).count()
}

/// `1 shell`, `3 shells`.
pub fn shells(n: usize) -> String {
    if n == 1 { "1 shell".into() } else { format!("{n} shells") }
}

/// From here on, one that has written nothing more is quiet.
const QUIET_MS: i64 = 60_000;

/// How a shell goes on or how it ended, in the app's words, and no more than is known: *running 41m, quiet for 12m*, *failed
/// with 101 after 6m*.
pub fn shell_says(t: &BackgroundTask, now_ms: i64) -> String {
    let after = match t.ended_ms > 0 && t.started_ms > 0 {
        true => format!(" after {}", span(t.ended_ms - t.started_ms)),
        false => String::new(),
    };
    match t.status.as_str() {
        "running" => {
            let took = if t.started_ms > 0 { format!(" {}", span(now_ms - t.started_ms)) } else { String::new() };
            let goes = match t.wrote_ms {
                0 => String::new(),
                at if now_ms - at >= QUIET_MS => format!(", quiet for {}", span(now_ms - at)),
                _ => ", writes".into(),
            };
            format!("running{took}{goes}")
        }
        "completed" => format!("{}{after}", if t.exit_code == Some(0) { "ended well" } else { "ended" }),
        "failed" => format!("failed{}{after}", t.exit_code.map(|c| format!(" with {c}")).unwrap_or_default()),
        "stopped" => format!("stopped{after}"),
        _ => "ended, nobody said how".into(),
    }
}

/// A line of what a shell wrote, once for as many `times` as it stands there in a row.
pub struct Wrote {
    pub line: WrittenLine,
    pub text: String,
    pub times: usize,
}

fn text_of(line: &WrittenLine) -> String {
    line.spans.iter().map(|s| s.text.as_str()).collect()
}

/// How far back a program may still write over its lines, as those do that redraw several at once.
const REDRAWN: usize = 80;

/// One shell's page: what it wrote, followed until one scrolls up.
#[derive(Default)]
pub struct ShellPage {
    session: String,
    pub task: String,
    written: Arc<Written>,
    raw: Vec<WrittenLine>,
    /// None until it was read once.
    pub lines: Option<Vec<Wrote>>,
    gone: u32,
    next: String,
    /// Something came before the first of them, or between, that is not here.
    pub cut: bool,
    pub error: Option<String>,
    /// The line at the top of the page; none while its end is followed. The drawing sets it back once the end is in view.
    pub top: Cell<Option<usize>>,
    /// The first line that the last drawing has whole, and how many it has.
    pub drawn: Cell<(usize, usize)>,
    /// What is looked for, and whether it is being typed.
    pub find: Option<String>,
    pub typing: bool,
    /// All of the command is shown.
    pub whole: bool,
    asking: bool,
    asked_ms: i64,
    asked_running: bool,
}

impl ShellPage {
    /// The lines on the page: those with what is looked for, or all.
    pub fn shown(&self) -> Vec<&Wrote> {
        let query = self.find.as_deref().unwrap_or_default().trim().to_lowercase();
        self.lines.iter().flatten().filter(|l| query.is_empty() || l.text.to_lowercase().contains(&query)).collect()
    }

    /// How many lines it wrote, of those that are kept.
    pub fn count(&self) -> usize {
        self.raw.len()
    }

    fn take(&mut self, got: TaskOutput) {
        // The file began again; an older machine gives the whole end each time.
        if got.anew || self.next.is_empty() {
            (self.written, self.gone, self.cut) = (Written::new(), 0, false);
            self.raw.clear();
        }
        self.next = got.next;
        if !got.output.is_empty() || self.lines.is_none() {
            self.written.take(&got.output);
            let went = (self.written.gone() - self.gone) as usize;
            self.raw.drain(..went.min(self.raw.len()));
            self.gone += went as u32;
            self.top.set(self.top.get().map(|top| top.saturating_sub(went)));
            // Those before are as they were.
            self.raw.truncate(self.raw.len().saturating_sub(REDRAWN));
            self.raw.extend(self.written.lines(self.raw.len() as u32));
            let mut lines: Vec<Wrote> = Vec::new();
            for line in &self.raw {
                let text = text_of(line);
                match lines.last_mut() {
                    Some(last) if last.text == text && !text.trim().is_empty() => last.times += 1,
                    _ => lines.push(Wrote { line: line.clone(), text, times: 1 }),
                }
            }
            self.lines = Some(lines);
        }
        self.cut |= got.truncated || self.gone > 0;
        self.error = None;
    }

    /// The page moved by so many lines; past its end it is followed again.
    fn moves(&self, by: isize) {
        let (first, whole) = self.drawn.get();
        let to = first.saturating_add_signed(by);
        self.top.set((by < 0 || first + whole < self.shown().len()).then_some(to));
    }
}

/// What is asked of the shells while somebody looks at them.
#[derive(Clone, Debug, PartialEq)]
pub enum ShellsAsk {
    List { session: String },
    Wrote { session: String, task: String, from: String },
}

impl State {
    /// A session's background shells: the running first, then the latest started (item 8). How each goes on was asked for;
    /// what the session says of one is never older than that.
    pub fn tasks(&self, session: &str) -> Vec<BackgroundTask> {
        let mut tasks = self.live.sessions.get(session).map(|s| s.background_tasks.clone()).unwrap_or_default();
        for t in &mut tasks {
            if let Some(told) = self.told.get(&t.id).filter(|told| told.status == t.status) {
                let (command, description) = (std::mem::take(&mut t.command), std::mem::take(&mut t.description));
                *t = BackgroundTask { command, description, ..told.clone() };
            }
        }
        tasks.sort_by_key(|t| (!t.running(), std::cmp::Reverse(t.started_ms)));
        tasks
    }

    /// What is to be asked now: how all of them go on every three seconds, and what the open one wrote since, every two while
    /// it runs and once after. One of each at a time.
    pub fn shells_to_ask(&mut self, now_ms: i64) -> Vec<ShellsAsk> {
        let session = match self.mode() {
            Mode::Tasks { session, .. } | Mode::Shell { session, .. } | Mode::StopShell { session, .. } => {
                session.clone()
            }
            Mode::Select { .. } => return Vec::new(),
            _ => {
                self.told.clear();
                (self.told_ms, self.shell) = (0, None);
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        if !self.told_asking && (self.told_ms == 0 || now_ms - self.told_ms >= 3_000) {
            (self.told_asking, self.told_ms) = (true, now_ms);
            out.push(ShellsAsk::List { session: session.clone() });
        }
        let tasks = self.tasks(&session);
        if let Some(p) = self.shell.as_mut().filter(|p| !p.asking) {
            let running = tasks.iter().any(|t| t.id == p.task && t.running());
            if p.asked_ms == 0 || running && now_ms - p.asked_ms >= 2_000 || p.asked_running && !running {
                (p.asking, p.asked_ms, p.asked_running) = (true, now_ms, running);
                out.push(ShellsAsk::Wrote { session, task: p.task.clone(), from: p.next.clone() });
            }
        }
        out
    }

    pub fn shells_told(&mut self, got: Result<Vec<BackgroundTask>, String>) {
        self.told_asking = false;
        // One that cannot say it has them in its session all the same.
        if let Ok(all) = got {
            self.told = all.into_iter().map(|t| (t.id.clone(), t)).collect();
        }
    }

    /// What a shell wrote since, dropped if another is looked at meanwhile.
    pub fn shell_wrote(&mut self, session: &str, task: &str, got: Result<TaskOutput, String>) {
        let Some(p) = self.shell.as_mut().filter(|p| p.session == session && p.task == task) else { return };
        p.asking = false;
        match got {
            Ok(got) => p.take(got),
            Err(why) => p.error = Some(why),
        }
    }

    fn open_shell(&mut self, node: String, session: String, task: String) -> Mode {
        self.shell = Some(ShellPage { session: session.clone(), task: task.clone(), ..Default::default() });
        Mode::Shell { node, session, task }
    }

    /// A key in the list of a session's background shells.
    pub(super) fn tasks_key(&mut self, node: String, session: String, at: usize, key: Key) -> (Mode, Option<Action>) {
        let tasks = self.tasks(&session);
        let last = tasks.len().saturating_sub(1);
        let list = |at| Mode::Tasks { node: node.clone(), session: session.clone(), at };
        match (key, tasks.get(at)) {
            (Key::Up | Key::Char('k'), _) => (list(at.saturating_sub(1)), None),
            (Key::Down | Key::Char('j'), _) => (list((at + 1).min(last)), None),
            (Key::Home, _) => (list(0), None),
            (Key::End, _) => (list(last), None),
            (Key::Enter | Key::Right | Key::Char('l'), Some(t)) => (self.open_shell(node, session, t.id.clone()), None),
            (Key::Char('Y'), Some(t)) => (list(at), Some(copy_command(t))),
            (Key::Char('s'), Some(t)) if t.running() => {
                let back = Box::new(list(at));
                (Mode::StopShell { node, session, task: t.id.clone(), back }, None)
            }
            (Key::Esc | Key::Ctrl('b') | Key::Char('q'), _) => (Mode::Normal, None),
            _ => (list(at), None),
        }
    }

    /// A key on the page of one.
    pub(super) fn shell_key(
        &mut self,
        node: String,
        session: String,
        task: String,
        key: Key,
    ) -> (Mode, Option<Action>) {
        let tasks = self.tasks(&session);
        let at = tasks.iter().position(|t| t.id == task);
        let list = Mode::Tasks { node: node.clone(), session: session.clone(), at: at.unwrap_or(0) };
        let (Some(at), Some(p)) = (at, self.shell.as_mut()) else { return (list, None) };
        let here = Mode::Shell { node: node.clone(), session: session.clone(), task: task.clone() };
        if p.typing {
            match key {
                Key::Esc => (p.find, p.typing) = (None, false),
                Key::Enter => {
                    p.typing = false;
                    p.find = p.find.take().filter(|q| !q.trim().is_empty());
                }
                key => {
                    typed(p.find.get_or_insert_default(), key, false);
                }
            }
            p.top.set(None);
            return (here, None);
        }
        match key {
            Key::Up | Key::Char('k') => p.moves(-1),
            Key::Down | Key::Char('j') => p.moves(1),
            Key::PageUp => p.moves(-(p.drawn.get().1.max(2) as isize - 1)),
            Key::PageDown => p.moves(p.drawn.get().1.max(2) as isize - 1),
            Key::Home | Key::Char('g') => p.top.set(Some(0)),
            Key::End | Key::Char('G') => p.top.set(None),
            Key::Char('!') => {
                let first = p.shown().iter().position(|l| l.line.error);
                p.top.set(first.map(|n| n.saturating_sub(1)).or(p.top.get()));
            }
            Key::Char('/') => {
                p.typing = true;
                p.find.get_or_insert_default();
            }
            Key::Char('e') => p.whole = !p.whole,
            // Asked again at once, for one that could not be read.
            Key::Char('r') => p.asked_ms = 0,
            Key::Char('y') if p.count() > 0 => {
                let n = p.count();
                let what = if n == 1 { "its line".into() } else { format!("its {n} lines") };
                let text = p.raw.iter().map(text_of).collect::<Vec<_>>().join("\n");
                return (here, Some(Action::Copy { text, what }));
            }
            Key::Char('V') if !p.shown().is_empty() => {
                let lines: Vec<String> = p.shown().iter().map(|l| l.text.clone()).collect();
                let (first, whole) = p.drawn.get();
                let at = (first + whole).clamp(1, lines.len()) - 1;
                return (
                    Mode::Select { title: "its output".into(), lines, anchor: at, at, back: Box::new(here) },
                    None,
                );
            }
            Key::Char('Y') => return (here, Some(copy_command(&tasks[at]))),
            Key::Char('s') if tasks[at].running() => {
                return (Mode::StopShell { node, session, task, back: Box::new(here) }, None);
            }
            Key::Char(c @ ('[' | ']')) if tasks.len() > 1 => {
                let to = (at + if c == ']' { 1 } else { tasks.len() - 1 }) % tasks.len();
                return (self.open_shell(node, session, tasks[to].id.clone()), None);
            }
            // First what is looked for, then the page.
            Key::Esc if p.find.is_some() => p.find = None,
            Key::Esc | Key::Left | Key::Char('h' | 'q') | Key::Ctrl('b') => return (list, None),
            _ => {}
        }
        (here, None)
    }
}

fn copy_command(t: &BackgroundTask) -> Action {
    let text = if t.command.is_empty() { t.description.clone() } else { t.command.clone() };
    Action::Copy { text, what: "its command".into() }
}
