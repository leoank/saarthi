//! Everything that is, kept current: the machines, the live sessions, what waits for a person, the drafts, the accounts
//! and their models. [`HubState`] tells each [`Change`] of it, whatever happens to the connection, and [`Live`] is what
//! the changes come to, for a client that keeps no lists of its own.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use saarthi_client::{Again, Change as Told, Failure};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::error::CoreError;
use crate::hub::Hub;
use crate::models::ModelInfo;
use crate::quotas::QuotaInfo;
use crate::sharing::WeekInfo;
use crate::types::{ClaudeTokenInfo, DraftInfo, NodeInfo, PendingInfo, SessionInfo, draft, node, pending, session};

// The bindings take no box, and one is sent at a time.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Change {
    Node {
        node: NodeInfo,
    },
    /// This client sees that machine no more.
    NodeLeft {
        node_id: String,
    },
    /// A session is there, or is another than it was. One that ended is told of as such.
    Session {
        session: SessionInfo,
    },
    /// That one is no more, or this client sees it no more.
    SessionLeft {
        session_id: String,
    },
    PendingOpened {
        pending: PendingInfo,
    },
    PendingClosed {
        pending_id: String,
    },
    /// A session's draft prompt changed, here or on another client (phase PHS-20261214-rk9bm8
    /// item 7); empty node and session for the new-session form.
    Draft {
        draft: DraftInfo,
    },
    /// The accounts, all of them.
    Accounts {
        accounts: Vec<ClaudeTokenInfo>,
    },
    /// The quotas on them, all that this client may see, and whose the week was of those that have any.
    Quotas {
        quotas: Vec<QuotaInfo>,
        weeks: Vec<WeekInfo>,
    },
    /// What an account can use.
    Models {
        account: String,
        models: Vec<ModelInfo>,
    },
    /// All that there is has been told: at first, and again when the link is back.
    Ready,
    /// The link is down, and why. It is tried again by itself.
    Away {
        why: String,
    },
    /// It will not come back by itself, as with a token that was revoked.
    Over {
        why: String,
    },
}

/// Is told each change, one after the other.
#[uniffi::export(with_foreign)]
pub trait StateListener: Send + Sync {
    fn on_change(&self, change: Change);
}

/// How long an account's models are taken for what they were (ADR-0093); the hub keeps each an hour.
const MODELS_FOR_S: u64 = 600;

#[derive(uniffi::Object)]
pub struct HubState {
    hub: Arc<Hub>,
    listener: Arc<dyn StateListener>,
    again: Again,
    /// Whether all was told, or why it never will be.
    ready: watch::Receiver<Option<Result<(), String>>>,
    /// The accounts, by which models are asked for, and when they were.
    accounts: Mutex<Vec<String>>,
    models_at: Mutex<Option<Instant>>,
    task: AbortHandle,
}

#[uniffi::export(async_runtime = "tokio")]
impl HubState {
    /// Follows the hub from now on, until it is stopped or dropped.
    #[uniffi::constructor]
    pub async fn follow(hub: Arc<Hub>, listener: Arc<dyn StateListener>) -> Arc<Self> {
        let mut watch = hub.client().watch(Default::default());
        let again = watch.again();
        let (is, ready) = watch::channel(None);
        let to = listener.clone();
        let task = tokio::spawn(async move {
            let mut known = Known::default();
            loop {
                let change = match watch.next().await {
                    Some(Ok(told)) => known.change(told),
                    Some(Err(e)) => Some(Change::Over { why: over(&e) }),
                    None => return,
                };
                match &change {
                    Some(Change::Ready) => drop(is.send_replace(Some(Ok(())))),
                    Some(Change::Over { why }) => drop(is.send_replace(Some(Err(why.clone())))),
                    _ => {}
                }
                if let Some(change) = change {
                    to.on_change(change);
                }
            }
        });
        let task = task.abort_handle();
        let (accounts, models_at) = Default::default();
        Arc::new(Self { hub, listener, again, ready, accounts, models_at, task })
    }

    /// Returns when all there is has been told once.
    pub async fn ready(&self) -> Result<(), CoreError> {
        let mut ready = self.ready.clone();
        let is = ready.wait_for(|r| r.is_some()).await;
        match is.ok().and_then(|r| r.clone()) {
            Some(Err(reason)) => Err(CoreError::Hub { reason }),
            Some(Ok(())) => Ok(()),
            None => Err(CoreError::Connection { reason: "it is followed no more".into() }),
        }
    }

    /// Asks for everything anew at once: for whoever knows that the network is back, or doubts what is shown.
    pub fn look_again(&self) {
        self.again.now();
    }

    /// The accounts as they are now, with their windows and quotas, which no change tells of.
    pub async fn load_accounts(&self) -> Result<(), CoreError> {
        let accounts = self.hub.claude_tokens().await?;
        *self.accounts.lock().unwrap() = accounts.iter().map(|a| a.name.clone()).collect();
        self.listener.on_change(Change::Accounts { accounts });
        self.load_quotas().await
    }

    /// The quotas as they stand now.
    pub async fn load_quotas(&self) -> Result<(), CoreError> {
        let (quotas, weeks) = self.hub.quotas_and_weeks().await?;
        self.listener.on_change(Change::Quotas { quotas, weeks });
        Ok(())
    }

