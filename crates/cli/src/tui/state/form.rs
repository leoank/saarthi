//! The form that starts a session, or forks one.

use saarthi_core::harnesses::{agents_offered, needs_sandbox, profile_for, profiles_offered, start_modes};
use saarthi_core::vocabulary::PermissionMode;
use saarthi_core::{HarnessInfo, NodeInfo};

use super::{Key, Mode, State, action::Action, input::typed};

#[derive(Clone, Debug, PartialEq)]
pub struct NewForm {
    pub node: usize,
    /// The agent, of those that the machine has ([`State::form_agent`]). A fork is its session's.
    pub agent: usize,
    /// The launch profile that was picked ([`State::form_profile`]).
    pub profile: String,
    pub cwd: String,
    pub prompt: String,
    /// As it is given to the agent: picked, or typed where they are not all listed. Another account may not have it.
    pub model: String,
    /// Of the modes that its agent can be started in ([`State::form_modes`]).
    pub mode: usize,
    /// 0 the node's default, then each account, then the node's own login; for a fork,
    /// [`State::resume_choices`].
    pub account: usize,
    pub field: Field,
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

/// A line of the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Node,
    Agent,
    /// The launch profile, of an agent that needs one.
    RunsAs,
    Directory,
    Prompt,
    Model,
    Permissions,
    Account,
    Project,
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
            // As the last one there.
            agent: self
                .sessions_of(&node.id)
                .first()
                .and_then(|s| node.harnesses.iter().position(|h| h.name == s.harness))
                .unwrap_or(0),
            profile: String::new(),
            cwd: node.spawn_roots.first().cloned().unwrap_or_default(),
            // What was typed here or on another client and not sent (item 7).
            prompt: draft.text,
            model: String::new(),
            mode: 0,
            account: 0,
            field: Field::Directory,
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
            agent: 0,
            profile: String::new(),
            cwd,
            prompt: String::new(),
            model: String::new(),
            mode: 0,
            account: 0,
            field: Field::Node,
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

    /// The lines of a form: the agent has one where there is something to say of it.
    pub fn form_fields(&self, node: &NodeInfo, f: &NewForm) -> Vec<Field> {
        use Field::*;
        let agent = f.fork.is_none() && !agents_offered(node).is_empty();
        // The profile only where one is needed, as this form offers it to no other.
        let boxed = f.fork.is_none() && self.form_agent(node, f).is_some_and(|h| h.only_boxed);
        let all = [Node, Agent, RunsAs, Directory, Prompt, Model, Permissions, Account, Project];
        all.into_iter().filter(|x| (agent || *x != Agent) && (boxed || *x != RunsAs)).collect()
    }

