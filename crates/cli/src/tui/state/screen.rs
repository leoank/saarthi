//! A session open full screen: where the person is in it, its box, and what is switched from there.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use saarthi_core::vocabulary::{MODE_CYCLE, MODES, PermissionMode};
use saarthi_core::{Agent, Caps, Question};

use super::{Key, Mode, PAGE_ROWS, State, action::Action, answer::answer, input::typed};

/// A session's tokens by the accounts that served it: the account, tokens in (the cache
/// included) and out.
pub type AccountUsage = Vec<(String, u64, u64)>;

/// A session open full screen (ADR-0083): its conversation comes from the core's view,
/// which the event loop holds; this is where the person is in it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Screen {
    pub node: String,
    pub session: String,
    /// How many rows the view had at its last change.
    pub rows: usize,
    /// The row the cursor is on.
    pub cursor: usize,
    /// At the end, following what arrives.
    pub follow: bool,
    /// Rows shown whole, by key: a tool's output and detail, thinking, a compaction's summary.
    pub expanded: HashSet<String>,
    /// Where the drawing starts: a row and a line within it, so a row taller than the window
    /// scrolls line by line. The drawing keeps them, moving them to keep the cursor in sight.
    pub top_row: Cell<usize>,
    pub top_line: Cell<usize>,
    /// Lines to scroll at the next drawing, through the row under the cursor.
    pub scroll: Cell<isize>,
    /// Whether the cursor's row goes on above the window's top, or below its bottom, as last
    /// drawn: then ↑ or ↓ scroll through it before moving to the next row.
    pub above: Cell<bool>,
    pub below: Cell<bool>,
    /// A question Claude asked that its transcript shows unanswered (item 26), whether or not
    /// the hub holds its hook: shown in the box, and answered from here for a session under
    /// `saarthi run` by typing into Claude Code's dialog (item 27).
    pub open_question: Option<Vec<Question>>,
    /// What the person asked for in its last turn, if that was stopped.
    pub prompt: Option<String>,
    /// In a request's box: 0 allow (or answer), 1 deny.
    pub choice: usize,
    /// How far what is to be allowed was read. The drawing keeps it.
    pub asked: RefCell<Asked>,
    /// What the session's stream last said: the model and effort it replies with, how full
    /// its context is (used, window), what it has cost, and the prompts the node holds for it.
    pub model: Option<(String, String)>,
    pub context: Option<(u64, u64)>,
    pub cost: f64,
    pub queued: Vec<(String, String)>,
    /// The session's agents, and of those the one whose conversation this is, when it is not the session's.
    pub agents: Vec<Agent>,
    pub agent: Option<String>,
}

/// Of a request that waits to be allowed: which it is, its first line in the box, how many the box has, whether that page was
/// drawn, and since when its end was in there, or a key came too early after that.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Asked {
    pub id: String,
    pub top: usize,
    pub page: usize,
    pub drawn: bool,
    pub seen: Option<Instant>,
}

/// So long after its end came into view a call is not allowed yet, as in the app: the key may have been meant for the page before.
pub const SETTLES: Duration = Duration::from_millis(400);

impl Asked {
    /// Goes on by a page, once what is there was drawn: keys that were typed ahead pass nothing by unseen.
    pub(super) fn go_on(&mut self) {
        if std::mem::take(&mut self.drawn) {
            self.top += self.page.max(2) - 1;
        }
    }

    /// Whether a yes counts now. One that comes too early begins the wait anew, so that a key held down never allows.
    pub(super) fn may_allow(&mut self) -> bool {
        let settled = self.seen.is_some_and(|at| at.elapsed() >= SETTLES);
        if !settled {
            self.seen = Some(Instant::now());
        }
        settled
    }
}

impl State {
    /// Whether something can be done with a session from here (`Session.caps`). One that is not among the
    /// live ones is asked for all the same, and its node says.
    pub fn can(&self, session: &str, what: impl Fn(&Caps) -> bool) -> bool {
        let s = self.live.sessions.get(session);
        s.is_none_or(|s| what(&s.caps))
    }

    pub(super) fn interrupt(&mut self, node: String, session: String) -> Option<Action> {
        if self.can(&session, |c| c.interrupt) {
            return Some(Action::Interrupt { node, session });
        }
        self.say("it can only be interrupted at its terminal", true);
        None
    }

