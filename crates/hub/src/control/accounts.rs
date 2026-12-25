//! The accounts, as clients see and set them.

use saarthi_proto::control::v1::Model;
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::accounts::Account;
use crate::authz::{Res, account_context};
use crate::node_service::Hub;

/// A model as `--model` takes it, the node's check (`/model`): an alias or an id, empty for
/// none.
fn valid_model(m: &str) -> bool {
    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-_.[]".contains(c))
}

impl Hub {
    pub(crate) fn has_account(&self, name: &str) -> Result<(), Status> {
        let has = self.accounts.get(name).is_some();
        has.then_some(()).ok_or_else(|| Status::not_found(format!("the hub has no account named {name}")))
    }

    fn sees_account(&self, client: &str, name: &str) -> bool {
        self.authz.allows(client, "ViewAccount", Res::Account(name), json!({}))
    }

    /// Those a client may see.
    pub(crate) async fn accounts_for(&self, client: &str) -> Result<Vec<Account>, Status> {
        let names: Vec<String> =
            self.accounts.names().into_iter().filter(|name| self.sees_account(client, name)).collect();
        self.db.accounts(&names).await.map_err(internal)
    }

    /// When its token expires, set by hand; none for a year after it was first seen.
    pub(crate) async fn set_expiry(&self, client: &str, name: &str, expires_ms: Option<i64>) -> Result<(), Status> {
        self.authz.check(client, "SetAccountExpiry", Res::Account(name), json!({}))?;
        self.has_account(name)?;
        self.db.set_account_expiry(name, expires_ms).await.map_err(internal)?;
        tracing::info!(%client, account = %name, ?expires_ms, "account expiry set");
        Ok(())
    }

    /// The model its sessions start on when none is picked; empty for the harness's own.
    pub(crate) async fn set_default_model(&self, client: &str, name: &str, model: &str) -> Result<(), Status> {
        self.authz.check(client, "SetAccountModel", Res::Account(name), json!({}))?;
        if !valid_model(model) {
            return Err(Status::invalid_argument(format!("not a model Claude Code takes: {model:?}")));
        }
        self.has_account(name)?;
        self.db.set_account_model(name, model).await.map_err(internal)?;
        tracing::info!(%client, account = %name, %model, "account default model set");
        Ok(())
    }

    /// The models an account can use (ADR-0093), of the first the client may see when none is named; whose they
    /// are.
    pub(crate) async fn models_of(&self, client: &str, name: String) -> Result<(String, Vec<Model>), Status> {
        let name = if name.is_empty() {
            let first = self.accounts.names().into_iter().find(|name| self.sees_account(client, name));
            first.ok_or_else(|| Status::not_found("the hub has no account this client may see"))?
        } else {
            self.authz.check(client, "ViewAccount", Res::Account(&name), json!({}))?;
            name
        };
        self.has_account(&name)?;
        let token = self.accounts.get(&name).unwrap_or_default();
        let models = self.claude_api.models(&name, &token).await.map_err(|e| {
            tracing::warn!(account = %name, error = %format!("{e:#}"), "could not list an account's models");
            Status::unavailable(format!("the Models API could not be asked: {e:#}"))
        })?;
        Ok((name, models))
    }

    /// The account a node's sessions run under when none is picked; empty for its own login.
    pub(crate) async fn set_usual_account(&self, client: &str, node: &str, name: &str) -> Result<(), Status> {
        self.authz.check(client, "SetDefaultAccount", Res::Node(node), account_context(name))?;
        if !name.is_empty() {
            self.has_account(name)?;
        }
        if !self.db.set_default_account(node, name).await.map_err(internal)? {
            return Err(Status::not_found("no such node"));
        }
        tracing::info!(%client, %node, account = %name, "default account set");
        self.show_node(node).await.map_err(internal)
    }
}
