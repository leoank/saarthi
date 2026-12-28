//! `saarthi.control.v2` (ADR-0103), from the hub's functions: what is asked in its words, and answered in them. Its
//! failures are statuses that say why, also those that a node gave.

mod admin;
mod count;
mod hub;
mod models;
mod nodes;
mod requests;
mod rest;
pub(crate) mod sessions;
mod watch;

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Filter, Life, Unsupported};
use saarthi_proto::failure::{fail, of};
use saarthi_proto::node::v2::CommandResult;
use saarthi_proto::repository;
use tonic::Status;

use super::{check_labels, internal};
use crate::db;
use crate::node_service::Hub;
use crate::who::Who;

/// The machine's own login or token, as an account, where the hub's record has an empty name.
const LOCAL: &str = crate::accounts::LOCAL;

/// The account a request picks: none for what is usual, an empty name for the machine's own.
fn picked(account: String) -> Option<String> {
    match account.as_str() {
        "" => None,
        LOCAL => Some(String::new()),
        _ => Some(account),
    }
}

/// How an account is called to a client.
fn called(account: String) -> String {
    if account.is_empty() { LOCAL.into() } else { account }
}

/// What this hub, or a session's harness, does not do: `what` names it for a program.
fn unsupported(what: &str, why: &str) -> Status {
    fail(why, Why::Unsupported(Unsupported { what: what.into() }))
}

/// What a node did; one that did not is a failure here.
fn done(result: Result<CommandResult, Status>) -> Result<CommandResult, Status> {
    let result = result?;
    of(&result).map_or(Ok(result), Err)
}

impl Hub {
    /// A node by its id or its name, among those that `client` may see: of another it is not told that it is there.
    /// A client whose credential came with no node's has none of its own.
    pub(crate) async fn node_called(&self, client: &Who, node: &str) -> Result<String, Status> {
        if let (true, Who::Session { node, .. }) = (node.is_empty(), client) {
            return Ok(node.clone());
        }
        if node.is_empty() {
            return Err(Status::invalid_argument("name a machine: this client has none of its own"));
        }
        let mut seen = self.nodes_for(client).await?.into_iter();
        let called = seen.find(|n| n.id == node || n.name == node).map(|n| n.id);
        called.ok_or_else(|| Status::not_found(format!("no machine called {node}")))
    }

    /// An account that a request picks, if `client` may see it: another is not there for it.
    fn account_picked(&self, client: &Who, account: String) -> Result<Option<String>, Status> {
        let picked = picked(account);
        if let Some(name) = picked.as_ref().filter(|name| !name.is_empty()) {
            self.sees_account(client, name)?;
        }
        Ok(picked)
    }

    /// The filter of a list, and the words to find.
    async fn listed_by(&self, client: &Who, f: Option<Filter>) -> Result<(db::Filter, String), Status> {
        let mut f = f.unwrap_or_default();
        let (text, remote) = (std::mem::take(&mut f.text), std::mem::take(&mut f.remote));
        let remote = match remote.is_empty() {
            true => remote,
            // A host alone, which a rule may be for, is no repository.
            false => repository::meant(&remote)
                .filter(|name| name.contains('/'))
                .ok_or_else(|| Status::invalid_argument("a repository is as github.com/some/app"))?,
        };
        Ok((db::Filter { remote, ..self.filter_of(client, Some(f)).await? }, text))
    }

    /// A filter as the record has its words. What the hub cannot judge is refused and never passed over.
    async fn filter_of(&self, client: &Who, f: Option<Filter>) -> Result<db::Filter, Status> {
        let f = f.unwrap_or_default();
        if !f.remote.is_empty() {
            return Err(unsupported(
                "filter.remote",
                "sessions are found by their repository by Sessions.List and Count alone",
            ));
        }
        if !f.text.is_empty() {
            return Err(unsupported("filter.text", "words are looked for by Sessions.List and Count alone"));
        }
        if !f.cwd.is_empty() && !f.cwd.starts_with('/') {
            return Err(Status::invalid_argument("the directory of a filter is a whole path"));
        }
        check_labels(&f.labels)?;
        check_labels(&f.without.iter().map(|k| (k.clone(), String::new())).collect())?;
        Ok(db::Filter {
            node: if f.node.is_empty() { f.node } else { self.node_called(client, &f.node).await? },
            launched_by: if f.launched_by == "me" { client.launcher() } else { f.launched_by },
            labels: f.labels,
            without: f.without,
            cwd: f.cwd,
            session: f.session,
            remote: String::new(),
            person: if f.person == "me" { client.person().into() } else { f.person },
            ended: match Life::try_from(f.life).unwrap_or_default() {
                Life::Live => Some(false),
                Life::Ended => Some(true),
                Life::Unspecified | Life::Both => None,
            },
        })
    }
}
