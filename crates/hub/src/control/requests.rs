//! What waits for a person: a tool call held for a decision, and an agent's question.

use saarthi_proto::event::v1::{Answers, PendingRequest, Resolution, resolution};
use saarthi_proto::node::v2::{AnswerQuestion, CommandResult, command::Action};
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::authz::Res;
use crate::node_service::Hub;

pub(crate) type Decision = resolution::Decision;

impl Hub {
    /// The open requests of the sessions a client may see, each with its node. One left out is no refusal.
    pub(crate) async fn open_requests(&self, client: &str) -> Result<Vec<(String, PendingRequest)>, Status> {
        let mut open = self.db.open_pendings().await.map_err(internal)?;
        for (node, request) in &open {
            let _ = self.know_session(node, &request.session_id).await;
        }
        open.retain(|(node, request)| {
            self.authz.allows(client, "ViewSession", Res::Session { node, id: &request.session_id }, json!({}))
        });
        Ok(open)
    }

    /// Whether a client may decide a session's requests.
    pub(crate) fn may_resolve(&self, client: &str, node: &str, session: &str) -> bool {
        self.authz.allows(client, "Resolve", Res::Session { node, id: session }, json!({}))
    }

    /// Decides a request; what a client decided is written down once its node took it.
    pub(crate) async fn resolve_request(
        &self,
        client: &str,
        node: &str,
        id: &str,
        decision: Option<Decision>,
    ) -> Result<CommandResult, Status> {
        let Some(open) = self.db.open_pending(node, id).await.map_err(internal)? else {
            return Err(Status::not_found("no such open request"));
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
        let result = self.ask(node, &open.session_id, action).await?;
        if result.ok {
            self.db.record_resolution(id, client, how).await.map_err(internal)?;
        }
        Ok(result)
    }

    /// A session's open question answered (item 27): the node answers through its hold on
    /// the question's hook, or types into the dialog of a session under `saarthi run`. Allowed
    /// as resolving the session's requests is.
    pub(crate) async fn answer_open_question(
        &self,
        client: &str,
        node: &str,
        id: &str,
        answers: Option<Answers>,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "Resolve", node, id, json!({})).await?;
        self.ask(node, id, Action::AnswerQuestion(AnswerQuestion { answers })).await
    }
}
