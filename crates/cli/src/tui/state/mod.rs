//! What the dashboard shows and where the cursor is: the hub's nodes, live sessions, held
//! requests and Claude accounts, kept current from `Watch`, the session open full screen,
//! and the mode the keyboard is in. No I/O here; keys become [`Action`]s the event loop
//! carries out.

mod action;
mod agents;
mod answer;
mod drafts;
mod filter;
mod form;
mod go_on;
mod history;
mod input;
mod machines;
mod models;
mod project;
mod screen;
mod select;
mod shells;
mod stats;
mod team;
#[cfg(test)]
mod tests;
mod trust;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

/// One question of an AskUserQuestion, as the core reads it (phase item 6).
pub use saarthi_core::Question;
use saarthi_core::lists::SessionsFilter;
use saarthi_core::{Change, FolderInfo, HealthPoint, Live, SessionInfo, Unfollowed};

pub use action::Action;
pub use agents::Row;
use answer::{answer, answered};
pub use drafts::DraftKey;
pub use filter::{FILTER_FIELDS, PICK_ROWS, Pick};
pub use form::{Field, NewForm};
use go_on::GoOn;
pub use go_on::refused;
pub use history::History;
pub use input::Purpose;
use input::input;
pub use models::ModelsOf;
pub use project::Projects;
#[cfg(test)]
pub use screen::SETTLES;
pub use screen::{AccountUsage, Asked, Screen};
use select::select_key;
pub use shells::{running_shells, shells};
pub use stats::{STATS_BY, STATS_RANGE, StatsView};
pub use trust::{Place, TrustView};

/// The app's places, as tabs along the top: the agents (home), the history of ended
/// sessions, the machines and the Claude accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Agents,
    History,
    Machines,
    Accounts,
    Stats,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Agents, Tab::History, Tab::Machines, Tab::Accounts, Tab::Stats];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Agents => "Agents",
            Tab::History => "History",
            Tab::Machines => "Machines",
            Tab::Accounts => "Accounts",
            Tab::Stats => "Stats",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Normal,
    /// Every key, the screen's first (phase PHS-20261214-rk9bm8 item 6), scrolled `scroll`
    /// lines down.
    Help {
        scroll: u16,
    },
    /// A line of text for `purpose`.
    Input {
        purpose: Purpose,
        text: String,
    },
    /// Kill a session, once confirmed.
    ConfirmKill {
        node: String,
        session: String,
    },
    Answer {
        node: String,
        pending: String,
        questions: Vec<Question>,
        at: usize,
        /// On an option, or one past the last: the person's own answer.
        cursor: usize,
        picks: Vec<BTreeSet<usize>>,
        /// What the person typed as their own answer to each question.
        own: Vec<String>,
    },
    New(NewForm),
    /// The list of the open session's agents, `at` under the cursor.
    Agents {
        at: usize,
    },
    /// The model an open session replies with, picked from [`State::session_models`] or typed, and
    /// its thinking effort from the efforts that model takes (item 29, ADR-0093).
    Model {
        node: String,
        session: String,
        at: usize,
        effort: usize,
        typed: String,
    },
    /// The permission mode of an open session, of those that it can be switched to; `sure` once bypass was asked for.
    Permission {
        node: String,
        session: String,
        at: usize,
        sure: bool,
    },
    /// The hub's account an open session runs under, picked from its tokens (ADR-0086).
    Account {
        node: String,
        session: String,
        at: usize,
    },
    /// A folder that is to be trusted, which `State::trust` has.
    Trust,
    /// How the open session goes on after a turn refused at a quota (ADR-0111).
    GoOn(GoOn),
    /// Resume an ended session (phase item 9): under one of `resume_choices`, with a prompt or
    /// idle.
    Resume {
        node: String,
        session: String,
        account: usize,
        prompt: String,
    },
    /// The Agents tab's filter, or with `history` the History tab's, a field of
    /// [`FILTER_FIELDS`] under the cursor; with `pick`, its values listed to pick one from
    /// (item 14). Each change applies at once.
    Filter {
        field: usize,
        history: bool,
        pick: Option<Pick>,
    },
    /// What to file sessions under (ADR-0088): one of [`State::project_rows`], narrowed by what is typed.
    Project {
        sessions: Vec<(String, String)>,
        query: String,
        at: usize,
    },
    /// A machine's default account, picked from `default_choices` (phase item 10).
    DefaultAccount {
        node: String,
        at: usize,
    },
    /// An account's default model, from [`State::account_models`] (ADR-0093).
    AccountModel {
        name: String,
        at: usize,
    },
    /// Delete an ended session from the hub, once confirmed.
    ConfirmDelete {
        node: String,
        session: String,
    },
    /// The open session's background shells, one under the cursor (phase item 17).
    Tasks {
        node: String,
        session: String,
        at: usize,
    },
    /// What a background shell wrote, its end; `back` lines scrolled up from the end.
    Output {
        node: String,
        session: String,
        task: String,
        text: String,
        truncated: bool,
        back: usize,
    },
    /// Lines being selected to copy (item 13): a snapshot of what was in view as plain text,
    /// from `anchor` to the cursor `at`; `back` is where Esc or the copy returns.
    Select {
        title: String,
        lines: Vec<String>,
        anchor: usize,
        at: usize,
        back: Box<Mode>,
    },
}

