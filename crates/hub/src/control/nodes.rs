//! The machines, and what is reached on them.

use saarthi_proto::control::v1::{Node, Update, update};
use saarthi_proto::event::v1::HealthSample;
use saarthi_proto::ids::is_id;
use saarthi_proto::node::v2::{
    CommandResult, KillShell, ListShells, LookAtFolder, SetKeepAwake, TrustFolder, command::Action,
};
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::authz::Res;
use crate::db::NodeRow;
use crate::live::Offers;
use crate::node_service::Hub;
use crate::who::Who;

impl Hub {
    /// A node as clients see it: its record, and what its live link registered.
    pub(crate) async fn node_view(&self, row: crate::db::NodeRow) -> Node {
        let crate::db::NodeRow { id, name, version, last_seen_ms, default_account, tailnet, tailnet_peer, app } = row;
        let offers = self.live.offers(&id).await;
        let connected = offers.is_some();
        let Offers { spawn_roots, profiles, services, terminal, .. } = offers.unwrap_or_default();
        Node {
            id,
            name,
            version,
            connected,
            last_seen_ms,
            spawn_roots,
            profiles,
            default_claude_token: default_account,
            tailnet,
            tailnet_peer,
            services,
            terminal,
            app,
        }
    }

    /// Whether a node of this name could not link: its credential is over, or the app's whose own it is.
    pub(crate) fn has_no_way_in(&self, name: &str) -> bool {
        match crate::apps::of_node(name) {
            Some(app) => !self.app_tokens.names().iter().any(|a| a == app),
            None => !self.node_tokens.names().iter().any(|n| n == name),
        }
    }

    /// Those a client may see.
    pub(crate) async fn nodes_for(&self, client: &Who) -> Result<Vec<NodeRow>, Status> {
        let mut nodes = self.db.nodes().await.map_err(internal)?;
        nodes.retain(|n| self.authz.allows(client, "ViewNode", Res::Node(&n.id), json!({})));
        Ok(nodes)
    }

    /// Tells everyone watching how a node is now.
    pub(crate) async fn show_node(&self, node: &str) -> anyhow::Result<()> {
        if let Some(row) = self.db.node(node).await? {
            let node = self.node_view(row).await;
            self.live.publish(Update { body: Some(update::Body::Node(node)) });
        }
        Ok(())
    }

    pub(crate) async fn health(&self, client: &Who, node: &str, since_ms: i64) -> Result<Vec<HealthSample>, Status> {
        self.authz.check(client, "GetHealth", Res::Node(node), json!({}))?;
        self.db.health_since(node, since_ms).await.map_err(internal)
    }

    pub(crate) async fn keep_awake(&self, client: &Who, node: &str, on: bool) -> Result<CommandResult, Status> {
        self.authz.check(client, "SetKeepAwake", Res::Node(node), json!({}))?;
        self.ask(node, "", Action::SetKeepAwake(SetKeepAwake { on })).await
    }

    /// What a directory on a node would have a session run, and how it is trusted; with `seen`, once that is trusted, or with an
    /// empty one is not any more (ADR-0114). To look is the right to trust: it shows what is in the files of whoever's machine
    /// it is.
    pub(crate) async fn folder(
        &self,
        client: &Who,
        node: &str,
        (cwd, harness): (String, String),
        seen: Option<String>,
    ) -> Result<CommandResult, Status> {
        self.authz.check(client, "TrustFolder", Res::Node(node), json!({}))?;
        let action = match seen {
            Some(seen) => Action::TrustFolder(TrustFolder { cwd, harness, seen }),
            None => Action::LookAtFolder(LookAtFolder { cwd, harness }),
        };
        let result = self.away(node, self.live.decide(node, "", action, &client.launcher()).await).await?;
        self.by_its_name(node, result).await
    }

    pub(crate) async fn shells(&self, client: &Who, node: &str) -> Result<CommandResult, Status> {
        self.authz.check(client, "ListShells", Res::Node(node), json!({}))?;
        let mut listed = self.ask(node, "", Action::ListShells(ListShells {})).await?;
        listed.shells.retain(|s| is_id(&s.id));
        Ok(listed)
    }

    pub(crate) async fn end_shell(&self, client: &Who, node: &str, shell: String) -> Result<CommandResult, Status> {
        self.authz.set_shell(node, &shell).map_err(internal)?;
        self.authz.check(client, "KillShell", Res::Shell { node, id: &shell }, json!({}))?;
        self.ask(node, "", Action::KillShell(KillShell { shell_id: shell })).await
    }
}
