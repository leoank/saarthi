//! What the hub does for a client, whatever it asks in: `v1.rs` serves `saarthi.control.v1`, and the admin page's
//! handlers call the same. Each concern has a file, whose functions take who calls and answer in the hub's own
//! words; a node's refusal is a `CommandResult` that is not `ok`, anything else that fails is a status.

mod accounts;
mod admin;
mod ask;
mod beside;
mod events;
mod labels;
mod nodes;
mod notifications;
/// What the admin page shows of use.
#[cfg(feature = "admin")]
mod numbers;
mod once;
pub(crate) mod projects;
mod quotas;
mod requests;
mod sessions;
mod v1;
mod v2;

use std::pin::Pin;
use std::time::Duration;

use saarthi_proto::control::v1::update;
use saarthi_proto::control::v2::Away;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::event::v1::Session;
use saarthi_proto::failure::{fail, why};
use saarthi_proto::node::v2::command::Action;
use saarthi_proto::node::v2::{Command, CommandResult};
use serde_json::json;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio_stream::Stream;
use tonic::{Request, Status};

use crate::authz::Res;
use crate::db::Filter;
use crate::line::nor_that;
use crate::live::News;
use crate::node_service::Hub;
use crate::who::Who;

pub(crate) use admin::Caller;
pub(crate) use ask::Asked;
pub(crate) use beside::{Beside, as_a_start_names, goes_on_in, in_its_mode, leaves, only_plans, runs_in};
pub use once::Once;
pub(crate) use once::{Attempt, Came, Hash};
use requests::Decision;
pub(crate) use sessions::{Begin, Begun, Onward, Outgoing, made_before, switches_nothing};

/// How long the last lines of a session are waited for to come from its node.
pub(crate) const LINE_WAIT: Duration = Duration::from_secs(5);

pub(crate) type Stream_<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

impl Hub {
    /// Who calls, as the layer before every call found it ([`crate::activity`]).
    pub(crate) fn client<T>(&self, request: &Request<T>) -> Result<Who, Status> {
        request.extensions().get().cloned().ok_or_else(crate::activity::unknown_client)
    }

    /// The person a client is a device of, else the client itself.
    pub(crate) fn person(&self, client: &str) -> String {
        self.person_of(client).unwrap_or_else(|| client.to_string())
    }

    /// Whose a client is, or an app, `app:<id>`.
    pub(crate) fn person_of(&self, client: &str) -> Option<String> {
        match client.contains(':') {
            true => Some(self.authz.owner_of(client)),
            false => self.client_tokens.person_of(client),
        }
    }

    /// Asks a node to do something, for one that is not there says which it is, and waits for its answer.
    pub(crate) async fn ask(&self, node: &str, session: &str, action: Action) -> Result<CommandResult, Status> {
        let result = self.away(node, self.live.command(node, session, action).await).await?;
        self.by_its_name(node, result).await
    }

    /// The same for `client` by an id of its own, waiting longer: a start may have a conversation to fetch.
    pub(crate) async fn ask_by(
        &self,
        client: &Who,
        by: &Attempt,
        node: &str,
        session: &str,
        action: Action,
        within: Duration,
    ) -> Result<CommandResult, Status> {
        let for_session = if let Who::Session { id, .. } = client { id.clone() } else { String::new() };
        let (id, session_id, action) = (by.command.clone(), session.into(), Some(action));
        let cmd = Command { id, session_id, action, again: by.again, for_session, ..Default::default() };
        let asked = self.live.carry(node, cmd, within).await;
        if let Ok(result) = &asked
            && !result.session_id.is_empty()
            && !self.db.may_name(node, &result.session_id).await.map_err(internal)?
        {
            tracing::warn!(%node, session = %result.session_id, "a node answers with another node's session");
            return Err(Status::permission_denied("the machine answers with a session that is another machine's"));
        }
        by.heard(&asked);
        let result = self.away(node, asked).await?;
        self.by_its_name(node, result).await
    }

    /// A node that says itself that it could do nothing now does not know what it is called.
    pub(crate) async fn by_its_name(&self, node: &str, mut result: CommandResult) -> Result<CommandResult, Status> {
        if let Some(Why::Away(away)) = result.failure.as_mut().and_then(|f| f.why.as_mut()) {
            away.node = self.node_name(node).await?;
        }
        Ok(result)
    }

    /// Names the node in the failure that says that it is away.
    pub(crate) async fn away<T>(&self, node: &str, answer: Result<T, Status>) -> Result<T, Status> {
        match answer {
            // Said by the hub, as the node is not linked.
            Err(e) if matches!(why(&e), Some(Why::Away(_))) => {
                Err(fail(e.message(), Why::Away(Away { hub: false, node: self.node_name(node).await? })))
            }
            answer => answer,
        }
    }

    pub(crate) async fn node_name(&self, id: &str) -> Result<String, Status> {
        Ok(self.db.node(id).await.map_err(internal)?.map(|n| n.name).unwrap_or_default())
    }

    /// The session joins the entity set from its record, if it has not yet.
    pub(crate) async fn know_session(&self, node: &str, id: &str) -> Result<(), Status> {
        if !self.authz.knows_session(node, id)
            && let Some(s) = self.db.session(node, id).await.map_err(internal)?
        {
            self.authz.set_session(node, &s).map_err(internal)?;
        }
        Ok(())
    }

