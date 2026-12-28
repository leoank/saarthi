use saarthi_proto::control::v2::admin_server::Admin;
use saarthi_proto::control::v2::*;
use serde_json::json;
use tonic::{Request, Response, Status};

use crate::authz::Res;
use crate::invites::{For, Made, Wanted};
use crate::node_service::{Hub, now_ms};
use crate::people;
use crate::who::Who;

impl Hub {
    fn may_admin(&self, client: &Who, action: &str) -> Result<(), Status> {
        self.authz.check(client, action, Res::Hub, json!({}))
    }

    /// Whether somebody may revoke a credential: a person's own are theirs, a machine's that they added too.
    pub(crate) async fn may_revoke(&self, who: &Who, id: &str) -> Result<(), Status> {
        let (kind, _, holder) = people::token_owner(&self.db, id).await?;
        let own = kind != people::Kind::Node || holder == who.person();
        let may = match own {
            true => self.authz.check(who, "ManageClients", Res::Person(&holder), json!({})),
            false => self.may_admin(who, "ManageTokens"),
        };
        // Another's is not there for them, in the words for one that is not.
        may.map_err(|_| Status::not_found("no such token"))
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
        people::onboard(self, &r.name, &r.role, &client.principal().to_string()).await?;
        Ok(Response::new(OnboardResponse {}))
    }

    async fn offboard(&self, request: Request<OffboardRequest>) -> Result<Response<OffboardResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePeople")?;
        let name = request.into_inner().name;
        if name == client.person() {
            return Err(Status::failed_precondition("you cannot offboard yourself"));
        }
        people::offboard(self, &name, &client.principal().to_string()).await?;
        Ok(Response::new(OffboardResponse {}))
    }

    async fn invite(&self, request: Request<InviteRequest>) -> Result<Response<InviteResponse>, Status> {
        use invite_request::Kind;
        let who = self.client(&request)?;
        let r = request.into_inner();
        let mut wanted = Wanted {
            kind: For::Client,
            person: String::new(),
            name: String::new(),
            device: String::new(),
            replace: false,
            for_ms: i64::from(r.minutes) * 60_000,
            tailnet: r.tailnet,
            address: r.address,
            grant: Grant::default(),
        };
        match r.kind {
            Some(Kind::Person(person)) => {
                let (link, expires_ms) = Hub::invite(self, &who, &person).await?;
                return Ok(Response::new(InviteResponse { link, expires_ms, id: String::new() }));
            }
            Some(Kind::Client(d)) => (wanted.person, wanted.name, wanted.device) = (d.person, d.name, d.device),
            Some(Kind::Machine(m)) => {
                (wanted.kind, wanted.person, wanted.name, wanted.replace) = (For::Machine, m.person, m.name, m.replace);
            }
            Some(Kind::App(a)) => {
                (wanted.kind, wanted.person, wanted.name) = (For::App, a.person, a.name);
                wanted.grant = a.grant.unwrap_or_default();
            }
            None => return Err(Status::invalid_argument("name who the invite is for")),
        }
        let Made { id, link, expires_ms } = self.make_invite(&who, wanted).await?;
        Ok(Response::new(InviteResponse { link, expires_ms, id }))
    }

    async fn invites(&self, request: Request<InvitesRequest>) -> Result<Response<InvitesResponse>, Status> {
        let invites = self.invites_for(&self.client(&request)?).await?;
        Ok(Response::new(InvitesResponse { invites }))
    }

    async fn withdraw(&self, request: Request<WithdrawRequest>) -> Result<Response<WithdrawResponse>, Status> {
        let who = self.client(&request)?;
        self.withdraw_invite(&who, &request.into_inner().id).await?;
        Ok(Response::new(WithdrawResponse {}))
    }

    async fn apps(&self, request: Request<AppsRequest>) -> Result<Response<AppsResponse>, Status> {
        let apps = self.apps_for(&self.client(&request)?).await?;
        Ok(Response::new(AppsResponse { apps }))
    }

    async fn set_grant(&self, request: Request<SetGrantRequest>) -> Result<Response<App>, Status> {
        let who = self.client(&request)?;
        let r = request.into_inner();
        Hub::set_grant(self, &who, &r.id, &r.grant.unwrap_or_default()).await.map(Response::new)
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
            invite: c.invite,
            machine: c.machine,
            waits: c.waits,
        };
        let credentials = people::credentials(self).await?.into_iter().map(credential).collect();
        Ok(Response::new(CredentialsResponse { credentials }))
    }

    async fn revoke_credential(
        &self,
        request: Request<RevokeCredentialRequest>,
    ) -> Result<Response<RevokeCredentialResponse>, Status> {
        let client = self.client(&request)?;
        let RevokeCredentialRequest { id, invited } = request.into_inner();
        self.may_revoke(&client, &id).await?;
        let left = people::revoke_token(self, &id, invited, &client.recorded()).await?;
        Ok(Response::new(RevokeCredentialResponse { left }))
    }

    async fn add_account(&self, request: Request<AddAccountRequest>) -> Result<Response<AddAccountResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManageTokens")?;
        let r = request.into_inner();
        if let Err(why) =
            self.servers.offers(&r.provider).or_else(|e| if r.provider.is_empty() { Ok(()) } else { Err(e) })
        {
            return Err(super::unsupported("provider", &why));
        }
        crate::accounts::add(self, &r.name, &r.provider, &r.secret, &r.person, &client.principal().to_string()).await?;
        Ok(Response::new(AddAccountResponse {}))
    }

    async fn revoke_account(
        &self,
        request: Request<RevokeAccountRequest>,
    ) -> Result<Response<RevokeAccountResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManageTokens")?;
        crate::accounts::revoke(self, &request.into_inner().name, &client.principal().to_string()).await?;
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
        Ok(Response::new(PoliciesResponse { always: crate::authz::ALWAYS.into(), bootstrap, bootstrap_source, stored }))
    }

    async fn set_policy(&self, request: Request<SetPolicyRequest>) -> Result<Response<SetPolicyResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePolicies")?;
        let r = request.into_inner();
        self.store_policy(&r.id, &r.text, &client.to_string()).await?;
        Ok(Response::new(SetPolicyResponse {}))
    }

    async fn delete_policy(
        &self,
        request: Request<DeletePolicyRequest>,
    ) -> Result<Response<DeletePolicyResponse>, Status> {
        let client = self.client(&request)?;
        self.may_admin(&client, "ManagePolicies")?;
        self.remove_policy(&request.into_inner().id, &client.to_string()).await?;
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
