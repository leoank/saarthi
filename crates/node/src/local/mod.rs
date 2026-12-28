//! The node answers for its own sessions while the hub is away (ADR-0109, 8): the part of control v2 that is a machine's
//! to answer, over the machine's own socket alone. Whoever asks is the machine's user, and what they get is what that user
//! could do there without saarthi, on the machine's own way to the provider. What only the hub knows or decides, it is
//! refused and not guessed: an account of the hub's, and with it every quota; which account is usual here; how a session is
//! held of which this node does not know; labels, drafts, other machines.
//!
//! No policy is asked, as the hub has them. The record says afterwards what was begun here and who decided what.

mod read;
mod sessions;
mod watch;

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use saarthi_harness::{MESSAGES, Origin, wire};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v1::{self, PendingKind, PendingRequest, resolution};
use saarthi_proto::event::v2::{RequestClosed, RequestKind};
use saarthi_proto::failure::{fail, of};
use saarthi_proto::node::v2::{AnswerQuestion, Command, CommandResult, command::Action};
use tokio_stream::Stream;
use tonic::service::Routes;
use tonic::{Request, Response, Status};

use crate::commands::Commands;
use crate::hub_client::HubClient;
use crate::link::Parts;

type Answer<T> = Result<Response<T>, Status>;
type Stream_<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

/// The machine itself, as a profile.
const HOST: &str = "host";
/// The machine's own login, as an account.
const LOCAL: &str = "local";

#[derive(Clone)]
pub(crate) struct Local {
    pub parts: Arc<Parts>,
    pub commands: Arc<Commands>,
    pub hub: Arc<HubClient>,
}

/// What it answers, by service; the rest needs the hub.
pub(crate) fn answers(path: &str) -> bool {
    ["Hub/Hello", "Sessions/", "Requests/", "Watch/", "Nodes/List", "Nodes/Health"]
        .iter()
        .any(|of| path.strip_prefix("/saarthi.control.v2.").is_some_and(|call| call.starts_with(of)))
}

/// What a call asks for that this node has not.
pub(crate) fn its_own(path: &str) -> &'static str {
    let service = path.strip_prefix("/saarthi.control.").and_then(|p| p.split_once(['.', '/'])).map(|(_, call)| call);
    let of = |name: &str| service.is_some_and(|s| s.starts_with(name));
    match () {
        () if of("Accounts/") => "accounts are its own",
        () if of("Quotas/") => "quotas are its own",
        () if of("Stats/") => "statistics are its own",
        () if of("Labels/") => "labels are its own",
        () if of("Notifications/") => "notifications come from it",
        () if of("Nodes/") => "it reaches the machines",
        // Of v1, which `saarthi ctl`, `connect` and `cp` speak.
        () => "this command needs it. `saarthi ls`, `start`, `send`, `allow` and `show` work on this machine meanwhile",
    }
}

/// What cannot be had without the hub.
pub(crate) fn away(why: impl std::fmt::Display) -> Status {
    fail(format!("the hub is away: {why}"), Why::Away(Away { hub: true, node: String::new() }))
}

/// The launcher of that name, as control v2 says who did something.
fn client(name: &str) -> String {
    if name.is_empty() { String::new() } else { format!("client:{name}") }
}

fn by_launcher(closed: RequestClosed) -> RequestClosed {
    RequestClosed { by: client(&closed.by), ..closed }
}

/// What a command came to, or why it did not.
fn done(result: CommandResult) -> Result<CommandResult, Status> {
    if let Some(Why::Closed(closed)) = result.failure.as_ref().and_then(|f| f.why.clone()) {
        return Err(fail(result.error, Why::Closed(by_launcher(closed))));
    }
    of(&result).map_or(Ok(result), Err)
}

impl Local {
    pub fn routes(self) -> Routes {
        Routes::new(hub_server::HubServer::new(self.clone()))
            .add_service(sessions_server::SessionsServer::new(self.clone()))
            .add_service(requests_server::RequestsServer::new(self.clone()))
            .add_service(watch_server::WatchServer::new(self.clone()))
            .add_service(nodes_server::NodesServer::new(self))
    }

    /// The machine's client, by whom the hub has it that what is asked here was done.
    fn launcher(&self) -> String {
        client(&self.hub.name().unwrap_or_default())
    }