/// Rows a page key moves.
pub const PAGE_ROWS: usize = 10;

/// Now, in milliseconds since the epoch.
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[derive(Default)]
pub struct State {
    /// The machines, sessions, requests and accounts, as the hub told of them last.
    pub live: Live,
    pub hub: String,
    pub tab: Tab,
    pub row: usize,
    pub waiting: usize,
    pub mode: Option<Mode>,
    /// The last outcome, and whether it was an error, and when it was said.
    pub status: Option<(String, bool)>,
    pub status_ms: i64,
    pub screen: Option<Screen>,
    /// The session an open agent is of, as it was left.
    pub under: Option<Screen>,
    pub history: History,
    pub projects: Projects,
    /// The machine and the account under the cursor on their tabs (phase item 10).
    pub machine_row: usize,
    /// What the Agents tab shows (phase item 11), as the app's Home filters; this client's
    /// own launcher name, as the hub said it, for "by you".
    pub filter: SessionsFilter,
    pub you: String,
    pub account_row: usize,
    /// Each machine's health samples of the last hour, as last fetched.
    pub health: HashMap<String, Vec<HealthPoint>>,
    /// Where the person is, east of UTC in seconds, for the history's days.
    pub offset_s: i32,
    pub stats: StatsView,
    /// Why the accounts could not be read last.
    pub no_accounts: Option<String>,
    /// The Agents tab's preview pane hidden (`v`, phase PHS-20261214-rk9bm8 item 5).
    pub no_preview: bool,
    /// The preview has the keys (Tab, item 12): ↑↓ scroll it; lines scrolled up from its
    /// end, 0 following it; and the furthest it scrolls, as last drawn.
    pub preview_focus: bool,
    pub preview_back: Cell<usize>,
    pub preview_max: Cell<usize>,
    /// Whether the window had room for the preview, as last drawn: none is followed, and Tab
    /// gives it no keys, when it is not shown (pre-review T13).
    pub preview_shown: Cell<bool>,
    /// The previewed session's tokens by the accounts that served it, in and out (item 21).
    pub preview_usage: Option<((String, String), AccountUsage)>,
    /// When a shell's output shown in full was last fetched.
    pub output_fetched_ms: i64,
    /// The shell whose output is being fetched, off the event loop (item 10): its answer opens
    /// or moves the output only while the person still waits for it; one fetch at a time.
    pub output_asked: Option<(String, String, String)>,
    /// When the request under the cursor became another with nobody moving the cursor, or a key came too early after that.
    slipped: Option<Instant>,
    /// The requests of which the last drawing has all in their row.
    pub shown_whole: RefCell<HashSet<String>>,
    /// Background shells' commands shown whole rather than folded (`e`, item 11).
    pub shell_whole: bool,
    /// When `r` asked for everything again, until it came (a spinner on the status line).
    pub reloading_since: Option<i64>,
    /// What the shell under the sheet's cursor wrote, shown in its detail pane (item 28): the
    /// shell, its output's end, when it was fetched, and the shell being fetched now.
    pub sheet_output: Option<((String, String, String), String)>,
    pub sheet_fetched_ms: i64,
    pub sheet_asked: Option<(String, String, String)>,
    /// The shells sheet's detail pane has the keys (→ or l), scrolled this many lines.
    pub sheet_focus: bool,
    pub sheet_scroll: Cell<usize>,
    /// The furthest the keys window scrolls, as last drawn: a scroll is kept within it, so
    /// ↑ answers at once after End or PgDn past the bottom (pre-review T11).
    pub help_max: Cell<u16>,
    /// Where the session stands at the prompt, as the person chose it, and the window as last drawn, by whose size it is
    /// drawn otherwise.
    pub prompt_way: crate::tui::prompt::Way,
    pub window: Cell<(u16, u16)>,
    /// What is typed and not sent (ADR-0089), and the forms of the forks on their way.
    pub drafts: HashMap<DraftKey, saarthi_core::draft::Draft>,
    pub forks: HashMap<DraftKey, NewForm>,
    /// What was picked and written for a request that was answered or denied, until the hub has taken it: by what
    /// [`Action::answers`].
    pub answers: HashMap<String, Mode>,
    /// What folders would run, as their machines last said, and the one that is looked at.
    pub folders: HashMap<Place, FolderInfo>,
    pub trust: Option<TrustView>,
    /// The models that a form or a sheet asked for; nothing yet of those whose answer is on its way.
    pub models: HashMap<ModelsOf, Option<saarthi_core::models::ModelList>>,
    /// The one that a form asked for last.
    pub form_looked: Option<Place>,
    /// Those that ran when their folder was trusted from here, with what they went without.
    pub trusted: HashMap<String, Unfollowed>,
    /// The sheet a prompt was just sent from, until the next key.
    sheet: Option<(DraftKey, Mode)>,
}

