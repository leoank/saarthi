use saarthi_harness::{MESSAGES, Origin, named, wire};
use saarthi_proto::control::v2::nodes_server::Nodes;
use saarthi_proto::control::v2::*;
use saarthi_proto::node::v2::open_tunnel::What;
use saarthi_proto::node::v2::{tunnel_down, tunnel_up};
use serde_json::json;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status, Streaming};

use super::super::Stream_;
use super::{called, done};
use crate::authz::{Res, account_context, spawn_context};
use crate::db::{CLAUDE, NodeRow};
use crate::live::Offers;
use crate::node_service::Hub;
use crate::tunnel::Opened;
use crate::who::Who;

impl Hub {
    /// A node as `client` is told of it, with what this one may do there now.
    pub(super) async fn node_for(&self, client: &Who, row: NodeRow) -> Node {
        let offers = self.live.offers(&row.id).await;
        let connected = offers.is_some();
        let Offers { spawn_roots, profiles, harnesses, services, terminal } = offers.unwrap_or_default();
        let usual = self.db.default_accounts(&row.id).await.unwrap_or_default();
        // One that an admin set may be nobody's that this client knows of.
        let seen = |name: &str| match name {
            name if !name.is_empty() && !self.views_account(client, name) => String::new(),
            name => called(name.into()),
        };
        // Whether there is an account that this client may pick for it here.
        let has_one = |name: &str| {
            crate::control::accounts::knows_servers(&row.version)
                && self.accounts.names().iter().any(|a| self.goes_under(name, a) && self.views_account(client, a))
        };
        let harness = |name: String| Harness {
            account: seen(match name.as_str() {
                CLAUDE => &row.default_account,
                name => usual.get(name).map(String::as_str).unwrap_or_default(),
            }),
            caps: named(&name).map(|h| wire::caps(&h.caps(Origin::Spawned))),
            own_login: named(&name).is_some_and(|h| !h.takes(MESSAGES, "oauth-token")) && !has_one(&name),
            only_boxed: named(&name).is_some_and(|h| h.only_boxed()),
            modes: named(&name).into_iter().flat_map(|h| h.starts_in()).map(|m| m.to_string()).collect(),
            name,
        };
        // A session knows its machine by its name, and where it may start another as it is itself.
        if let Who::Session { .. } = client {
            let can = if connected && !spawn_roots.is_empty() { vec![NodeAct::Start.into()] } else { Vec::new() };
            let harnesses = harnesses.into_iter().map(harness).collect();
            return Node { id: row.id, name: row.name, connected, spawn_roots, harnesses, can, ..Default::default() };
        }
        let allows = |action, context| self.authz.allows(client, action, Res::Node(&row.id), context);
        let starts =
            !spawn_roots.is_empty() && allows("Spawn", spawn_context(&row.id, "", &row.default_account, "", ""));
        let can = [
            (NodeAct::Start, starts),
            (NodeAct::Shell, terminal && allows("Terminal", json!({}))),
            (NodeAct::Service, !services.is_empty() && allows("ServiceRequest", json!({}))),
            (NodeAct::KeepAwake, connected && allows("SetKeepAwake", json!({}))),
            (NodeAct::Trust, !spawn_roots.is_empty() && allows("TrustFolder", json!({}))),
            (NodeAct::SetAccount, allows("SetDefaultAccount", account_context(&row.default_account))),
        ];
        let profile = |p: saarthi_proto::event::v1::LaunchProfile| Profile {
            name: p.name,
            description: p.description,
            sandboxed: p.sandboxed,
            network: p.network,
            nix: p.nix,
            audit: p.audit,
        };
        Node {
            connected,
            over: !connected && self.has_no_way_in(&row.name),
            last_seen_ms: row.last_seen_ms,
            spawn_roots,
            profiles: profiles.into_iter().map(profile).collect(),
            harnesses: harnesses.into_iter().map(harness).collect(),
            services,
            can: can.into_iter().filter(|(_, may)| *may).map(|(act, _)| act.into()).collect(),
            account: seen(&row.default_account),
            id: row.id,
            name: row.name,
            version: row.version,
            tailnet: row.tailnet,
            tailnet_peer: row.tailnet_peer,
            app: row.app,
        }
    }
}

/// What a node's tunnel brings, as `part` takes it out; why it failed is the call's failure.
fn answers<T: 'static>(up: Opened, part: fn(tunnel_up::Body) -> Option<T>) -> Stream_<T> {
    Box::pin(up.filter_map(move |m| match m {
        Ok(tunnel_up::Body::Failed(why)) => Some(Err(Status::failed_precondition(why))),
        Ok(m) => part(m).map(Ok),
        Err(e) => Some(Err(e)),
    }))
}

/// What a client sends after it has opened something.
fn more<T: Send + 'static>(
    inbound: Streaming<T>,
    part: fn(T) -> tunnel_down::Body,
) -> impl Stream<Item = Result<tunnel_down::Body, Status>> + Send + Unpin + 'static {
    inbound.map(move |m| m.map(part))
}

fn first() -> Status {
    Status::invalid_argument("the first message says what to open")
}