    /// Has something done as a command of the hub's is.
    async fn act(&self, id: String, session: &str, action: Action) -> Result<CommandResult, Status> {
        let by = self.hub.name().unwrap_or_default();
        let cmd = Command { id, session_id: session.into(), by, action: Some(action), ..Default::default() };
        done(self.commands.ask(cmd, HashMap::new()).await)
    }

    async fn do_once(&self, session: &str, action: Action) -> Result<CommandResult, Status> {
        self.act(uuid::Uuid::new_v4().simple().to_string(), session, action).await
    }

    /// Whether a machine that is named is this one.
    fn here(&self, node: &str) -> Result<(), Status> {
        let is = node.is_empty() || node == self.hub.node() || Some(node) == self.hub.name().as_deref();
        if is { Ok(()) } else { Err(away(format!("{node} is another machine"))) }
    }

    async fn request(&self, p: PendingRequest) -> OpenRequest {
        let harness = self.parts.sessions.harness_of(&p.session_id).await;
        let input = serde_json::from_str(&p.tool_input_json).unwrap_or_default();
        OpenRequest {
            session: self.parts.sessions.outbox().ids().id(&p.session_id),
            kind: match p.kind() {
                PendingKind::Permission => RequestKind::Permission,
                PendingKind::Question => RequestKind::Question,
                PendingKind::Unspecified => RequestKind::Unspecified,
            }
            .into(),
            id: p.id,
            tool: Some(wire::tool(&harness.shown(&p.tool_name, &input))),
            call: Some(wire::call(harness.asks(&p.tool_name, &input))),
            tool_name: p.tool_name,
            input_json: p.tool_input_json,
            created_ms: p.created_ms,
            can_resolve: true,
            asked_by: String::new(),
            person: self.hub.person(),
        }
    }

    fn node(&self) -> Node {
        let spawner = &self.parts.spawner;
        let harness = |name: String| {
            let harness = self.parts.sessions.harness_called(&name).ok()?;
            let modes = harness.starts_in().iter().map(|m| m.to_string()).collect();
            let own_login = !harness.takes(MESSAGES, "oauth-token");
            let caps = Some(wire::caps(&harness.caps(Origin::Spawned)));
            Some(Harness { name, caps, modes, own_login, only_boxed: harness.only_boxed(), ..Default::default() })
        };
        let profile = |p: v1::LaunchProfile| Profile {
            name: p.name,
            description: p.description,
            sandboxed: p.sandboxed,
            network: p.network,
            nix: p.nix,
            audit: p.audit,
        };
        let spawn_roots = spawner.roots();
        Node {
            id: self.hub.node(),
            name: self.hub.name().unwrap_or_default(),
            version: env!("CARGO_PKG_VERSION").into(),
            connected: true,
            last_seen_ms: crate::outbox::now_ms(),
            can: if spawn_roots.is_empty() { Vec::new() } else { vec![NodeAct::Start.into()] },
            spawn_roots,
            profiles: spawner.launch_profiles().into_iter().map(profile).collect(),
            harnesses: self.parts.sessions.harnesses().into_iter().filter_map(harness).collect(),
            // Which account is usual here, and what clients reach through the hub, are the hub's.
            ..Default::default()
        }
    }
}

#[tonic::async_trait]
impl hub_server::Hub for Local {
    async fn hello(&self, _: Request<HelloRequest>) -> Answer<HelloResponse> {
        let you =
            You { launcher: self.launcher(), person: self.hub.person(), node: self.hub.node(), ..Default::default() };
        Ok(Response::new(HelloResponse {
            version: env!("CARGO_PKG_VERSION").into(),
            revision: REVISION,
            oldest: 1,
            hub_away: true,
            hub_refuses: matches!(
                *self.parts.sessions.outbox().hub().borrow(),
                crate::outbox::Hub::Away { refused: true, .. }
            ),
            hub_said: self.hub.refusal(),
            you: Some(you),
        }))
    }

    async fn invited(&self, _: Request<InvitedRequest>) -> Answer<InvitedResponse> {
        Err(away("an invite is the hub's"))
    }

    async fn redeem(&self, _: Request<RedeemRequest>) -> Answer<RedeemResponse> {
        Err(away("an invite is the hub's"))
    }
}