impl State {
    pub fn new(hub: &str) -> Self {
        Self { hub: hub.to_string(), mode: Some(Mode::Normal), ..Default::default() }
    }

    pub fn mode(&self) -> &Mode {
        self.mode.as_ref().unwrap_or(&Mode::Normal)
    }

    /// Takes in what the hub tells.
    pub fn apply(&mut self, change: Change) {
        match &change {
            Change::Draft { draft } => return self.apply_draft(draft.clone(), None),
            // An answer screen for a request that went away has nothing to answer.
            Change::PendingClosed { pending_id } if matches!(self.mode(), Mode::Answer { pending, .. } if pending == pending_id) =>
            {
                self.mode = Some(Mode::Normal);
                self.say("answered elsewhere", false);
            }
            Change::Ready => {
                // It is not lost any more.
                self.status.take_if(|(_, error)| *error && !self.live.linked);
                if self.reloading_since.take().is_some() {
                    self.say("reloaded", false);
                }
                // What was typed while the link was down.
                self.drafts.values_mut().for_each(|d| d.linked());
            }
            Change::Away { why } | Change::Over { why } => self.say(why.clone(), true),
            _ => {}
        }
        let was = self.request_here();
        self.live.apply(change);
        self.clamp();
        if self.request_here().is_some_and(|now| Some(now) != was) {
            self.slipped = Some(Instant::now());
        }
    }

    /// The last outcome while it is fresh: six seconds, an error twelve; then the keys show
    /// again in its place.
    pub fn fresh_status(&self, now_ms: i64) -> Option<(&str, bool)> {
        let (text, error) = self.status.as_ref()?;
        let keep = if *error { 12_000 } else { 6_000 };
        (now_ms - self.status_ms < keep).then_some((text.as_str(), *error))
    }