    /// Each account's models, unless they were asked for a moment ago. One that cannot be asked is left out: the
    /// pickers offer the aliases then.
    pub async fn load_models(&self) {
        {
            let mut at = self.models_at.lock().unwrap();
            if at.is_some_and(|at| at.elapsed().as_secs() < MODELS_FOR_S) {
                return;
            }
            *at = Some(Instant::now());
        }
        let mut names = self.accounts.lock().unwrap().clone();
        if names.is_empty() {
            names.push(String::new());
        }
        for account in names {
            if let Ok(models) = self.hub.list_models(account.clone()).await {
                self.listener.on_change(Change::Models { account, models });
            }
        }
    }

    /// Tells no more.
    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for HubState {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn over(e: &Failure) -> String {
    match e {
        Failure::Unauthenticated { message } => format!("the hub does not let this client in: {message}"),
        e => e.to_string(),
    }
}

/// Where each session is, by which what is told of one gets its machine.
#[derive(Default)]
struct Known(HashMap<String, String>);

impl Known {
    fn node(&self, session: &str) -> String {
        self.0.get(session).cloned().unwrap_or_default()
    }

    fn change(&mut self, told: Told) -> Option<Change> {
        Some(match told {
            Told::Node(n) => Change::Node { node: node(n) },
            Told::NodeLeft(node_id) => Change::NodeLeft { node_id },
            Told::Session(s) => {
                self.0.insert(s.id.clone(), s.node.clone());
                Change::Session { session: session(s) }
            }
            Told::Left(session_id) => Change::SessionLeft { session_id },
            Told::Request(r) => Change::PendingOpened { pending: pending(self.node(&r.session), r) },
            Told::Closed(c) => Change::PendingClosed { pending_id: c.id },
            Told::Draft(d) => Change::Draft { draft: draft(self.node(&d.session), d) },
            Told::Ready => Change::Ready,
            Told::Away(why) => Change::Away { why },
            _ => return None,
        })
    }
}

/// Everything that is, as it was told last.
#[derive(Debug, Clone, Default)]
pub struct Live {
    pub nodes: HashMap<String, NodeInfo>,
    /// Those that run, by their ids.
    pub sessions: HashMap<String, SessionInfo>,
    /// Longest waiting first.
    pub pending: Vec<PendingInfo>,
    pub accounts: Vec<ClaudeTokenInfo>,
    pub quotas: Vec<QuotaInfo>,
    pub weeks: Vec<WeekInfo>,
    /// By account; empty until they come.
    pub models: BTreeMap<String, Vec<ModelInfo>>,
    /// Whether the link holds.
    pub linked: bool,
}

impl Live {
    /// Takes in a change. A draft is whoever's who shows it.
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Node { node } => drop(self.nodes.insert(node.id.clone(), node)),
            Change::NodeLeft { node_id } => drop(self.nodes.remove(&node_id)),
            Change::Session { session } if session.ended_ms.is_some() => drop(self.sessions.remove(&session.id)),
            Change::Session { session } => drop(self.sessions.insert(session.id.clone(), session)),
            Change::SessionLeft { session_id } => {
                self.sessions.remove(&session_id);
                self.pending.retain(|p| p.session_id != session_id);
            }
            Change::PendingOpened { pending } => {
                self.pending.retain(|p| p.id != pending.id);
                self.pending.push(pending);
                self.pending.sort_by_key(|p| p.created_ms);
            }
            Change::PendingClosed { pending_id } => self.pending.retain(|p| p.id != pending_id),
            Change::Accounts { accounts } => self.accounts = accounts,
            Change::Quotas { quotas, weeks } => (self.quotas, self.weeks) = (quotas, weeks),
            Change::Models { account, models } => drop(self.models.insert(account, models)),
            Change::Ready => self.linked = true,
            Change::Away { .. } | Change::Over { .. } => self.linked = false,
            Change::Draft { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use saarthi_client::v2;

    use super::*;

    #[test]
    fn what_is_told_comes_to_what_there_is() {
        let (mut known, mut live) = (Known::default(), Live::default());
        let mut tell = |told: Told| {
            let change = known.change(told).unwrap();
            live.apply(change.clone());
            (change, live.clone())
        };
        let is = |id: &str, state: v2::State| {
            Told::Session(v2::Session { id: id.into(), node: "n".into(), state: state.into(), ..Default::default() })
        };
        let asks = |id: &str, session: &str, created_ms| {
            Told::Request(v2::OpenRequest { id: id.into(), session: session.into(), created_ms, ..Default::default() })
        };
        tell(is("one", v2::State::Busy));
        tell(is("two", v2::State::Idle));
        tell(asks("late", "one", 9));
        let (_, now) = tell(asks("early", "two", 3));
        assert_eq!(now.pending.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["early", "late"]);
        assert_eq!(now.pending[0].node_id, "n", "a request has the machine of its session");
        // What is typed on one that ended is still of its machine.
        let (_, now) = tell(is("one", v2::State::Ended));
        assert!(!now.sessions.contains_key("one"));
        let typed = v2::Draft { session: "one".into(), text: "more".into(), ..Default::default() };
        let (change, _) = tell(Told::Draft(typed));
        assert!(matches!(change, Change::Draft { draft } if draft.node_id == "n"));
        let (_, now) = tell(Told::Left("two".into()));
        assert_eq!((now.sessions.len(), now.pending.len()), (0, 1), "and what was open on it");
        assert!(tell(Told::Ready).1.linked && !tell(Told::Away("cut".into())).1.linked);
    }
}
