//! Which models there are to pick from: asked anew as a form or a sheet opens, of whom it is for, so that no agent is offered
//! another's (the owner of 0.31.1: the sheet was wrong).

use saarthi_core::models::{ModelChoice, ModelList, model_choices};
use saarthi_core::{NodeInfo, runs_under};

use super::{Key, Mode, NewForm, State, action::Action, input::typed};

/// Whose models are asked for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ModelsOf {
    /// Those for a start: under what is usual there when no account is named, and under the machine's own login when it is empty.
    Start {
        node: String,
        harness: String,
        account: Option<String>,
    },
    Session {
        id: String,
        harness: String,
    },
}

impl ModelsOf {
    fn harness(&self) -> &str {
        match self {
            Self::Start { harness, .. } | Self::Session { harness, .. } => harness,
        }
    }

    /// Where nobody could say: Claude Code's aliases go everywhere, and any agent has a default.
    fn without(&self, why: String) -> ModelList {
        let mut choices = model_choices(Vec::new());
        if !matches!(self.harness(), "" | "claude-code") {
            choices.truncate(1);
            (choices[0].detail, choices[0].efforts) = ("its own".into(), Vec::new());
        }
        ModelList { choices, unlisted: why, ..Default::default() }
    }
}

impl State {
    fn models_of_form(&self, node: &NodeInfo, f: &NewForm) -> ModelsOf {
        let harness = self.form_agent(node, f).map(|h| h.name.clone()).unwrap_or_default();
        let picked = self.form_accounts(node, f).get(f.account).and_then(|a| a.1.clone());
        // A fork goes on under its session's.
        let its = f.fork.as_ref().and_then(|of| self.live.sessions.get(&of.session)).map(|s| s.claude_token.clone());
        ModelsOf::Start { node: node.id.clone(), harness, account: picked.or(its) }
    }

    fn models_of_session(&self, session: &str) -> ModelsOf {
        let harness = self.live.sessions.get(session).map(|s| s.harness.clone()).unwrap_or_default();
        ModelsOf::Session { id: session.into(), harness }
    }

    /// The list to ask for now, once each time that a form or a sheet with models in it is open.
    pub fn models_to_ask(&mut self) -> Option<ModelsOf> {
        let of = match self.mode() {
            Mode::New(f) => self.spawnable().get(f.node).map(|n| self.models_of_form(n, f))?,
            Mode::Model { session, .. } if self.can(session, |c| c.models) => self.models_of_session(session),
            Mode::Model { .. } => return None,
            // Over the form, which is there again after it.
            Mode::Trust => return None,
            _ => {
                self.models.clear();
                return None;
            }
        };
        match self.models.entry(of.clone()) {
            std::collections::hash_map::Entry::Occupied(_) => None,
            e => {
                e.or_insert(None);
                Some(of)
            }
        }
    }

    pub fn models_arrived(&mut self, of: ModelsOf, got: Result<ModelList, String>) {
        // The form or the sheet that asked is closed.
        let Some(there) = self.models.get_mut(&of) else { return };
        *there = Some(got.unwrap_or_else(|why| of.without(why)));
        let Some(Mode::Model { node, session, typed, modes, .. }) = self.mode.clone() else { return };
        if of == self.models_of_session(&session) {
            let (at, effort) = self.model_now(&session);
            self.mode = Some(Mode::Model { node, session, at, effort, typed, modes });
        }
    }

    /// The models of a form; nothing until they are known.
    pub fn form_models(&self, node: &NodeInfo, f: &NewForm) -> Option<&ModelList> {
        self.models.get(&self.models_of_form(node, f))?.as_ref()
    }

    /// What an open session can be switched to, and why that is not all. Without the default, which one that runs cannot be
    /// sent back to.
    pub fn session_models(&self, session: &str) -> Option<(&[ModelChoice], &str)> {
        let list = self.models.get(&self.models_of_session(session))?.as_ref()?;
        Some((list.choices.get(1..).unwrap_or_default(), &list.unlisted))
    }

