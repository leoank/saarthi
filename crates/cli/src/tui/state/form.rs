//! The form that starts a session, or forks one.

use saarthi_core::NodeInfo;
use saarthi_core::models::ModelChoice;
use saarthi_core::vocabulary::MODES;

use super::{Key, Mode, State, action::Action, input::typed};

#[derive(Clone, Debug, PartialEq)]
pub struct NewForm {
    pub node: usize,
    pub cwd: String,
    pub prompt: String,
    pub model: usize,
    pub mode: usize,
    /// 0 the node's default, then each account, then the node's own login; for a fork,
    /// [`State::resume_choices`].
    pub account: usize,
    pub field: usize,
    /// The project typed; until then it is the likely one of its folder. A fork has its parent's.
    pub project: Option<String>,
    /// The session this forks (ADR-0087); None for a new session.
    pub fork: Option<ForkOf>,
    /// Why the hub did not take it, when it stands here again.
    pub why: Option<String>,
}

/// The session a form forks: its node, id and directory.
#[derive(Clone, Debug, PartialEq)]
pub struct ForkOf {
    pub node: String,
    pub session: String,
    pub cwd: String,
}

pub const FORM_FIELDS: usize = 7;

/// The account a new session's form starts it under, for its model list: the picked
/// token, the node's default for "node default", none for the machine's own login.
pub fn form_account(node: &NodeInfo, accounts: &[(String, Option<String>)], at: usize) -> String {
    match accounts.get(at) {
        Some((_, Some(name))) => name.clone(),
        Some((_, None)) => node.default_claude_token.clone(),
        None => String::new(),
    }
}

impl State {
    /// Nodes a session can be started on.
    pub fn spawnable(&self) -> Vec<&NodeInfo> {
        self.sorted_nodes().into_iter().filter(|n| n.connected && !n.spawn_roots.is_empty()).collect()
    }

    /// A new-session form for the `index`th spawnable node, its first spawn root filled in.
    pub(super) fn form(&self, index: usize) -> NewForm {
        let nodes = self.spawnable();
        let node = nodes[index.min(nodes.len() - 1)];
        let draft = self.drafts.get(&Default::default()).cloned().unwrap_or_default();
        NewForm {
            node: index,
            cwd: node.spawn_roots.first().cloned().unwrap_or_default(),
            // What was typed here or on another client and not sent (item 7).
            prompt: draft.text,
            model: 0,
            mode: 0,
            account: 0,
            field: 1,
            project: None,
            fork: None,
            why: draft.why,
        }
    }

    /// The form forking `of` onto the spawnable node at `index`: in the session's own
    /// directory on its own node, else in a directory of the same name under the node's first
    /// spawn root.
    pub(super) fn fork_form(&self, index: usize, of: ForkOf) -> NewForm {
        let nodes = self.spawnable();
        let node = nodes[index.min(nodes.len() - 1)];
        let cwd = if node.id == of.node {
            of.cwd.clone()
        } else {
            let name = of.cwd.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            let root = node.spawn_roots.first().cloned().unwrap_or_default();
            format!("{}/{name}", root.trim_end_matches('/'))
        };
        NewForm {
            node: index,
            cwd,
            prompt: String::new(),
            model: 0,
            mode: 0,
            account: 0,
            field: 0,
            project: None,
            fork: Some(of),
            why: None,
        }
    }

    /// Opens the fork form for a session, onto its own node when that one can start sessions.
    pub(super) fn open_fork(&mut self, node: String, session: String, cwd: String) -> Mode {
        if !self.can(&session, |c| c.fork) {
            self.say("it cannot be forked from here", true);
            return Mode::Normal;
        }
        let nodes = self.spawnable();
        if nodes.is_empty() {
            self.say("no machine here starts sessions", true);
            return Mode::Normal;
        }
        let index = nodes.iter().position(|n| n.id == node).unwrap_or(0);
        // One that was not taken stands as it was.
        if let Some(f) = self.forks.remove(&(node.clone(), session.clone())).filter(|f| f.why.is_some()) {
            return Mode::New(f);
        }
        Mode::New(self.fork_form(index, ForkOf { node, session, cwd }))
    }

    /// The account choices on the form: the node's default, each account, its own login.
    /// A model picker's lines for sessions under `account` (ADR-0093): Claude Code's default,
    /// the aliases and that account's models, else any account's, else the aliases alone.
    pub fn model_choices(&self, account: &str) -> Vec<ModelChoice> {
        let list = self
            .live
            .models
            .get(account)
            .filter(|l| !l.is_empty())
            .or_else(|| self.live.models.values().find(|l| !l.is_empty()));
        saarthi_core::models::model_choices(list.cloned().unwrap_or_default())
    }