    /// Opens the session's screen at its end, following what arrives.
    pub fn open(&mut self, node: &str, session: &str, rows: usize) {
        // What stands in its box from before brings none by itself.
        self.menu = None;
        self.screen = Some(Screen {
            node: node.into(),
            session: session.into(),
            rows,
            cursor: rows.saturating_sub(1),
            follow: true,
            ..Default::default()
        });
    }

    /// The open session's view changed to `rows` rows; `older` more came in above.
    pub fn rows_changed(&mut self, rows: usize, older: usize) {
        if let Some(sc) = &mut self.screen {
            sc.rows = rows;
            if sc.follow {
                sc.cursor = rows.saturating_sub(1);
            } else {
                // Older rows above keep the cursor on the row it was on.
                sc.cursor = (sc.cursor + older).min(rows.saturating_sub(1));
                sc.top_row.set(sc.top_row.get() + older);
            }
        }
    }

    /// Puts the cursor on `row` of the open session.
    pub fn jump(&mut self, row: usize) {
        if let Some(sc) = &mut self.screen {
            sc.cursor = row.min(sc.rows.saturating_sub(1));
            sc.follow = sc.cursor + 1 >= sc.rows;
        }
    }

    /// Keys in an open session, as in Claude Code: what is typed goes into the prompt box,
    /// Enter sends it (or, with the box empty, folds or opens the row under the cursor), the
    /// arrows move and scroll, and the rest are control keys. While a request of the session
    /// waits, the box asks it instead: ↑↓ or 1 and 2 choose, Enter decides.
    pub(super) fn screen_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        if let Some(done) = self.agent_key(key) {
            return done;
        }
        if self.menu_key(key) {
            return (Mode::Normal, None);
        }
        let Some(sc) = self.screen.as_ref() else {
            return (Mode::Normal, None);
        };
        let (node, session, own) = (sc.node.clone(), sc.session.clone(), sc.agent.is_none());
        let asked = self.waiting().iter().find(|p| own && p.session_id == session);
        let question = asked.is_some_and(|p| p.question);
        let asked = asked.map(|p| p.id.clone());
        if let Some(id) = asked.clone()
            && question
            && !matches!(key, Key::Esc | Key::Ctrl(_) | Key::PageUp | Key::PageDown | Key::Home | Key::End)
        {
            // What was answered and not taken is looked at first.
            if matches!(self.answers.get(&id), Some(Mode::Answer { .. })) {
                return (self.answers.remove(&id).unwrap_or(Mode::Normal), None);
            }
            // The question in the box, as Claude Code asks it: the key goes to its answer.
            self.waiting = self.waiting().iter().position(|p| p.id == id).unwrap_or(0);
            let (mode, _) = self.waiting_key(Key::Enter);
            return match mode {
                Mode::Answer { node, pending, questions, at, cursor, picks, own } => {
                    answer(node, pending, questions, at, cursor, picks, own, key)
                }
                other => (other, None),
            };
        }
        // A question the transcript shows open and the hub does not hold (item 26): the key
        // goes to its answer too, typed into the terminal's dialog (item 27); a session not
        // under saarthi run is answered at its terminal.
        let open = self.screen.as_ref().and_then(|sc| sc.open_question.clone());
        if asked.is_none()
            && let Some(questions) = open
            && !matches!(key, Key::Esc | Key::Ctrl(_) | Key::PageUp | Key::PageDown | Key::Home | Key::End)
        {
            if !self.can(&session, |c| c.dialogs) {
                self.say(
                    "its question waits at its terminal: only a session under saarthi run is answered from here",
                    true,
                );
                return (Mode::Normal, None);
            }
            let n = questions.len();
            return answer(node, String::new(), questions, 0, 0, vec![BTreeSet::new(); n], vec![String::new(); n], key);
        }
        if let Some(id) = &asked
            && matches!(key, Key::PageUp | Key::PageDown)
        {
            // The drawing stops it at the end.
            let read = &mut *self.screen.as_ref().unwrap().asked.borrow_mut();
            if read.id == *id && (key == Key::PageDown && read.seen.is_none() || read.top > 0) {
                match key {
                    Key::PageDown => read.go_on(),
                    _ => read.top = read.top.saturating_sub(read.page.max(2) - 1),
                }
                return (Mode::Normal, None);
            }
        }
        if let Some(id) = asked
            && matches!(key, Key::Up | Key::Down | Key::Enter | Key::Char('1' | '2' | 'y' | 'n'))
        {
            let sc = self.screen.as_mut().unwrap();
            // What has not been in view is not allowed: the key goes on to it.
            let yes = matches!(key, Key::Char('1' | 'y')) || key == Key::Enter && sc.choice.min(1) == 0;
            let read = sc.asked.get_mut();
            if yes && (read.id != id || read.seen.is_none()) {
                if read.id == id {
                    read.go_on();
                }
                return (Mode::Normal, None);
            }
            if yes && !read.may_allow() {
                return (Mode::Normal, None);
            }
            let choice = match key {
                Key::Up | Key::Down => {
                    sc.choice = 1 - sc.choice.min(1);
                    return (Mode::Normal, None);
                }
                Key::Char('1' | 'y') => 0,
                Key::Char('2' | 'n') => 1,
                _ => sc.choice.min(1),
            };
            sc.choice = 0;
            self.waiting = self.waiting().iter().position(|p| p.id == id).unwrap_or(0);
            return self.waiting_key(if choice == 0 { Key::Enter } else { Key::Char('d') });
        }
        let suggestion = self.live.sessions.get(&session).map(|s| s.prompt_suggestion.clone()).unwrap_or_default();
        let live = self.live.sessions.contains_key(&session);
        let models = self.can(&session, |c| c.models);
        let fixed = !models && self.session_modes(&session).is_empty();
        let sc = self.screen.as_mut().unwrap();
        // The prompt being typed, in the box at the bottom (as in Claude Code).
        let draft = &mut self.drafts.entry((node.clone(), session.clone())).or_default().text;
        let last = sc.rows.saturating_sub(1);
        let action = match key {
            Key::Ctrl('q') => Some(Action::Quit),
            // Back to the dashboard, what is typed kept as the session's draft; Ctrl-L clears it.
            Key::Esc => Some(Action::Close),
            Key::Ctrl('l') => {
                draft.clear();
                None
            }
            // The keys, as Claude Code shows them, when the box is empty.
            Key::Char('?') if draft.is_empty() => return (Mode::Help { scroll: 0 }, None),
            Key::Ctrl('c') => return (Mode::Normal, self.interrupt(node, session)),
            Key::Ctrl('x') => return (Mode::ConfirmKill { node, session }, None),
            Key::Ctrl('o') if fixed => {
                self.say("its model and its mode can only be changed at its terminal", true);
                return (Mode::Normal, None);
            }
            Key::Ctrl('o') => return (self.reply_with(node, session, !models), None),
            // The prompt in $EDITOR (item 7).
            Key::Ctrl('e') => Some(Action::EditDraft),
            // Letters go into the box, so copying takes Ctrl (item 13).
            Key::Ctrl('y') => Some(Action::CopyRow { row: sc.cursor }),
            Key::Ctrl('v') => Some(Action::ViewRow { row: sc.cursor }),
            // Onto a machine, this or another (ADR-0087).
            Key::Ctrl('f') => {
                let cwd = self.live.sessions.get(&session).map(|s| s.cwd.clone()).unwrap_or_default();
                return (self.open_fork(node, session, cwd), None);
            }
            // Another of the hub's accounts, from its next API request (ADR-0086).
            Key::Ctrl('t') => return self.account_mode(node, session),
            // After a turn that was refused at a quota (ADR-0111).
            Key::Ctrl('r') => return (self.go_on(), None),
            Key::Ctrl('s') => return self.trust_of(node, &session),
            Key::Ctrl('g') => return (self.ask_project(vec![(node, session)]), None),
            Key::Ctrl('a') if sc.agents.is_empty() => {
                self.say("it started no agents", false);
                return (Mode::Normal, None);
            }
            Key::Ctrl('a') => return (Mode::Agents { at: 0 }, None),
            // Its background shells, as Claude Code lists them.
            Key::Ctrl('b') => {
                if self.tasks(&session).is_empty() {
                    self.say("it runs no shells in the background", false);
                    return (Mode::Normal, None);
                }
                return (Mode::Tasks { node, session, at: 0 }, None);
            }
            Key::Ctrl('u') | Key::Ctrl('k') => match sc.queued.first() {
                Some((id, _)) => Some(Action::Unqueue { node, session, id: id.clone(), send: key == Key::Ctrl('u') }),
                None => {
                    self.say("nothing is queued", false);
                    None
                }
            },
            // As in Claude Code: the next permission mode in its cycle.
            Key::BackTab => {
                let s = self.live.sessions.get(&session);
                let now = s.map(|s| s.permission_mode.clone()).unwrap_or_default();
                let caps = s.map(|s| s.caps.clone()).unwrap_or_default();
                let cycle: Vec<&str> = MODE_CYCLE.into_iter().filter(|m| caps.modes.iter().any(|c| c == m)).collect();
                match cycle.iter().position(|m| *m == now) {
                    _ if cycle.is_empty() => {
                        self.say("its mode can only be changed at its terminal", true);
                        None
                    }
                    Some(i) => {
                        let mode = cycle[(i + 1) % cycle.len()].into();
                        Some(Action::SetPermissionMode { node, session, mode })
                    }
                    None if now.is_empty() => {
                        self.say("its mode is not known yet: the node learns it at its next prompt", false);
                        None
                    }
                    // Out of the cycle, as in bypass.
                    None => return (self.reply_with(node, session, true), None),
                }
            }
            Key::Ctrl('p') => Some(Action::JumpPrompt { forward: false }),
            Key::Ctrl('n') => Some(Action::JumpPrompt { forward: true }),
            Key::Backspace | Key::Char(_) | Key::Pasted(_) | Key::Ctrl('j') => {
                typed(draft, key, true);
                None
            }
            Key::Ctrl('w') => {
                let keep = draft.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1);
                draft.truncate(keep);
                None
            }
            // An ended session goes on where it stopped, with the prompt (phase item 9).
            Key::Enter if !draft.trim().is_empty() && !live => {
                let prompt = draft.trim().to_string();
                sc.follow = true;
                sc.cursor = last;
                Some(Action::Resume { node, session, prompt, account: None })
            }
            Key::Enter if !draft.trim().is_empty() => {
                let text = draft.trim().to_string();
                sc.follow = true;
                sc.cursor = last;
                Some(Action::Prompt { node, session, text })
            }
            // As in Claude Code: Tab takes the suggested next prompt into the empty box.
            Key::Tab if draft.is_empty() && !suggestion.is_empty() => {
                *draft = suggestion;
                None
            }
            Key::Enter | Key::Tab => Some(Action::Activate { row: sc.cursor }),
            Key::Up => {
                if sc.above.get() {
                    sc.follow = false;
                    sc.scroll.set(sc.scroll.get() - 1);
                    None
                } else if sc.cursor == 0 {
                    Some(Action::Older)
                } else {
                    sc.cursor -= 1;
                    sc.follow = false;
                    None
                }
            }
            Key::Down => {
                if sc.below.get() {
                    sc.scroll.set(sc.scroll.get() + 1);
                } else if sc.cursor < last {
                    sc.cursor += 1;
                } else {
                    sc.follow = true;
                }
                None
            }
            Key::PageUp => {
                sc.cursor = sc.cursor.saturating_sub(PAGE_ROWS);
                sc.follow = false;
                (sc.cursor == 0).then_some(Action::Older)
            }
            Key::PageDown => {
                sc.cursor = (sc.cursor + PAGE_ROWS).min(last);
                sc.follow = sc.cursor == last;
                None
            }
            Key::Home => {
                sc.cursor = 0;
                sc.follow = false;
                Some(Action::Older)
            }
            Key::End => {
                sc.cursor = last;
                sc.follow = true;
                None
            }
            _ => None,
        };
        (Mode::Normal, action)
    }

    /// The modes that a session can be switched to, in the order they are offered.
    pub fn session_modes(&self, session: &str) -> Vec<&'static PermissionMode> {
        let can = self.live.sessions.get(session).map(|s| s.caps.modes.as_slice()).unwrap_or_default();
        MODES.iter().filter(|m| can.iter().any(|c| c == m.value)).collect()
    }

    /// The sheet of what it replies with and of what it may do unasked, the cursor at the first, or `at_modes`.
    fn reply_with(&self, node: String, session: String, at_modes: bool) -> Mode {
        let (at, effort) = self.model_now(&session);
        let now = self.live.sessions.get(&session).map(|s| s.permission_mode.as_str());
        let mode = self.session_modes(&session).iter().position(|m| Some(m.value) == now).unwrap_or(0);
        let modes = at_modes.then_some((mode, false));
        Mode::Model { node, session, at, effort, typed: String::new(), modes }
    }

    /// A key at the modes in that sheet: all of them, with the one that Shift+Tab leaves out. One in which nothing is asked any
    /// more is asked for once itself.
    pub(super) fn mode_key(
        &mut self,
        (node, session): (String, String),
        (model, effort, typed): (usize, usize, String),
        (at, sure): (usize, bool),
        key: Key,
    ) -> (Mode, Option<Action>) {
        let modes = self.session_modes(&session);
        let models = self.can(&session, |c| c.models);
        let last = modes.len().saturating_sub(1);
        let to = |modes| {
            let (node, session, typed) = (node.clone(), session.clone(), typed.clone());
            (Mode::Model { node, session, at: model, effort, typed, modes }, None)
        };
        let set = |m: &PermissionMode| {
            let (node, session) = (node.clone(), session.clone());
            (Mode::Normal, Some(Action::SetPermissionMode { node, session, mode: m.value.into() }))
        };
        match (key, modes.get(at)) {
            (Key::Char('y'), Some(m)) if sure => set(m),
            _ if sure => to(Some((at, false))),
            (Key::Up | Key::Char('k'), _) if at == 0 && models => to(None),
            (Key::Up | Key::Char('k'), _) => to(Some((at.saturating_sub(1), false))),
            (Key::Down | Key::Char('j'), _) => to(Some(((at + 1).min(last), false))),
            (Key::Enter, Some(m)) if m.value == "bypassPermissions" => to(Some((at, true))),
            (Key::Enter, Some(m)) => set(m),
            (Key::Esc, _) => (Mode::Normal, None),
            _ => to(Some((at, false))),
        }
    }

    /// The hub's accounts to move a running session to (ADR-0086), the one it runs under on
    /// the cursor; or why it cannot be moved. Ctrl-T in an open session, `t` on the Agents tab.
    pub(super) fn account_mode(&mut self, node: String, session: String) -> (Mode, Option<Action>) {
        let now = self.live.sessions.get(&session).map(|s| s.claude_token.clone());
        match now {
            None => {
                self.say("it has ended: resume it under another account", false);
                (Mode::Normal, None)
            }
            Some(now) if now.is_empty() => {
                self.say(
                    "it runs under the machine's own login, which cannot be switched: resume it under an account",
                    true,
                );
                (Mode::Normal, None)
            }
            Some(_) if self.live.accounts.is_empty() => {
                self.say(self.no_accounts.clone().unwrap_or("the hub holds no accounts".into()), true);
                (Mode::Normal, None)
            }
            Some(now) => {
                let at = self.live.accounts.iter().position(|t| t.name == now).unwrap_or(0);
                (Mode::Account { node, session, at }, None)
            }
        }
    }

    /// A key in the picker of the account to move a session to.
    pub(super) fn account_pick(
        &mut self,
        node: String,
        session: String,
        at: usize,
        key: Key,
    ) -> (Mode, Option<Action>) {
        match key {
            Key::Up | Key::Char('k') => (Mode::Account { node, session, at: at.saturating_sub(1) }, None),
            Key::Down | Key::Char('j') => {
                (Mode::Account { node, session, at: (at + 1).min(self.live.accounts.len().saturating_sub(1)) }, None)
            }
            Key::Enter => match self.live.accounts.get(at) {
                Some(t) => (Mode::Normal, Some(Action::SwitchAccount { node, session, account: t.name.clone() })),
                None => (Mode::Normal, None),
            },
            _ => (Mode::Normal, None),
        }
    }
}