#[tonic::async_trait]
impl Nodes for Hub {
    async fn list(&self, request: Request<ListNodesRequest>) -> Result<Response<ListNodesResponse>, Status> {
        let client = self.client(&request)?;
        let mut nodes = Vec::new();
        for row in self.nodes_for(&client).await? {
            nodes.push(self.node_for(&client, row).await);
        }
        Ok(Response::new(ListNodesResponse { nodes }))
    }

    async fn health(&self, request: Request<HealthRequest>) -> Result<Response<HealthResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let samples = Hub::health(self, &client, &self.node_called(&client, &r.node).await?, r.since_ms).await?;
        let sample = |s: saarthi_proto::event::v1::HealthSample| Sample {
            time_ms: s.time_ms,
            metrics: s.metrics.into_iter().map(|m| (m.name, m.value)).collect(),
        };
        Ok(Response::new(HealthResponse { samples: samples.into_iter().map(sample).collect() }))
    }

    async fn set(&self, request: Request<SetNodeRequest>) -> Result<Response<SetNodeResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.node_called(&client, &r.node).await?;
        let note = match r.change {
            Some(set_node_request::Change::KeepAwake(on)) => done(self.keep_awake(&client, &node, on).await)?.note,
            Some(set_node_request::Change::Account(name)) => {
                let name = self
                    .account_picked(&client, name)?
                    .ok_or_else(|| Status::invalid_argument("name an account, or `local`"))?;
                self.set_usual_account(&client, &node, &r.harness, &name).await?;
                String::new()
            }
            None => return Err(Status::invalid_argument("nothing to set")),
        };
        Ok(Response::new(SetNodeResponse { note }))
    }

    async fn look_at_folder(&self, request: Request<LookAtFolderRequest>) -> Result<Response<Folder>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.node_called(&client, &r.node).await?;
        let folder = done(self.folder(&client, &node, (r.cwd, r.harness), None).await)?.folder;
        Ok(Response::new(folder.unwrap_or_default()))
    }

    async fn trust_folder(&self, request: Request<TrustFolderRequest>) -> Result<Response<Folder>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let node = self.node_called(&client, &r.node).await?;
        let folder = done(self.folder(&client, &node, (r.cwd, r.harness), Some(r.seen)).await)?.folder;
        Ok(Response::new(folder.unwrap_or_default()))
    }

    async fn shells(&self, request: Request<ShellsRequest>) -> Result<Response<ShellsResponse>, Status> {
        let client = self.client(&request)?;
        let node = self.node_called(&client, &request.into_inner().node).await?;
        let shells = done(Hub::shells(self, &client, &node).await)?.shells;
        let shell = |s: saarthi_proto::shells::v1::Shell| Shell {
            id: s.id,
            started_ms: s.started_ms,
            clients: s.clients,
            size: Some(Size { cols: s.cols, rows: s.rows, ..Default::default() }),
            title: s.title,
        };
        Ok(Response::new(ShellsResponse { shells: shells.into_iter().map(shell).collect() }))
    }

    async fn kill_shell(&self, request: Request<KillShellRequest>) -> Result<Response<KillShellResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        done(self.end_shell(&client, &self.node_called(&client, &r.node).await?, r.shell).await)?;
        Ok(Response::new(KillShellResponse {}))
    }

    type TerminalStream = Stream_<TerminalDown>;

    async fn terminal(
        &self,
        request: Request<Streaming<TerminalUp>>,
    ) -> Result<Response<Self::TerminalStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let Some(terminal_up::Body::Open(open)) = inbound.message().await?.and_then(|m| m.body) else {
            return Err(first());
        };
        let node = self.node_called(&client, &open.node).await?;
        let down = more(inbound, tunnel_down::Body::Terminal);
        let up = crate::tunnel::open(self, &client, &node, What::Terminal(open), down).await?;
        Ok(Response::new(answers(up, |m| match m {
            tunnel_up::Body::Terminal(t) => Some(t),
            _ => None,
        })))
    }

    type ExecStream = Stream_<ExecDown>;

    async fn exec(&self, request: Request<Streaming<ExecUp>>) -> Result<Response<Self::ExecStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let Some(exec_up::Body::Open(open)) = inbound.message().await?.and_then(|m| m.body) else {
            return Err(first());
        };
        let node = self.node_called(&client, &open.node).await?;
        let down = more(inbound, tunnel_down::Body::Exec);
        let up = crate::tunnel::open(self, &client, &node, What::Exec(open), down).await?;
        Ok(Response::new(answers(up, |m| match m {
            tunnel_up::Body::Exec(e) => Some(e),
            _ => None,
        })))
    }

    type ServiceStream = Stream_<ServiceDown>;

    async fn service(&self, request: Request<Streaming<ServiceUp>>) -> Result<Response<Self::ServiceStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let Some(service_up::Body::Open(open)) = inbound.message().await?.and_then(|m| m.body) else {
            return Err(first());
        };
        let node = self.node_called(&client, &open.node).await?;
        let down = more(inbound, tunnel_down::Body::Service);
        let up = crate::tunnel::open(self, &client, &node, What::Service(open), down).await?;
        Ok(Response::new(answers(up, |m| match m {
            tunnel_up::Body::Service(s) => Some(s),
            _ => None,
        })))
    }
}