    /// Something asked of the hub is on its way: a reload, a page of history, the numbers.
    pub fn loading(&self) -> bool {
        self.reloading_since.is_some() || self.history.loading || self.stats.loading
    }

    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error));
        self.status_ms = now_ms();
    }

    /// A text pasted whole, into the box that takes what is typed; without one it goes nowhere.
    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
        self.typed_by(|state| {
            for c in text.trim_end_matches('\n').chars().filter(|c| *c == '\n' || !c.is_control()) {
                state.key_inner(Key::Pasted(c));
            }
            None
        });
    }

    /// A key in the current mode; Some when the event loop has work to do.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        let was = (self.tab, self.row);
        let action = self.typed_by(|state| state.key_inner(key));
        // Who went there themself knows what is under the cursor.
        self.slipped.take_if(|_| was != (self.tab, self.row));
        action
    }

    fn typed_by(&mut self, keys: impl FnOnce(&mut Self) -> Option<Action>) -> Option<Action> {
        // What is typed is remembered as typed, for the drafts the hub keeps (item 7).
        let boxed = self.screen.as_ref().map(|sc| (sc.node.clone(), sc.session.clone()));
        let box_before = boxed.map(|k| (self.draft(&k).text.clone(), k));
        self.sheet = None;
        let from = match self.mode() {
            m @ (Mode::New(_) | Mode::Input { .. } | Mode::Resume { .. } | Mode::Answer { .. }) => m.clone(),
            _ => Mode::Normal,
        };
        let form_before = match self.mode() {
            Mode::New(f) if f.fork.is_none() => Some(f.prompt.clone()),
            _ => None,
        };
        let action = match keys(self) {
            // An answer to the question the transcript shows open, not one the hub holds.
            Some(Action::Answer { node, pending, answers }) if pending.is_empty() => {
                let session = self.screen.as_ref().map(|sc| sc.session.clone()).unwrap_or_default();
                Some(Action::AnswerQuestion { node, session, answers })
            }
            a => a,
        };
        let now = now_ms();
        if let Some((before, key)) = box_before
            && self.draft(&key).text != before
        {
            self.draft(&key).typed(now);
        }
        if let (Some(before), Mode::New(f)) = (form_before, self.mode())
            && f.prompt != before
        {
            let text = f.prompt.clone();
            let d = self.draft(&DraftKey::default());
            d.text = text;
            d.typed(now);
        }
        let action = action?;
        if let Some(id) = action.answers() {
            self.answers.insert(id, answered(from, &action));
            return Some(action);
        }
        self.sends(action, from)
    }

    /// A scroll of the keys window kept within what was last drawn; as asked before any
    /// drawing, which then keeps it within the window.
    fn help_within(&self, scroll: u16) -> u16 {
        match self.help_max.get() {
            0 => scroll,
            max => scroll.min(max),
        }
    }

    fn normal(&mut self, key: Key) -> (Mode, Option<Action>) {
        if self.tab == Tab::Agents && self.preview_focus {
            if self.preview_wanted().is_none() {
                self.preview_focus = false;
            } else if let Some(done) = self.preview_key(key) {
                return done;
            }
        }
        // → or l gives the preview the keys, when there is one (item 12; the owner's choice of
        // 2026-12-16, so Tab changes tabs again).
        if self.tab == Tab::Agents
            && matches!(key, Key::Right | Key::Char('l'))
            && !self.preview_focus
            && self.preview_wanted().is_some()
        {
            self.preview_focus = true;
            return (Mode::Normal, None);
        }
        match key {
            Key::Char('q') | Key::Ctrl('c') | Key::Ctrl('q') => return (Mode::Normal, Some(Action::Quit)),
            Key::Char('?') => return (Mode::Help { scroll: 0 }, None),
            Key::Char('r') if self.tab == Tab::Stats => return (Mode::Normal, Some(Action::StatsLoad)),
            Key::Char('r') => return (Mode::Normal, Some(Action::Reload)),
            Key::Char(c @ '1'..='5') => {
                self.tab = Tab::ALL[c as usize - '1' as usize];
                self.preview_focus = false;
                return (Mode::Normal, self.first_history());
            }
            Key::Tab | Key::BackTab => {
                self.preview_focus = false;
                let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                let n = Tab::ALL.len();
                self.tab = Tab::ALL[if key == Key::Tab { (i + 1) % n } else { (i + n - 1) % n }];
                return (Mode::Normal, self.first_history());
            }
            Key::Char('n') => {
                if self.spawnable().is_empty() {
                    self.say("no connected machine allows starting sessions", true);
                    return (Mode::Normal, None);
                }
                let form = self.form(0);
                let node = self.spawnable()[0].clone();
                self.form_looked = None;
                let look = self.look_for(&node, &form);
                return (Mode::New(form), look);
            }
            _ => {}
        }
        match self.tab {
            Tab::History => return self.history_key(key),
            Tab::Machines => return self.machine_key(key),
            Tab::Accounts => return self.account_key(key),
            Tab::Stats => return self.stats_key(key),
            Tab::Agents => {}
        }
        if self.tab != Tab::Agents {
            return (Mode::Normal, None);
        }
        match key {
            Key::Up | Key::Char('k') => {
                self.step(false);
                self.preview_back.set(0);
            }
            Key::Down | Key::Char('j') => {
                self.step(true);
                self.preview_back.set(0);
            }
            Key::Char('f') => return (Mode::Filter { field: 0, history: false, pick: None }, None),
            Key::Char('v') => {
                self.no_preview = !self.no_preview;
                return (Mode::Normal, None);
            }
            _ => {}
        }
        let action = match self.rows().get(self.row).cloned() {
            Some(Row::Waiting(_, id)) => self.request_key(id, key),
            Some(Row::Session(node, session)) => self.session_key(node, session, key),
            _ => (Mode::Normal, None),
        };
        self.clamp();
        action
    }

    fn key_inner(&mut self, key: Key) -> Option<Action> {
        let mode = self.mode.take().unwrap_or(Mode::Normal);
        let (mode, action) = match mode {
            Mode::Normal if self.screen.is_some() => self.screen_key(key),
            Mode::Normal => self.normal(key),
            Mode::Help { scroll } => match key {
                Key::Up | Key::Char('k') => (Mode::Help { scroll: scroll.saturating_sub(1) }, None),
                Key::Down | Key::Char('j') => (Mode::Help { scroll: self.help_within(scroll.saturating_add(1)) }, None),
                Key::PageUp => (Mode::Help { scroll: scroll.saturating_sub(PAGE_ROWS as u16) }, None),
                Key::PageDown | Key::Char(' ') => {
                    (Mode::Help { scroll: self.help_within(scroll.saturating_add(PAGE_ROWS as u16)) }, None)
                }
                Key::Home => (Mode::Help { scroll: 0 }, None),
                Key::End => (Mode::Help { scroll: self.help_within(u16::MAX) }, None),
                Key::Esc | Key::Enter | Key::Char('q' | '?') => (Mode::Normal, None),
                _ => (Mode::Help { scroll }, None),
            },
            Mode::Input { purpose, text } => input(purpose, text, key),
            Mode::ConfirmKill { node, session } => match key {
                Key::Char('y') => (Mode::Normal, Some(Action::Kill { node, session })),
                _ => (Mode::Normal, None),
            },
            Mode::Answer { node, pending, questions, at, cursor, picks, own } => {
                answer(node, pending, questions, at, cursor, picks, own, key)
            }
            Mode::New(form) => self.new_form(form, key),
            Mode::Agents { at } => self.team_key(at, key),
            Mode::Model { node, session, at, effort, typed } => self.model_key((node, session), at, effort, typed, key),
            Mode::Permission { node, session, at, sure } => self.mode_key((node, session), at, sure, key),
            Mode::Account { node, session, at } => self.account_pick(node, session, at, key),
            Mode::Trust => self.trust_key(key),
            Mode::GoOn(g) => self.go_on_key(g, key),
            Mode::Resume { node, session, account, prompt } => self.resume_key(node, session, account, prompt, key),
            Mode::Filter { field, history, pick: Some(pick) } => self.pick_key(field, history, pick, key),
            Mode::Filter { field, history, pick: None } => self.filter_key(field, history, key),
            Mode::Project { sessions, query, at } => self.project_key(sessions, query, at, key),
            Mode::DefaultAccount { node, at } => self.default_account_key(node, at, key),
            Mode::AccountModel { name, at } => self.account_model_key(name, at, key),
            Mode::ConfirmDelete { node, session } => match key {
                Key::Char('y') => (Mode::Normal, Some(Action::DeleteSession { node, session })),
                _ => (Mode::Normal, None),
            },
            Mode::Tasks { node, session, at } => self.tasks_key(node, session, at, key),
            Mode::Select { title, lines, anchor, at, back } => select_key(title, lines, anchor, at, back, key),
            Mode::Output { node, session, task, text, truncated, back } => {
                self.output_key(node, session, task, text, truncated, back, key)
            }
        };
        self.mode = Some(mode);
        action
    }
}

/// Working, as the core counts it: on a turn, or with shells running in the background.
pub fn at_work(s: &SessionInfo) -> bool {
    saarthi_core::lists::session_working(s)
}

/// The keys the dashboard reads, independent of the terminal library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// A letter of a pasted text: for a text being typed, and no command anywhere.
    Pasted(char),
    Ctrl(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
}
