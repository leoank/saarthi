use std::collections::HashSet;

use saarthi_harness::wire;
use saarthi_proto::control::v2::requests_server::Requests;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v1::{self, PendingKind, PendingRequest};
use saarthi_proto::event::v2::RequestKind;
use tonic::{Request, Response, Status};

use super::{done, internal};
use crate::control::requests::{Decision, taken};
use crate::db::Asked;
use crate::node_service::Hub;
use crate::who::Who;

fn answers(a: Answers) -> v1::Answers {
    let picks = |(question, p): (String, Picks)| (question, v1::AnswerValue { values: p.values });
    v1::Answers { answers: a.answers.into_iter().map(picks).collect() }
}

impl Hub {
    /// An open request as `client` is told of it, of a session of the harness called so.
    pub(super) fn request_for(
        &self,
        client: &Who,
        node: &str,
        harness: &str,
        p: PendingRequest,
        asked_by: Option<String>,
    ) -> OpenRequest {
        let input = serde_json::from_str(&p.tool_input_json).unwrap_or_default();
        let harness = saarthi_harness::named(harness);
        let shown = harness.map(|h| wire::tool(&h.shown(&p.tool_name, &input)));
        let call = crate::notify::asks(harness, &p.tool_name, &input);
        let others = call.others.into_iter().map(|(name, value)| Input { name, value }).collect();
        OpenRequest {
            can_resolve: self.may_resolve(client, node, &p.session_id),
            kind: match p.kind() {
                PendingKind::Permission => RequestKind::Permission,
                PendingKind::Question => RequestKind::Question,
                PendingKind::Unspecified => RequestKind::Unspecified,
            }
            .into(),
            id: p.id,
            session: p.session_id,
            tool: shown,
            call: Some(Call {
                what: call.what,
                others,
                about: call.about,
                sandbox_off: call.sandbox_off,
                background: call.background,
                timeout_ms: call.timeout_ms.unwrap_or_default(),
                everywhere: call.everywhere,
            }),
            tool_name: p.tool_name,
            input_json: p.tool_input_json,
            created_ms: p.created_ms,
            asked_by: asked_by.unwrap_or_default(),
        }
    }
}

#[tonic::async_trait]
impl Requests for Hub {
    async fn list(&self, request: Request<ListRequestsRequest>) -> Result<Response<ListRequestsResponse>, Status> {
        let client = self.client(&request)?;
        let filter = self.filter_of(&client, request.into_inner().filter).await?;
        let open = self.open_requests(&client).await?;
        let of: HashSet<&String> = open.iter().map(|(_, p)| &p.session_id).collect();
        let sessions = self.db.sessions_of(&of.into_iter().cloned().collect::<Vec<_>>()).await.map_err(internal)?;
        let mut askers = self.db.askers().await.map_err(internal)?;
        let requests = open.into_iter().filter_map(|(node, p)| {
            let of = &sessions.iter().find(|k| k.session.id == p.session_id)?.session;
            let asker = askers.remove(&p.id);
            filter.matches(of).then(|| self.request_for(&client, &node, &of.harness, p, asker))
        });
        Ok(Response::new(ListRequestsResponse { requests: requests.collect() }))
    }

    async fn resolve(&self, request: Request<ResolveRequest>) -> Result<Response<ResolveResponse>, Status> {
        use resolve_request::{Decision as How, Which};
        let client = self.client(&request)?;
        let r = request.into_inner();
        let result = match (r.which, r.decision) {
            (Some(Which::Session(id)), Some(How::Answers(a))) => {
                let node = self.found(&client, &id).await?.session.node_id;
                self.answer_open_question(&client, &node, &id, Some(answers(a))).await
            }
            (Some(Which::Session(_)), _) => {
                return Err(Status::invalid_argument("a session's question is answered; a request is named by its id"));
            }
            (Some(Which::Request(id)), Some(how)) => {
                let none = || Status::not_found("no such request");
                let Asked { node, session, closed, .. } =
                    self.db.request(&id).await.map_err(internal)?.ok_or_else(none)?;
                self.found(&client, &session).await.map_err(|_| none())?;
                if let Some(closed) = closed {
                    return Err(taken(closed));
                }
                let decision = match how {
                    How::Allow(_) => Decision::Allow(Default::default()),
                    How::Deny(d) => Decision::Deny(v1::Deny { message: d.message }),
                    How::Answers(a) => Decision::Answers(answers(a)),
                    How::Withdraw(_) => {
                        self.withdraw(&client, &id).await?;
                        return Ok(Response::new(ResolveResponse::default()));
                    }
                };
                self.resolve_request(&client, &node, &id, Some(decision)).await
            }
            _ => return Err(Status::invalid_argument("say which request, and what is decided")),
        };
        Ok(Response::new(ResolveResponse { note: done(result)?.note }))
    }
}