    /// An account's own, for the one that its sessions start on.
    pub fn account_models(&self, account: &str) -> Vec<ModelChoice> {
        let list = self.live.models.get(account).cloned().unwrap_or_default();
        if self.live.accounts.iter().find(|a| a.name == account).is_none_or(|a| runs_under(a, "")) {
            return model_choices(list);
        }
        let of = ModelsOf::Session { id: String::new(), harness: "pi".into() };
        let mut out = of.without(String::new()).choices;
        out.extend(list.into_iter().map(|m| ModelChoice {
            label: if m.display_name.is_empty() { m.id.clone() } else { m.display_name },
            detail: m.id.clone(),
            value: m.id,
            efforts: m.efforts,
        }));
        out
    }

    /// Where the sheet begins: at the model that the session replies with ("Opus 5.6"), else its line's alias; and at its
    /// effort, else Claude Code's default, medium.
    pub(super) fn model_now(&self, session: &str) -> (usize, usize) {
        let choices = self.session_models(session).map(|m| m.0).unwrap_or_default();
        let now = self.screen.as_ref().and_then(|sc| sc.model.clone()).unwrap_or_default();
        let is = |c: &ModelChoice| !now.0.is_empty() && (c.label == now.0 || c.value == now.0);
        let line = |c: &ModelChoice| !now.0.is_empty() && now.0.to_lowercase().starts_with(&c.value);
        let at = choices.iter().position(is).or_else(|| choices.iter().position(line)).unwrap_or(0);
        let efforts = choices.get(at).map(|c| c.efforts.clone()).unwrap_or_default();
        let effort = |e: &str| efforts.iter().position(|x| x == e);
        (at, effort(&now.1).or_else(|| effort("medium")).unwrap_or(0))
    }

    /// A key in an open session's sheet of models. Where they are not all listed, a line under them takes a name.
    pub(super) fn model_key(
        &mut self,
        (node, session): (String, String),
        at: usize,
        effort: usize,
        mut name: String,
        key: Key,
    ) -> (Mode, Option<Action>) {
        let (choices, unlisted) = self.session_models(&session).unwrap_or_default();
        let named = at >= choices.len() && !unlisted.is_empty();
        let last = (choices.len() + !unlisted.is_empty() as usize).saturating_sub(1);
        let efforts = |at: usize| choices.get(at).map_or(0, |c| c.efforts.len());
        // Under the last of them are the modes.
        let under = at >= last && !self.session_modes(&session).is_empty();
        let to_modes = |typed: String| {
            let (node, session) = (node.clone(), session.clone());
            (Mode::Model { node, session, at, effort, typed, modes: Some((0, false)) }, None)
        };
        let go = |at: usize, effort: usize, typed: String| {
            let effort = effort.min(efforts(at).saturating_sub(1));
            (Mode::Model { node: node.clone(), session: session.clone(), at, effort, typed, modes: None }, None)
        };
        match key {
            Key::Esc => (Mode::Normal, None),
            Key::Up => go(at.saturating_sub(1), effort, name),
            Key::Down if under => to_modes(name),
            Key::Down => go((at + 1).min(last), effort, name),
            Key::Enter => {
                let (model, effort) = match choices.get(at) {
                    Some(c) => (c.value.clone(), c.efforts.get(effort).cloned().unwrap_or_default()),
                    None => (name.trim().to_string(), String::new()),
                };
                match model.is_empty() {
                    true => go(at, 0, name),
                    false => (Mode::Normal, Some(Action::SetModel { node, session, model, effort })),
                }
            }
            key if named => {
                typed(&mut name, key, false);
                go(at, effort, name)
            }
            Key::Char('k') => go(at.saturating_sub(1), effort, name),
            Key::Char('j') if under => to_modes(name),
            Key::Char('j') => go((at + 1).min(last), effort, name),
            Key::Left | Key::Char('h') => go(at, effort.saturating_sub(1), name),
            Key::Right | Key::Char('l') => go(at, effort + 1, name),
            _ if self.session_models(&session).is_none() => go(at, effort, name),
            _ => (Mode::Normal, None),
        }
    }
}
