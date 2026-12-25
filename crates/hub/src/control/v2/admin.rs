use saarthi_proto::control::v2::admin_server::Admin;
use saarthi_proto::control::v2::*;
use serde_json::json;
use tonic::{Request, Response, Status};

use crate::authz::Res;
use crate::node_service::{Hub, now_ms};
use crate::people;

/// How the record names a client that changed something.
fn by(client: &str) -> String {
    format!("Saarthi::Client::\"{client}\"")
}

impl Hub {
    fn may_admin(&self, client: &str, action: &str) -> Result<(), Status> {
        self.authz.check(client, action, Res::Hub, json!({}))
    }
}

#[tonic::async_trait]
impl Admin for Hub {
    async fn people(&self, request: Request<PeopleRequest>) -> Result<Response<PeopleResponse>, Status> {
        self.may_admin(&self.client(&request)?, "ManagePeople")?;
        let person = |p: people::Person| Person {
            name: p.name,
            role: p.role,
            owner: p.owner,
            created_ms: p.created_ms,
            created_by: p.created_by,
            offboarded_ms: p.offboarded_ms.unwrap_or_default(),
            offboarded_by: p.offboarded_by.unwrap_or_default(),
            passkeys: p.passkeys,
            last_signin_ms: p.last_signin_ms,
        };
        let people = people::people(self).await?.into_iter().map(person).collect();
        Ok(Response::new(PeopleResponse { people }))
    }

