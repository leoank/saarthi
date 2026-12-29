//! The menu at a slash in an open session's box (ADR-0119): what its agent takes, asked as somebody begins a prompt with one, and
//! the keys that pick from it. When it is there and in which order is the core's to say.

use std::cell::Cell;

use saarthi_core::commands::{CommandInfo, CommandList, command_begins, command_menu, command_picked, command_typed};

use super::{DraftKey, Key, State};

/// From the slash that begins a prompt until that is taken back or sent.
#[derive(Default)]
pub struct Menu {
    of: DraftKey,
    /// Which asking it is: an answer to an earlier one is not its.
    id: u64,
    asked: bool,
    /// None while it is on its way, and empty where nobody can say.
    list: Option<CommandList>,
    /// The person let it go.
    shut: bool,
    /// What was put in from it: until another key it is not looked for again.
    put: Option<String>,
    at: usize,
    /// The person moved the cursor, so that the one under it is meant.
    moved: bool,
    /// The first that is drawn, and how many are.
    top: Cell<usize>,
    page: Cell<usize>,
}

/// The menu as it is to be drawn.
pub struct Shown<'a> {
    pub hits: Vec<CommandInfo>,
    /// What was typed of the name.
    pub typed: String,
    pub at: usize,
    menu: &'a Menu,
}

impl Shown<'_> {
    /// The one under the cursor.
    pub fn here(&self) -> Option<&CommandInfo> {
        self.hits.get(self.at)
    }

    /// Whether Enter sends what is in the box, as without a menu: the one under the cursor stands there already, or has what
    /// was typed only in the middle of its name, and nobody went to it.
    pub fn sends(&self) -> bool {
        let text = format!("/{}", self.typed);
        self.here().is_none_or(|c| c.name == self.typed || !self.menu.moved && !command_begins(c, &text))
    }

    /// The first of `n` that are drawn, with the cursor among them.
    pub fn top(&self, n: usize) -> usize {
        let least = (self.at + 1).saturating_sub(n);
        let top = self.menu.top.get().clamp(least, self.at.max(least)).min(self.hits.len().saturating_sub(n));
        self.menu.top.set(top);
        self.menu.page.set(n);
        top
    }
}

impl State {
    /// The box of the open session changed under somebody's keys.
    pub(super) fn box_changed(&mut self, of: &DraftKey) {
        let text = self.boxed().text;
        self.menu.take_if(|m| m.of != *of || !text.starts_with('/'));
        match &mut self.menu {
            Some(m) => (m.at, m.moved, m.put) = (0, false, m.put.take().filter(|put| *put == text)),
            None if command_typed(&text).is_some() && self.live.sessions.contains_key(&of.1) => {
                self.menus += 1;
                self.menu = Some(Menu { of: of.clone(), id: self.menus, ..Default::default() });
            }
            None => {}
        }
    }

    /// Whose commands are to be asked for now, once for each slash.
    pub fn commands_to_ask(&mut self) -> Option<(String, u64)> {
        let m = self.menu.as_mut().filter(|m| !m.asked)?;
        m.asked = true;
        Some((m.of.1.clone(), m.id))
    }

    /// The answer. Why there is none is said to nobody: who types a slash there has a prompt, as before.
    pub fn commands_arrived(&mut self, id: u64, got: Result<CommandList, String>) {
        if let Some(m) = self.menu.as_mut().filter(|m| m.id == id) {
            m.list = Some(got.unwrap_or_default());
        }
    }

    /// The menu of the open session's box, if that has a list.
    fn menu_here(&self) -> Option<(&Menu, &CommandList)> {
        let sc = self.screen.as_ref()?;
        let m = self.menu.as_ref().filter(|m| (&m.of.0, &m.of.1) == (&sc.node, &sc.session))?;
        // What one types there now is an answer.
        let asks = sc.open_question.is_some() || self.waiting().iter().any(|p| p.session_id == sc.session);
        let list = m.list.as_ref().filter(|l| !l.commands.is_empty())?;
        (sc.agent.is_none() && !asks).then_some((m, list))
    }

    /// The menu, while it is there. With nothing in it nothing has what was typed in its name.
    pub fn menu(&self) -> Option<Shown<'_>> {
        let (menu, list) = self.menu_here()?;
        let text = self.boxed().text;
        let typed = command_typed(&text).filter(|_| !menu.shut && menu.put.as_ref() != Some(&text))?;
        let hits = command_menu(list.commands.clone(), &text);
        Some(Shown { at: menu.at.min(hits.len().saturating_sub(1)), hits, typed, menu })
    }

    /// What the command in the box takes, until something of it is typed.
    pub fn command_takes(&self) -> Option<String> {
        let (_, list) = self.menu_here()?;
        let text = self.boxed().text;
        let name = text.strip_prefix('/')?.strip_suffix(' ')?;
        list.commands.iter().find(|c| c.name == name).map(|c| c.hint.clone()).filter(|h| !h.is_empty())
    }

    /// A key while the menu is there; whether it was for that.
    pub(super) fn menu_key(&mut self, key: Key) -> bool {
        let Some(shown) = self.menu() else { return false };
        let (at, last) = (shown.at, shown.hits.len().saturating_sub(1));
        let page = shown.menu.page.get().max(1);
        let to = match key {
            Key::Esc => None,
            _ if shown.hits.is_empty() => return false,
            Key::Up => Some(at.saturating_sub(1)),
            Key::Down => Some((at + 1).min(last)),
            Key::PageUp => Some(at.saturating_sub(page)),
            Key::PageDown => Some((at + page).min(last)),
            Key::Enter if shown.sends() => return false,
            Key::Enter | Key::Tab => {
                let text = command_picked(&shown.hits[at]);
                let of = shown.menu.of.clone();
                self.draft(&of).text.clone_from(&text);
                if let Some(m) = &mut self.menu {
                    m.put = Some(text);
                }
                return true;
            }
            _ => return false,
        };
        if let Some(m) = &mut self.menu {
            (m.at, m.moved, m.shut) = (to.unwrap_or(at), true, to.is_none());
        }
        true
    }
}
