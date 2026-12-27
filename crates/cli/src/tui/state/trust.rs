//! The folder of a session, or of one to be started: what it would run by its own settings, and to trust it (ADR-0114).

use std::cell::{Cell, RefCell};

use saarthi_core::folders::{MAY_NOT_TRUST, folder_says};
use saarthi_core::{FolderInfo, FolderTrust, NodeInfo};

use super::{Action, Key, Mode, NewForm, State, screen::Asked};

/// A directory on a machine, of which its settings are asked for one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Place {
    pub node: String,
    pub cwd: String,
    pub harness: String,
}

#[derive(Default)]
pub struct TrustView {
    pub at: Place,
    /// The profile that it was opened under, where that is a sandbox.
    pub sandbox: String,
    /// What its machine said, or why it did not; none until it has.
    pub looked: Option<Result<FolderInfo, String>>,
    /// It is another than what was to be trusted.
    pub moved: bool,
    /// What is as it was trusted is shown too.
    pub all: bool,
    /// The program that is read, of `FolderInfo::programs`, scrolled so far.
    pub program: Option<usize>,
    pub scroll: Cell<usize>,
    pub choice: usize,
    /// It was asked for to trust it no more.
    pub sure: bool,
    /// How far all of it was in view.
    pub read: RefCell<Asked>,
    /// What it lies over.
    back: Option<Mode>,
}

impl TrustView {
    /// The folder, where it brings anything.
    pub fn folder(&self) -> Option<&FolderInfo> {
        self.looked.as_ref()?.as_ref().ok().filter(|f| !folder_says(f).is_empty())
    }
}

impl State {
    fn may_trust(&self, node: &str) -> bool {
        self.live.nodes.get(node).is_some_and(|n| n.may_trust)
    }

    /// Opens the folder of a session, which has one to be shown.
    pub(super) fn trust_of(&mut self, node: String, session: &str) -> (Mode, Option<Action>) {
        let Some(s) = self.live.sessions.get(session).cloned() else { return (Mode::Normal, None) };
        let boxed = self
            .live
            .nodes
            .get(&node)
            .into_iter()
            .flat_map(|n| &n.profiles)
            .any(|p| p.sandboxed && p.name == s.profile);
        let sandbox = if boxed { s.profile } else { String::new() };
        self.trust_at(Place { node, cwd: s.cwd, harness: s.harness }, sandbox, Mode::Normal)
    }

    fn trust_at(&mut self, at: Place, sandbox: String, back: Mode) -> (Mode, Option<Action>) {
        if !self.may_trust(&at.node) {
            let looked = Some(Err(MAY_NOT_TRUST.into()));
            self.trust = Some(TrustView { at, looked, back: Some(back), ..Default::default() });
            return (Mode::Trust, None);
        }
        self.trust = Some(TrustView { at: at.clone(), sandbox, back: Some(back), ..Default::default() });
        (Mode::Trust, Some(Action::LookAtFolder { at }))
    }

    fn form_place(&self, node: &NodeInfo, f: &NewForm) -> Place {
        let harness = self.form_agent(node, f).map(|h| h.name.clone()).unwrap_or_default();
        Place { node: node.id.clone(), cwd: f.cwd.trim().into(), harness }
    }

    pub(super) fn trust_of_form(&mut self, node: &NodeInfo, f: NewForm) -> (Mode, Option<Action>) {
        let (at, profile) = (self.form_place(node, &f), self.form_profile(node, &f).0);
        let boxed = node.profiles.iter().any(|p| p.sandboxed && p.name == profile);
        self.trust_at(at, if boxed { profile } else { String::new() }, Mode::New(f))
    }

    /// How the folder of a form stands, and whether it has changed since it was trusted; nothing until its machine has said.
    pub fn form_folder(&self, node: &NodeInfo, f: &NewForm) -> Option<(String, bool)> {
        let folder = self.folders.get(&self.form_place(node, f))?;
        let says = folder_says(folder);
        (!says.is_empty()).then_some((says, folder.trust == FolderTrust::Changed))
    }

    /// Asks for the folder that a form names, once for each.
    pub(super) fn look_for(&mut self, node: &NodeInfo, f: &NewForm) -> Option<Action> {
        let at = self.form_place(node, f);
        if !node.may_trust || at.cwd.is_empty() || self.form_looked.as_ref() == Some(&at) {
            return None;
        }
        self.form_looked = Some(at.clone());
        Some(Action::LookAtFolder { at })
    }