    pub fn account_choices(&self, node: &NodeInfo) -> Vec<(String, Option<String>)> {
        let default = if node.default_claude_token.is_empty() {
            "node default (own login)".to_string()
        } else {
            format!("node default ({})", node.default_claude_token)
        };
        let mut out = vec![(default, None)];
        out.extend(self.live.accounts.iter().map(|t| (t.name.clone(), Some(t.name.clone()))));
        if !node.default_claude_token.is_empty() {
            out.push(("own login".into(), Some(String::new())));
        }
        out
    }

    /// The project the form would start under.
    pub fn form_project(&self, node: &str, f: &NewForm) -> String {
        f.project.clone().unwrap_or_else(|| self.likely_project(node, f.cwd.trim()))
    }

    pub(super) fn new_form(&mut self, mut f: NewForm, key: Key) -> (Mode, Option<Action>) {
        let nodes = self.spawnable();
        if nodes.is_empty() {
            self.say("the node went away", true);
            return (Mode::Normal, None);
        }
        let node = nodes[f.node.min(nodes.len() - 1)].clone();
        let accounts = if f.fork.is_some() { self.resume_choices() } else { self.account_choices(&node) };
        let cycle = |i: usize, n: usize, forward: bool| {
            if forward { (i + 1) % n } else { (i + n - 1) % n }
        };
        match key {
            Key::Esc => return (Mode::Normal, None),
            Key::Tab | Key::Down => f.field = (f.field + 1) % FORM_FIELDS,
            Key::BackTab | Key::Up => f.field = (f.field + FORM_FIELDS - 1) % FORM_FIELDS,
            Key::Left | Key::Right => {
                let fwd = key == Key::Right;
                match f.field {
                    0 => {
                        let i = cycle(f.node, nodes.len(), fwd);
                        let field = f.field;
                        f = match f.fork.take() {
                            Some(of) => self.fork_form(i, of),
                            None => self.form(i),
                        };
                        f.field = field;
                    }
                    3 => {
                        f.model =
                            cycle(f.model, self.model_choices(&form_account(&node, &accounts, f.account)).len(), fwd)
                    }
                    // A fork runs as its session ran.
                    4 if f.fork.is_some() => {}
                    4 => f.mode = cycle(f.mode, MODES.len(), fwd),
                    5 => f.account = cycle(f.account, accounts.len(), fwd),
                    6 if f.fork.is_none() => {
                        let names = self.project_names(&node.id, f.cwd.trim());
                        let now = self.form_project(&node.id, &f);
                        let at = names.iter().position(|n| *n == now);
                        let to = at.map_or(0, |i| cycle(i, names.len(), fwd));
                        f.project = names.get(to).cloned().or(f.project);
                    }
                    _ => {}
                }
            }
            Key::Enter => {
                if f.cwd.trim().is_empty() {
                    self.say("a directory is needed", true);
                    return (Mode::New(f), None);
                }
                let token = accounts.get(f.account).and_then(|(_, t)| t.clone());
                let model = self
                    .model_choices(&form_account(&node, &accounts, f.account))
                    .get(f.model)
                    .map(|c| c.value.clone())
                    .unwrap_or_default();
                if let Some(of) = f.fork {
                    return (
                        Mode::Normal,
                        Some(Action::Fork {
                            node: of.node,
                            session: of.session,
                            to: node.id.clone(),
                            cwd: f.cwd.trim().to_string(),
                            prompt: f.prompt.trim().to_string(),
                            model: model.clone(),
                            token,
                        }),
                    );
                }
                let project = self.form_project(&node.id, &f).trim().to_string();
                return (
                    Mode::Normal,
                    Some(Action::Spawn {
                        node: node.id.clone(),
                        cwd: f.cwd.trim().to_string(),
                        prompt: f.prompt.trim().to_string(),
                        model: model.clone(),
                        // The first is the person's own setting, whatever that is.
                        mode: if f.mode == 0 { String::new() } else { MODES[f.mode].value.to_string() },
                        token,
                        project,
                    }),
                );
            }
            _ => match f.field {
                1 => drop(typed(&mut f.cwd, key, false)),
                2 => drop(typed(&mut f.prompt, key, true)),
                6 if f.fork.is_none() => {
                    let mut text = self.form_project(&node.id, &f);
                    if typed(&mut text, key, false) {
                        f.project = Some(text);
                    }
                }
                _ => {}
            },
        }
        (Mode::New(f), None)
    }
}
