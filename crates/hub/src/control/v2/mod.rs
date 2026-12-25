//! `saarthi.control.v2` (ADR-0103), from the hub's functions: what is asked in its words, and answered in them. Its
//! failures are statuses that say why, also those that a node gave.

mod admin;
mod hub;
mod nodes;
mod requests;
mod rest;
mod sessions;
mod watch;

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Filter, Life, Unsupported};
use saarthi_proto::failure::{fail, of};
use saarthi_proto::node::v2::CommandResult;
use tonic::Status;

use super::{check_labels, internal};
use crate::db;
use crate::node_service::Hub;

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
    /// A node by its id or its name. A client whose credential came with no node's has none of its own.
    async fn node_called(&self, node: &str) -> Result<String, Status> {
        if node.is_empty() {
            return Err(Status::invalid_argument("name a machine: this client has none of its own"));
        }
        if self.db.node(node).await.map_err(internal)?.is_some() {
            return Ok(node.into());
        }
        let id = self.db.node_id(node).await.map_err(internal)?;
        id.ok_or_else(|| Status::not_found(format!("no machine called {node}")))
    }

    /// A filter as the record has its words. What the hub cannot judge is refused and never passed over.
    async fn filter_of(&self, client: &str, f: Option<Filter>) -> Result<db::Filter, Status> {
        let f = f.unwrap_or_default();
        if !f.remote.is_empty() {
            return Err(unsupported("filter.remote", "this hub does not know which repository a session is in"));
        }
        if !f.text.is_empty() {
            return Err(unsupported("filter.text", "words are looked for by Sessions.List alone"));
        }
        if !f.cwd.is_empty() && !f.cwd.starts_with('/') {
            return Err(Status::invalid_argument("the directory of a filter is a whole path"));
        }
        check_labels(&f.labels)?;
        check_labels(&f.without.iter().map(|k| (k.clone(), String::new())).collect())?;
        Ok(db::Filter {
            node: if f.node.is_empty() { f.node } else { self.node_called(&f.node).await? },
            launched_by: if f.launched_by == "me" { format!("client:{client}") } else { f.launched_by },
            labels: f.labels,
            without: f.without,
            cwd: f.cwd,
            session: f.session,
            ended: match Life::try_from(f.life).unwrap_or_default() {
                Life::Live => Some(false),
                Life::Ended => Some(true),
                Life::Unspecified | Life::Both => None,
            },
        })
    }
}