#[tonic::async_trait]
impl requests_server::Requests for Local {
    async fn list(&self, r: Request<ListRequestsRequest>) -> Answer<ListRequestsResponse> {
        let filter = r.into_inner().filter.unwrap_or_default();
        self.can_judge(&filter)?;
        let sessions = self.sessions().await;
        let mut requests = Vec::new();
        for p in self.parts.pending.snapshot().await {
            let request = self.request(p).await;
            if sessions.iter().any(|s| s.id == request.session && self.keeps(&filter, s)) {
                requests.push(request);
            }
        }
        requests.sort_by_key(|r| r.created_ms);
        Ok(Response::new(ListRequestsResponse { requests }))
    }

    async fn resolve(&self, r: Request<ResolveRequest>) -> Answer<ResolveResponse> {
        use resolve_request::{Decision as How, Which};
        let r = r.into_inner();
        let picks = |(question, p): (String, Picks)| (question, v1::AnswerValue { values: p.values });
        let answers = |a: Answers| v1::Answers { answers: a.answers.into_iter().map(picks).collect() };
        let result = match (r.which, r.decision) {
            (Some(Which::Session(id)), Some(How::Answers(a))) => {
                self.own(&id)?;
                self.do_once(&id, Action::AnswerQuestion(AnswerQuestion { answers: Some(answers(a)) })).await?
            }
            (Some(Which::Request(id)), Some(how)) => {
                let decision = match how {
                    How::Allow(_) => resolution::Decision::Allow(Default::default()),
                    How::Deny(d) => resolution::Decision::Deny(v1::Deny { message: d.message }),
                    How::Answers(a) => resolution::Decision::Answers(answers(a)),
                    How::Withdraw(_) => return Err(away("an app's question is the hub's")),
                };
                let resolution = v1::Resolution { pending_id: id, decision: Some(decision) };
                self.do_once("", Action::Resolve(resolution)).await?
            }
            (Some(Which::Session(_)), _) => {
                return Err(Status::invalid_argument("a session's question is answered; a request is named by its id"));
            }
            _ => return Err(Status::invalid_argument("say which request, and what is decided")),
        };
        Ok(Response::new(ResolveResponse { note: result.note }))
    }
}

#[tonic::async_trait]
impl nodes_server::Nodes for Local {
    async fn list(&self, _: Request<ListNodesRequest>) -> Answer<ListNodesResponse> {
        Ok(Response::new(ListNodesResponse { nodes: vec![self.node()] }))
    }

    async fn health(&self, r: Request<HealthRequest>) -> Answer<HealthResponse> {
        let r = r.into_inner();
        self.here(&r.node)?;
        let sample = |s: v1::HealthSample| Sample {
            time_ms: s.time_ms,
            metrics: s.metrics.into_iter().map(|m| (m.name, m.value)).collect(),
        };
        let samples = self.parts.sessions.outbox().heard().health(r.since_ms);
        Ok(Response::new(HealthResponse { samples: samples.into_iter().map(sample).collect() }))
    }

    async fn set(&self, _: Request<SetNodeRequest>) -> Answer<SetNodeResponse> {
        Err(away("a machine's settings are the hub's"))
    }

    // Whoever asks here may be any program of the machine's user, an agent too, and a folder is a person's to trust.
    async fn look_at_folder(&self, _: Request<LookAtFolderRequest>) -> Answer<Folder> {
        Err(away("a folder is trusted through it, or in the harness at a terminal"))
    }

    async fn trust_folder(&self, _: Request<TrustFolderRequest>) -> Answer<Folder> {
        Err(away("a folder is trusted through it, or in the harness at a terminal"))
    }

    async fn shells(&self, _: Request<ShellsRequest>) -> Answer<ShellsResponse> {
        Err(away("shells are reached through it"))
    }

    async fn kill_shell(&self, _: Request<KillShellRequest>) -> Answer<KillShellResponse> {
        Err(away("shells are reached through it"))
    }

    type TerminalStream = Stream_<TerminalDown>;
    async fn terminal(&self, _: Request<tonic::Streaming<TerminalUp>>) -> Answer<Self::TerminalStream> {
        Err(away("shells are reached through it"))
    }

    type ExecStream = Stream_<ExecDown>;
    async fn exec(&self, _: Request<tonic::Streaming<ExecUp>>) -> Answer<Self::ExecStream> {
        Err(away("commands go through it"))
    }

    type ServiceStream = Stream_<ServiceDown>;
    async fn service(&self, _: Request<tonic::Streaming<ServiceUp>>) -> Answer<Self::ServiceStream> {
        Err(away("services are reached through it"))
    }
}
