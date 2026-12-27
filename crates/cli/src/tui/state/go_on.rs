//! How the open session goes on after a turn that was refused at a quota (ADR-0111).

use saarthi_core::quotas::{account_left, other_account, quota_amount, quota_raises};
use saarthi_core::{QuotaInfo, RefusedTurn, SessionInfo};

use super::{Key, Mode, State, action::Action};

/// What can be done about it, as it was when it was asked for: nothing moves under the cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct GoOn {
    session: String,
    refused: RefusedTurn,
    /// Its prompt; none where nobody's prompt began the turn, and then there is nothing to send again.
    prompt: Option<String>,
    /// The quota, for whoever may raise it, and to what.
    quota: Option<QuotaInfo>,
    raises: Vec<f64>,
    to: usize,
    pub ways: Vec<Way>,
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    RaiseAndSend,
    Raise,
    Send,
    /// Another of the hub's accounts, and what it has left.
    Under(String, String),
}

/// The turn that a session goes on from: its last one, refused at a quota, with nothing begun since.
pub fn refused(s: &SessionInfo) -> Option<&RefusedTurn> {
    s.refused.as_ref().filter(|_| !s.busy && s.ended_ms.is_none())
}

impl GoOn {
    fn most(&self) -> Option<f64> {
        self.raises.get(self.to).copied()
    }

    /// A way as it is offered.
    pub fn says(&self, way: &Way) -> String {
        let to = self.quota.as_ref().zip(self.most()).map(|(q, n)| quota_amount(q, n)).unwrap_or_default();
        match way {
            Way::RaiseAndSend => format!("raise it to ‹ {to} › and send the prompt again"),
            Way::Raise => format!("only raise it to ‹ {to} ›"),
            Way::Send => "send the prompt again, as things are".into(),
            Way::Under(name, left) if left.is_empty() => format!("go on under {name}"),
            Way::Under(name, left) => format!("go on under {name}, {left}"),
        }
    }
}

impl State {
    /// The ways on after the open session's refused turn, if there is one.
    pub(super) fn go_on(&mut self) -> Mode {
        let sc = self.screen.as_ref().filter(|sc| sc.agent.is_none());
        let of = sc.and_then(|sc| self.live.sessions.get(&sc.session).map(|s| (sc.prompt.clone(), s)));
        let Some((prompt, s, turn)) = of.and_then(|(p, s)| Some((p, s, refused(s)?.clone()))) else {
            self.say("its last turn was not refused by the hub", false);
            return Mode::Normal;
        };
        let all = &self.live.quotas;
        let quota = all.iter().find(|q| q.id == turn.quota && q.can_set).cloned();
        // Refused the account itself, there is no sending it again as things are but where it is there again.
        let gone = turn.quota.is_empty() && !self.live.accounts.iter().any(|a| a.name == turn.account);
        let other = other_account(&self.live.accounts, all, &s.claude_token, &s.labels, &s.launched_by);
        let mut ways = Vec::new();
        if prompt.is_some() {
            ways.extend(quota.as_ref().map(|_| Way::RaiseAndSend));
            ways.extend((!gone).then_some(Way::Send));
            ways.extend(other.map(|a| Way::Under(a.name.clone(), account_left(&a))));
        }
        ways.extend(quota.as_ref().map(|_| Way::Raise));
        if ways.is_empty() {
            let why = if gone { "there is no other account to go on under" } else { "an admin can raise the quota" };
            self.say(why, false);
            return Mode::Normal;
        }
        let raises = quota.as_ref().map(quota_raises).unwrap_or_default();
        let to = 1.min(raises.len().saturating_sub(1));
        Mode::GoOn(GoOn { session: s.id.clone(), refused: turn, prompt, quota, raises, to, ways, at: 0 })
    }

    pub(super) fn go_on_key(&mut self, mut g: GoOn, key: Key) -> (Mode, Option<Action>) {
        match key {
            Key::Up | Key::Char('k') => g.at = g.at.saturating_sub(1),
            Key::Down | Key::Char('j') => g.at = (g.at + 1).min(g.ways.len() - 1),
            Key::Left => g.to = g.to.saturating_sub(1),
            Key::Right => g.to = (g.to + 1).min(g.raises.len().saturating_sub(1)),
            Key::Enter => {
                let (most, way, quota) = (g.most(), g.ways[g.at].clone(), g.refused.quota.clone());
                let again = |most, account| Action::SendAgain {
                    session: g.session,
                    refused: g.refused,
                    text: g.prompt.unwrap_or_default(),
                    most,
                    account,
                };
                let action = match way {
                    Way::RaiseAndSend => again(most, None),
                    Way::Send => again(None, None),
                    Way::Under(name, _) => again(None, Some(name)),
                    Way::Raise => Action::RaiseQuota { quota, most: most.unwrap_or_default() },
                };
                return (Mode::Normal, Some(action));
            }
            Key::Esc => return (Mode::Normal, None),
            _ => {}
        }
        (Mode::GoOn(g), None)
    }
}
