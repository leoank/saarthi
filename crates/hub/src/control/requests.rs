//! What waits for a person: a tool call held for a decision, and an agent's question.

use std::time::Duration;

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::event::v1::{Answers, PendingRequest, Resolution, resolution};
use saarthi_proto::event::v2::RequestClosed;
use saarthi_proto::failure::fail;
use saarthi_proto::ids::is_id;
use saarthi_proto::node::v2::{AnswerQuestion, CommandResult, command::Action};
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::authz::Res;
use crate::db::Asked;
use crate::node_service::Hub;
use crate::who::{Who, as_launcher};

pub(crate) type Decision = resolution::Decision;

/// Why somebody else's decision is not taken.
pub(crate) fn taken(closed: RequestClosed) -> Status {
    let by = if closed.by.is_empty() { "it is closed".into() } else { format!("{} answered it", closed.by) };
    fail(by, Why::Closed(by_launcher(closed)))
}

/// With who decided named as everybody else is to a client of v2; the record and v1 have the bare name.
pub(crate) fn by_launcher(closed: RequestClosed) -> RequestClosed {
    RequestClosed { by: as_launcher(closed.by), ..closed }
}

impl Hub {
    /// The open requests of the sessions a client may see, each with its node. One left out is no refusal.
    pub(crate) async fn open_requests(&self, client: &Who) -> Result<Vec<(String, PendingRequest)>, Status> {
        let mut open = self.db.open_pendings().await.map_err(internal)?;
        for (node, request) in &open {
            let _ = self.know_session(node, &request.session_id).await;
        }
        open.retain(|(node, request)| {
            // One that a hub before 0.32 took by an id that is none would stand in a line to paste.
            is_id(&request.id)
                && self.authz.allows(client, "ViewSession", Res::Session { node, id: &request.session_id }, json!({}))
        });
        Ok(open)
    }

    /// Whether a client may decide a session's requests.
    pub(crate) fn may_resolve(&self, client: &Who, node: &str, session: &str) -> bool {
        self.authz.allows(client, "Resolve", Res::Session { node, id: session }, json!({}))
    }

    /// Decides a request; what a client decided is written down once its node took it.
    pub(crate) async fn resolve_request(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        decision: Option<Decision>,
    ) -> Result<CommandResult, Status> {
        let Some(open) = self.db.open_pending(node, id).await.map_err(internal)? else {
            let known = self.db.request(id).await.map_err(internal)?.filter(|r| r.node == node);
            let Some(Asked { session, closed: Some(closed), .. }) = known else {
                return Err(Status::not_found("no such open request"));
            };
            self.may_session(client, "Resolve", node, &session, json!({})).await?;
            return Err(taken(closed));
        };
        self.may_session(client, "Resolve", node, &open.session_id, json!({})).await?;
        if let Some(done) = self.decide_asked(client, id, &decision).await? {
            return Ok(done);
        }
        let how = match &decision {
            Some(Decision::Allow(_)) => "allow",
            Some(Decision::Deny(_)) => "deny",
            Some(Decision::Answers(_)) => "answers",
            None => "none",
        };
        let action = Action::Resolve(Resolution { pending_id: id.into(), decision });
        let result = self.decided_by(client, node, &open.session_id, action).await?;
        if !result.ok && result.code == tonic::Code::NotFound as i32 {
            // Another's was the first there: its node says whose, one of 0.31, and else it is written down by now or in
            // a moment.
            if let Some(Why::Closed(closed)) = result.failure.as_ref().and_then(|f| f.why.clone()) {
                return Err(taken(closed));
            }
            for _ in 0..20 {
                if let Some(closed) = self.db.request(id).await.map_err(internal)?.and_then(|r| r.closed) {
                    return Err(taken(closed));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        if result.ok {
            self.db.record_resolution(id, &client.to_string(), how).await.map_err(internal)?;
        }
        Ok(result)
    }

    /// A session's open question answered (item 27): the node answers through its hold on
    /// the question's hook, or types into the dialog of a session under `saarthi run`. Allowed
    /// as resolving the session's requests is.
    pub(crate) async fn answer_open_question(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        answers: Option<Answers>,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "Resolve", node, id, json!({})).await?;
        self.decided_by(client, node, id, Action::AnswerQuestion(AnswerQuestion { answers })).await
    }

    /// Asks a node to decide something, which says who did as it closes it.
    async fn decided_by(
        &self,
        client: &Who,
        node: &str,
        session: &str,
        action: Action,
    ) -> Result<CommandResult, Status> {
        let result = self.away(node, self.live.decide(node, session, action, &client.to_string()).await).await?;
        self.by_its_name(node, result).await
    }
}