    async fn onboard(&self, request: Request<OnboardRequest>) -> Result<Response<OnboardResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePeople")?;
        let r = request.into_inner();
        people::onboard(self, &r.name, &r.role, &by(&client)).await?;
        Ok(Response::new(OnboardResponse {}))
    }

    async fn offboard(&self, request: Request<OffboardRequest>) -> Result<Response<OffboardResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePeople")?;
        let name = request.into_inner().name;
        if name == self.person(&client) {
            return Err(Status::failed_precondition("you cannot offboard yourself"));
        }
        people::offboard(self, &name, &by(&client)).await?;
        Ok(Response::new(OffboardResponse {}))
    }

    async fn invite(&self, request: Request<InviteRequest>) -> Result<Response<InviteResponse>, Status> {
        let client = self.client(&request)?;
        let Some(invite_request::Kind::Person(person)) = request.into_inner().kind else {
            return Err(Status::invalid_argument("name who the invite is for"));
        };
        let (link, expires_ms) = Hub::invite(self, &client, &person).await?;
        Ok(Response::new(InviteResponse { link, expires_ms }))
    }

    async fn credentials(&self, request: Request<CredentialsRequest>) -> Result<Response<CredentialsResponse>, Status> {
        self.may_admin(&self.client(&request)?, "ManageTokens")?;
        let credential = |c: people::Credential| Credential {
            id: c.id,
            kind: c.kind,
            name: c.name,
            person: c.person,
            app: c.app,
            from_file: c.bootstrap,
            created_ms: c.created_ms,
            created_by: c.created_by,
            revoked_ms: c.revoked_ms.unwrap_or_default(),
            revoked_by: c.revoked_by.unwrap_or_default(),
            device: c.device,
        };
        let credentials = people::credentials(self).await?.into_iter().map(credential).collect();
        Ok(Response::new(CredentialsResponse { credentials }))
    }

    async fn revoke_credential(
        &self,
        request: Request<RevokeCredentialRequest>,
    ) -> Result<Response<RevokeCredentialResponse>, Status> {
        let client = self.client(&request)?;
        let id = request.into_inner().id;
        // A person's own clients are theirs.
        match people::token_owner(&self.db, &id).await? {
            (people::Kind::Client, _, holder) => {
                self.authz.check(&client, "ManageClients", Res::Person(&holder), json!({}))?;
            }
            (people::Kind::Node, ..) => self.may_admin(&client, "ManageTokens")?,
        }
        people::revoke_token(self, &id, &by(&client)).await?;
        Ok(Response::new(RevokeCredentialResponse {}))
    }

    async fn add_account(&self, request: Request<AddAccountRequest>) -> Result<Response<AddAccountResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManageTokens")?;
        let r = request.into_inner();
        if !["", "anthropic"].contains(&r.provider.as_str()) {
            return Err(super::unsupported("provider", "this hub takes accounts of `anthropic` alone"));
        }
        crate::accounts::add(self, &r.name, &r.secret, &r.person, &by(&client)).await?;
        Ok(Response::new(AddAccountResponse {}))
    }

    async fn revoke_account(
        &self,
        request: Request<RevokeAccountRequest>,
    ) -> Result<Response<RevokeAccountResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManageTokens")?;
        crate::accounts::revoke(self, &request.into_inner().name, &by(&client)).await?;
        Ok(Response::new(RevokeAccountResponse {}))
    }

    async fn policies(&self, request: Request<PoliciesRequest>) -> Result<Response<PoliciesResponse>, Status> {
        self.may_admin(&self.client(&request)?, "ManagePolicies")?;
        let (bootstrap, bootstrap_source) = self.authz.bootstrap();
        let policy = |p: saarthi_proto::control::v1::Policy| Policy {
            id: p.id,
            text: p.text,
            updated_ms: p.updated_ms,
            updated_by: p.updated_by,
        };
        let stored = self.stored_policies().await?.into_iter().map(policy).collect();
        Ok(Response::new(PoliciesResponse { bootstrap, bootstrap_source, stored }))
    }

    async fn set_policy(&self, request: Request<SetPolicyRequest>) -> Result<Response<SetPolicyResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePolicies")?;
        let r = request.into_inner();
        self.store_policy(&r.id, &r.text, &client).await?;
        Ok(Response::new(SetPolicyResponse {}))
    }

    async fn delete_policy(
        &self,
        request: Request<DeletePolicyRequest>,
    ) -> Result<Response<DeletePolicyResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePolicies")?;
        self.remove_policy(&request.into_inner().id, &client).await?;
        Ok(Response::new(DeletePolicyResponse {}))
    }

    async fn try_policy(&self, request: Request<TryPolicyRequest>) -> Result<Response<TryPolicyResponse>, Status> {
        self.may_admin(&self.client(&request)?, "ManagePolicies")?;
        let r = request.into_inner();
        let context = match r.context_json.as_str() {
            "" => json!({}),
            text => serde_json::from_str(text).map_err(|e| Status::invalid_argument(format!("the context: {e}")))?,
        };
        let (principal, resource) = (r.principal.unwrap_or_default(), r.resource.unwrap_or_default());
        let (now, changed) = self.try_policies(
            (&principal.r#type, &principal.id),
            &r.action,
            (&resource.r#type, &resource.id),
            context,
            r.change.as_ref().map(|c| (&*c.id, c.text.as_deref())),
        )?;
        let trial = |t: crate::authz::Trial| try_policy_response::Trial {
            allowed: t.allowed,
            policies: t.reasons.into_iter().map(|(of, policy)| format!("{of}: {policy}")).collect(),
            errors: t.errors,
        };
        Ok(Response::new(TryPolicyResponse { now: Some(trial(now)), changed: changed.map(trial) }))
    }

    async fn refusals(&self, request: Request<RefusalsRequest>) -> Result<Response<RefusalsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let refusal = |(id, r): (i64, crate::authz::Refusal)| Refusal {
            id,
            time_ms: r.time_ms,
            principal: r.principal,
            action: r.action,
            resource: r.resource,
            reason: r.reason,
        };
        let refusals = Hub::refusals(self, &client, r.before, r.limit).await?;
        Ok(Response::new(RefusalsResponse { refusals: refusals.into_iter().map(refusal).collect() }))
    }

    async fn activity(&self, request: Request<ActivityRequest>) -> Result<Response<ActivityResponse>, Status> {
        self.may_admin(&self.client(&request)?, "ViewAudit")?;
        let used = self.used(now_ms()).await?;
        let caller = |c: super::super::Caller| Caller {
            launcher: c.launcher,
            person: c.person,
            last_ms: c.last_ms,
            last_call: c.last_call,
            address: c.address,
            open: c.open,
            launched: c.launched as u64,
            calls: c.calls.into_iter().map(|n| n as u32).collect(),
        };
        let callers = used.callers.into_iter().map(caller).collect();
        Ok(Response::new(ActivityResponse { first_hour_ms: used.first_hour_ms, callers }))
    }
}