    /// A machine said what a folder there would run; `gave` when it was asked to trust it, or no more.
    pub fn folder_arrived(&mut self, at: Place, got: Result<(FolderInfo, bool), String>, gave: Option<bool>) {
        if let Ok((f, _)) = &got {
            self.folders.insert(at.clone(), f.clone());
        }
        let moved = matches!(got, Ok((_, true)));
        if let (Some(gave), Ok((f, false))) = (gave, &got) {
            // Those that run go on as they began, and say so.
            for s in self.live.sessions.values().filter(|s| s.node_id == at.node) {
                match &s.unfollowed {
                    Some(u) if gave && u.folder == f.folder => drop(self.trusted.insert(s.id.clone(), u.clone())),
                    _ => drop(self.trusted.remove(&s.id)),
                }
            }
            if matches!(self.mode(), Mode::Trust) {
                self.mode = self.trust.take().and_then(|v| v.back);
            }
            return self.say(
                if gave { "trusted, from the next start" } else { "trusted no more, from the next start" },
                false,
            );
        }
        let failed = got.as_ref().err().filter(|_| gave.is_some()).cloned();
        if let Some(v) = self.trust.as_mut().filter(|v| v.at == at) {
            // Why it was not trusted is said, over what is there to be looked at still.
            if failed.is_none() {
                (v.looked, v.moved) = (Some(got.map(|(f, _)| f)), moved);
                (v.choice, v.sure, v.all, v.program) = (0, false, false, None);
            }
        }
        if let Some(why) = failed {
            self.say(why, true);
        }
    }

    /// Whether a session goes without its folder's settings and was trusted since it began.
    pub fn is_trusted(&self, session: &str) -> bool {
        let now = self.live.sessions.get(session).and_then(|s| s.unfollowed.as_ref());
        now.is_some() && self.trusted.get(session) == now
    }

    pub(super) fn trust_key(&mut self, key: Key) -> (Mode, Option<Action>) {
        let Some(mut v) = self.trust.take() else { return (Mode::Normal, None) };
        let leave = |v: TrustView| (v.back.unwrap_or(Mode::Normal), None);
        let Some(f) = v.folder().cloned() else {
            if matches!(key, Key::Esc | Key::Enter | Key::Char('q')) {
                return leave(v);
            }
            self.trust = Some(v);
            return (Mode::Trust, None);
        };
        if v.program.is_some() {
            let at = v.scroll.get();
            match key {
                Key::Down | Key::Char('j') => v.scroll.set(at + 1),
                Key::Up | Key::Char('k') => v.scroll.set(at.saturating_sub(1)),
                Key::PageDown | Key::Char(' ') => v.scroll.set(at + super::PAGE_ROWS),
                Key::PageUp => v.scroll.set(at.saturating_sub(super::PAGE_ROWS)),
                Key::Char('r') => {
                    v.program = v.program.map(|n| (n + 1) % f.programs.len().max(1));
                    v.scroll.set(0);
                }
                Key::Esc | Key::Char('q') | Key::Left => v.program = None,
                _ => {}
            }
            self.trust = Some(v);
            return (Mode::Trust, None);
        }
        let given = f.trust == FolderTrust::Given;
        let yes = matches!(key, Key::Char('2')) || key == Key::Enter && v.choice == 1;
        let no = matches!(key, Key::Esc | Key::Char('1' | 'q')) || key == Key::Enter && v.choice == 0;
        match key {
            _ if no => return leave(v),
            _ if yes && given && !v.sure => (v.sure, v.choice) = (true, 1),
            _ if yes && given => {
                let at = v.at.clone();
                self.trust = Some(v);
                return (Mode::Trust, Some(Action::TrustFolder { at, seen: String::new() }));
            }
            // What has not been in view is not trusted: the key goes on to it.
            _ if yes && v.read.get_mut().seen.is_none() => v.read.get_mut().go_on(),
            _ if yes => {
                if v.read.get_mut().may_allow() {
                    let at = v.at.clone();
                    self.trust = Some(v);
                    return (Mode::Trust, Some(Action::TrustFolder { at, seen: f.seen }));
                }
            }
            Key::Up | Key::Down | Key::Tab | Key::BackTab => (v.choice, v.sure) = (1 - v.choice, false),
            Key::PageDown | Key::Char(' ') if v.read.get_mut().seen.is_none() => v.read.get_mut().go_on(),
            Key::PageDown | Key::Char(' ') => v.read.get_mut().top += super::PAGE_ROWS,
            Key::PageUp => {
                let read = v.read.get_mut();
                read.top = read.top.saturating_sub(read.page.max(2) - 1);
            }
            Key::Char('o') => v.all = true,
            Key::Char('r') if !f.programs.is_empty() => {
                // Of a folder that has changed, the one that did.
                v.program = Some(f.programs.iter().position(|p| p.changed).unwrap_or(0));
                v.scroll.set(0);
            }
            _ => {}
        }
        self.trust = Some(v);
        (Mode::Trust, None)
    }
}