    /// Whether `client` may do `action` on a session (ADR-0081); a session the entity set
    /// lacks yet joins it from its record first.
    pub(crate) async fn may_session(
        &self,
        client: &Who,
        action: &str,
        node: &str,
        id: &str,
        context: serde_json::Value,
    ) -> Result<(), Status> {
        self.know_session(node, id).await?;
        // What a session may of another rests on how that one runs, which is said as it changes and may be about to be.
        if let Who::Session { .. } = client
            && let Some(s) = self.db.session(node, id).await.map_err(internal)?
        {
            self.authz.set_session(node, &s).map_err(internal)?;
        }
        // The id alone names a session: with another node's beside it, a rule for one would be asked of
        // the other.
        if !self.authz.knows_session(node, id) {
            return Err(Status::not_found("no such session on this node"));
        }
        let may = self.authz.check(client, action, Res::Session { node, id }, context);
        // One that it may not go on with is told so where they are counted.
        may.map_err(|e| if matches!(client, Who::Session { .. }) && action != "Resume" { nor_that(e) } else { e })
    }

    /// Comes with the refusal once `client` may no more what it began something by: `action` on a session of a node, or
    /// on the node itself without one. The policies may be others since, or the session's labels.
    pub(crate) async fn until_lost(
        self,
        mut news: broadcast::Receiver<News>,
        client: Who,
        action: &'static str,
        node: String,
        session: String,
    ) -> Status {
        let on = match session.as_str() {
            "" => Res::Node(&node),
            id => Res::Session { node: &node, id },
        };
        loop {
            let asks = match news.recv().await {
                Ok(News::Rights) | Err(RecvError::Lagged(_)) => true,
                Ok(News::Is(u)) => matches!(u.body, Some(update::Body::Session(s)) if s.id == session),
                Ok(_) => false,
                Err(RecvError::Closed) => std::future::pending().await,
            };
            if asks && let Err(refused) = self.authz.check(&client, action, on, json!({})) {
                return refused;
            }
        }
    }

    /// Whether nothing of a session that ended is still to come. The end goes ahead of its last events, a
    /// whole turn's at worst, and its node says when that was the last; a node that is gone does not, and is
    /// not waited for longer than [`LINE_WAIT`].
    pub(crate) async fn all_said(&self, s: &Session) -> Result<bool, Status> {
        let Some(ended) = s.ended_ms else { return Ok(false) };
        let long_past = crate::node_service::now_ms() - ended >= LINE_WAIT.as_millis() as i64;
        Ok(long_past || self.db.session_state(&s.id).await.map_err(internal)?.ended_ms == Some(ended))
    }

    /// Whether `client` sees the session, and it is of the person that a filter names.
    pub(crate) fn wants(
        &self,
        client: &Who,
        filter: &crate::db::Filter,
        s: &saarthi_proto::event::v1::Session,
    ) -> bool {
        self.sees(client, s) && (filter.person.is_empty() || self.authz.whose(s) == filter.person)
    }

    /// Whether a list shows `client` the session `s`.
    pub(crate) fn sees(&self, client: &Who, s: &saarthi_proto::event::v1::Session) -> bool {
        if !self.authz.knows_session(&s.node_id, &s.id) {
            let _ = self.authz.set_session(&s.node_id, s);
        }
        self.authz.allows(client, "ViewSession", Res::Session { node: &s.node_id, id: &s.id }, json!({}))
    }
}

pub(crate) fn internal(e: anyhow::Error) -> Status {
    tracing::warn!(error = %format!("{e:#}"), "control request failed");
    Status::internal("the hub could not read its record")
}

/// Labels as `SpawnRequest` allows them: at most 16, each key 1 to 64 letters, digits or
/// `_.-/`, each value at most 256 characters and no control characters.
pub(crate) fn check_labels(labels: &std::collections::HashMap<String, String>) -> Result<(), Status> {
    if labels.len() > 16 {
        return Err(Status::invalid_argument("at most 16 labels"));
    }
    for (k, v) in labels {
        let key_ok = (1..=64).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || "_.-/".contains(c));
        if !key_ok {
            return Err(Status::invalid_argument(format!("label key {k:?}: 1 to 64 letters, digits or _.-/")));
        }
        if v.chars().count() > 256 || v.chars().any(char::is_control) {
            return Err(Status::invalid_argument(format!(
                "label {k}: at most 256 characters, none of them control characters"
            )));
        }
    }
    Ok(())
}

/// The sessions a list, history, search or watch keeps, from its request's fields; labels
/// are checked as a spawn's are, since their keys go into a JSON path.
fn filter(launched_by: String, labels: std::collections::HashMap<String, String>) -> Result<Filter, Status> {
    check_labels(&labels)?;
    Ok(Filter { launched_by, labels, ..Default::default() })
}

/// A response stream fed by a task, which ends when the client goes away.
pub(crate) fn async_stream<T, F, Fut>(f: F) -> Stream_<T>
where
    T: Send + 'static,
    F: FnOnce(tokio::sync::mpsc::Sender<Result<T, Status>>) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    tokio::spawn(f(tx));
    Box::pin(tokio_stream::wrappers::ReceiverStream::new(rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Tokens;

    /// The client is told which machine is away, though the node that says so does not know what it is called.
    #[tokio::test]
    async fn a_node_that_can_do_nothing_now_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let none = || Tokens::parse("").unwrap();
        let hub = Hub::build(crate::config::Config::new(dir.path().join("hub.db"), none(), none())).await.unwrap();
        let (node, _) = hub.db.register_node("mac", "0", 1).await.unwrap();
        let failure = saarthi_proto::control::v2::Failure { why: Some(Why::Away(Away::default())) };
        let said = CommandResult { code: 14, failure: Some(failure), ..Default::default() };
        let said = hub.by_its_name(&node, said).await.unwrap();
        let named = Why::Away(Away { hub: false, node: "mac".into() });
        assert_eq!(why(&saarthi_proto::failure::of(&said).unwrap()), Some(named));
    }
}
