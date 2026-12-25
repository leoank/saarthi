//! The machines, and what is reached on them.

use saarthi_proto::control::v1::{Node, Update, update};
use saarthi_proto::event::v1::HealthSample;
use saarthi_proto::node::v2::{CommandResult, KillShell, ListShells, SetKeepAwake, command::Action};
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::authz::Res;
use crate::node_service::Hub;

impl Hub {
    /// A node as clients see it: its record, and what its live link registered.
    pub(crate) async fn node_view(&self, row: crate::db::NodeRow) -> Node {
        let crate::db::NodeRow { id, name, version, last_seen_ms, default_account, tailnet, tailnet_peer, app } = row;
        let spawning = self.live.spawning(&id).await;
        let connected = spawning.is_some();
        let (spawn_roots, profiles) = spawning.unwrap_or_default();
        let services = self.live.services(&id).await.unwrap_or_default();
        let terminal = self.live.terminal(&id).await;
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

    /// Those a client may see.
    pub(crate) async fn nodes_for(&self, client: &str) -> Result<Vec<Node>, Status> {
        let mut nodes = Vec::new();
        for row in self.db.nodes().await.map_err(internal)? {
            if self.authz.allows(client, "ViewNode", Res::Node(&row.id), json!({})) {
                nodes.push(self.node_view(row).await);
            }
        }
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

    pub(crate) async fn health(&self, client: &str, node: &str, since_ms: i64) -> Result<Vec<HealthSample>, Status> {
        self.authz.check(client, "GetHealth", Res::Node(node), json!({}))?;
        self.db.health_since(node, since_ms).await.map_err(internal)
    }

    pub(crate) async fn keep_awake(&self, client: &str, node: &str, on: bool) -> Result<CommandResult, Status> {
        self.authz.check(client, "SetKeepAwake", Res::Node(node), json!({}))?;
        self.live.command(node, "", Action::SetKeepAwake(SetKeepAwake { on })).await
    }

    pub(crate) async fn shells(&self, client: &str, node: &str) -> Result<CommandResult, Status> {
        self.authz.check(client, "ListShells", Res::Node(node), json!({}))?;
        self.live.command(node, "", Action::ListShells(ListShells {})).await
    }

    pub(crate) async fn end_shell(&self, client: &str, node: &str, shell: String) -> Result<CommandResult, Status> {
        self.authz.set_shell(node, &shell).map_err(internal)?;
        self.authz.check(client, "KillShell", Res::Shell { node, id: &shell }, json!({}))?;
        self.live.command(node, "", Action::KillShell(KillShell { shell_id: shell })).await
    }
}