    /// The agent that the form starts, as its machine has it; none from a hub that does not say.
    pub fn form_agent<'a>(&self, node: &'a NodeInfo, f: &NewForm) -> Option<&'a HarnessInfo> {
        match &f.fork {
            Some(of) => {
                let its = self.live.sessions.get(&of.session).map(|s| s.harness.as_str()).unwrap_or_default();
                node.harnesses.iter().find(|h| h.name == its)
            }
            None => node.harnesses.get(f.agent),
        }
    }

    /// The profile that the form starts under, and why that cannot be.
    pub fn form_profile(&self, node: &NodeInfo, f: &NewForm) -> (String, String) {
        let agent = self.form_agent(node, f).filter(|_| f.fork.is_none()).cloned();
        let profile = profile_for(node, agent.clone(), &f.profile);
        let why = needs_sandbox(node, agent, &profile);
        (profile, why)
    }

    pub fn form_modes(&self, node: &NodeInfo, f: &NewForm) -> Vec<&'static PermissionMode> {
        start_modes(self.form_agent(node, f))
    }

    /// The accounts that the form offers: of an agent that takes none of the hub's, the machine's own login alone.
    pub fn form_accounts(&self, node: &NodeInfo, f: &NewForm) -> Vec<(String, Option<String>)> {
        match self.form_agent(node, f) {
            Some(h) if h.name != "claude-code" && !h.own_login && f.fork.is_none() => {
                let usual = if h.account.is_empty() { "own login" } else { &h.account };
                let theirs = self.live.accounts.iter().filter(|a| saarthi_core::runs_under(a, &h.name));
                let mut out = vec![(format!("the machine's ({usual})"), None)];
                out.extend(theirs.map(|a| (a.name.clone(), Some(a.name.clone()))));
                if !h.account.is_empty() {
                    out.push(("own login".into(), Some(String::new())));
                }
                out
            }
            Some(h) if h.own_login => vec![(format!("{}'s own login", node.name), Some(String::new()))],
            _ if f.fork.is_some() => self.resume_choices(),
            _ => self.account_choices(node),
        }
    }

    /// The account choices on the form: the node's default, each account, its own login.
    pub fn account_choices(&self, node: &NodeInfo) -> Vec<(String, Option<String>)> {
        let default = if node.default_claude_token.is_empty() {
            "the machine's (own login)".to_string()
        } else {
            format!("the machine's ({})", node.default_claude_token)
        };
        let mut out = vec![(default, None)];
        let theirs = self.live.accounts.iter().filter(|a| saarthi_core::runs_under(a, ""));
        out.extend(theirs.map(|t| (t.name.clone(), Some(t.name.clone()))));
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
            self.say("the machine went away", true);
            return (Mode::Normal, None);
        }
        let node = nodes[f.node.min(nodes.len() - 1)].clone();
        let accounts = self.form_accounts(&node, &f);
        // Until they are known the default is what there is to pick.
        let models = self.form_models(&node, &f).cloned().unwrap_or_default();
        let fields = self.form_fields(&node, &f);
        let at = fields.iter().position(|x| *x == f.field).unwrap_or(0);
        let cycle = |i: usize, n: usize, forward: bool| {
            if forward { (i + 1) % n } else { (i + n - 1) % n }
        };
        match key {
            Key::Esc => return (Mode::Normal, None),
            Key::Ctrl('s') if f.fork.is_none() => return self.trust_of_form(&node, f),
            Key::Tab | Key::Down => f.field = fields[(at + 1) % fields.len()],
            Key::BackTab | Key::Up => f.field = fields[(at + fields.len() - 1) % fields.len()],
            Key::Left | Key::Right => {
                let fwd = key == Key::Right;
                match f.field {
                    Field::Node => {
                        let i = cycle(f.node, nodes.len(), fwd);
                        let field = f.field;
                        f = match f.fork.take() {
                            Some(of) => self.fork_form(i, of),
                            None => self.form(i),
                        };
                        f.field = field;
                    }
                    Field::Agent => {
                        // What was picked of the one before may be nothing to this one.
                        (f.mode, f.account) = (0, 0);
                        f.model.clear();
                        f.profile.clear();
                        f.agent = cycle(f.agent, node.harnesses.len(), fwd);
                    }
                    Field::RunsAs => {
                        let all = profiles_offered(&node, self.form_agent(&node, &f).cloned());
                        let now = self.form_profile(&node, &f).0;
                        let to = all.iter().position(|p| p.name == now).map_or(0, |i| cycle(i, all.len(), fwd));
                        f.profile = all.get(to).map(|p| p.name.clone()).unwrap_or_default();
                    }
                    Field::Model if !models.choices.is_empty() => {
                        let now = models.choices.iter().position(|c| c.value == f.model).unwrap_or(0);
                        f.model = models.choices[cycle(now, models.choices.len(), fwd)].value.clone();
                    }
                    Field::Model => {}
                    // A fork runs as its session ran.
                    Field::Permissions if f.fork.is_some() => {}
                    Field::Permissions => f.mode = cycle(f.mode, self.form_modes(&node, &f).len(), fwd),
                    Field::Account => f.account = cycle(f.account, accounts.len(), fwd),
                    Field::Project if f.fork.is_none() => {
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
                    self.say("a folder is needed", true);
                    return (Mode::New(f), None);
                }
                let (profile, why) = self.form_profile(&node, &f);
                if !why.is_empty() {
                    self.say(why, true);
                    return (Mode::New(f), None);
                }
                let token = accounts.get(f.account).and_then(|(_, t)| t.clone());
                let model = f.model.trim();
                let there = !models.unlisted.is_empty() || models.choices.iter().any(|c| c.value == model);
                let model = if there { model.to_string() } else { String::new() };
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
                        profile,
                        node: node.id.clone(),
                        cwd: f.cwd.trim().to_string(),
                        prompt: f.prompt.trim().to_string(),
                        model: model.clone(),
                        // The first is the person's own setting, whatever that is.
                        mode: match self.form_modes(&node, &f).get(f.mode) {
                            Some(m) if f.mode > 0 => m.value.to_string(),
                            _ => String::new(),
                        },
                        token,
                        project,
                        harness: node
                            .harnesses
                            .get(f.agent)
                            // Nothing named is Claude Code, whether or not it is there.
                            .filter(|h| h.name != "claude-code")
                            .map(|h| h.name.clone())
                            .unwrap_or_default(),
                    }),
                );
            }
            _ => match f.field {
                Field::Directory => drop(typed(&mut f.cwd, key, false)),
                Field::Prompt => drop(typed(&mut f.prompt, key, true)),
                Field::Model if !models.unlisted.is_empty() => {
                    if models.choices.iter().any(|c| c.value == f.model) {
                        f.model.clear();
                    }
                    typed(&mut f.model, key, false);
                }
                Field::Project if f.fork.is_none() => {
                    let mut text = self.form_project(&node.id, &f);
                    if typed(&mut text, key, false) {
                        f.project = Some(text);
                    }
                }
                _ => {}
            },
        }
        // What is still typed is no folder yet.
        let there = nodes_now(self, f.node).filter(|_| f.fork.is_none() && f.field != Field::Directory);
        let look = there.and_then(|node| self.look_for(&node, &f));
        (Mode::New(f), look)
    }
}

/// The machine that a form names now.
fn nodes_now(s: &State, at: usize) -> Option<NodeInfo> {
    s.spawnable().get(at).map(|n| (*n).clone())
}
