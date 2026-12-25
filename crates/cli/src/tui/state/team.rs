//! The agents within the open session (ADR-0104): their list, and the conversation of one of them.

use saarthi_core::Agent;
use saarthi_core::agents::in_order;

use super::{Key, Mode, Screen, State, action::Action};

impl State {
    /// The agents of the open session, those at work first, each with how deep it is under whoever started it.
    pub fn team(&self) -> Vec<(usize, Agent)> {
        let of = self.under.as_ref().or(self.screen.as_ref());
        of.map(|sc| in_order(&sc.agents).into_iter().map(|(depth, a)| (depth, a.clone())).collect()).unwrap_or_default()
    }

    /// Opens an agent's conversation over the session it is of, or over another's of the same.
    pub fn open_agent(&mut self, id: &str) {
        let Some(sc) = self.screen.take() else { return };
        let (node, session) = (sc.node.clone(), sc.session.clone());
        if sc.agent.is_none() {
            self.under = Some(sc);
        }
        self.open(&node, &session, 0);
        let agents = self.under.as_ref().map(|u| u.agents.clone()).unwrap_or_default();
        if let Some(sc) = &mut self.screen {
            (sc.agent, sc.agents) = (Some(id.into()), agents);
        }
    }

    /// Back from an agent's conversation to its session's, as it was left.
    pub fn close_agent(&mut self) {
        self.screen = self.under.take();
    }

    /// What the open conversation last heard of agents: all of a session's, or that one.
    pub fn heard_of(&mut self, agents: Vec<Agent>) {
        for sc in [self.screen.as_mut(), self.under.as_mut()].into_iter().flatten() {
            for a in &agents {
                match sc.agents.iter_mut().find(|b| b.id == a.id) {
                    Some(b) => b.clone_from(a),
                    None => sc.agents.push(a.clone()),
                }
            }
        }
    }

    /// A key in the list of the open session's agents.
    pub(super) fn team_key(&mut self, at: usize, key: Key) -> (Mode, Option<Action>) {
        let team = self.team();
        let last = team.len().saturating_sub(1);
        match key {
            Key::Up | Key::Char('k') => (Mode::Agents { at: at.saturating_sub(1) }, None),
            Key::Down | Key::Char('j') => (Mode::Agents { at: (at + 1).min(last) }, None),
            Key::Home => (Mode::Agents { at: 0 }, None),
            Key::End => (Mode::Agents { at: last }, None),
            Key::Enter | Key::Right | Key::Char('l') => match team.get(at) {
                Some((_, a)) => (Mode::Normal, Some(Action::OpenAgent { id: a.id.clone() })),
                None => (Mode::Normal, None),
            },
            Key::Esc | Key::Left | Key::Char('h' | 'q') | Key::Ctrl('a') => (Mode::Normal, None),
            _ => (Mode::Agents { at }, None),
        }
    }

    /// A key that an agent's conversation takes and a session's does not, or takes otherwise; `None` for one
    /// that does there what it does in a session. Nobody writes in it, so nothing is typed.
    pub(super) fn agent_key(&mut self, key: Key) -> Option<(Mode, Option<Action>)> {
        let id = self.screen.as_ref()?.agent.clone()?;
        let step = |by: isize| {
            let team = self.team();
            let at = team.iter().position(|(_, a)| a.id == id)? as isize + by;
            let next = team.get(usize::try_from(at).ok()?)?;
            Some(Action::OpenAgent { id: next.1.id.clone() })
        };
        match key {
            Key::Char('[') => Some((Mode::Normal, step(-1))),
            Key::Char(']') => Some((Mode::Normal, step(1))),
            Key::Esc | Key::Ctrl('q' | 'y' | 'v') | Key::Char('?') | Key::Enter | Key::Tab => None,
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => None,
            Key::Ctrl('a') => {
                let at = self.team().iter().position(|(_, a)| a.id == id).unwrap_or(0);
                Some((Mode::Agents { at }, None))
            }
            _ => Some((Mode::Normal, None)),
        }
    }
}

impl Screen {
    /// How many of its agents are at work.
    pub fn at_work(&self) -> u32 {
        self.agents.iter().filter(|a| saarthi_core::agents::agent_works(a.state)).count() as u32
    }
}
