//! The accounts, as clients see and set them.

use saarthi_proto::control::v1::Model;
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::accounts::Account;
use crate::authz::{Res, account_context};
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// A model as `--model` takes it, the node's check (`/model`): an alias or an id, empty for
/// none.
fn valid_model(m: &str) -> bool {
    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-_.[]".contains(c))
}

fn no_account(name: &str) -> Status {
    Status::not_found(format!("the hub has no account named {name}"))
}

impl Hub {
    /// Accounts as anybody is told of them. The windows of one with a quota are as the relay heard them, by which the
    /// quotas are held, so that there are no two numbers for one window.
    pub(crate) async fn accounts_now(&self, names: &[String]) -> Result<Vec<Account>, Status> {
        let mut all = self.db.accounts(names).await.map_err(internal)?;
        for a in &mut all {
            a.windows = self.quotas.as_counted(&a.name, a.windows.take(), now_ms());
        }
        Ok(all)
    }

    pub(crate) fn has_account(&self, name: &str) -> Result<(), Status> {
        self.accounts.get(name).map(|_| ()).ok_or_else(|| no_account(name))
    }

    /// An account that `client` may see; of another it is not told that it is there.
    pub(crate) fn sees_account(&self, client: &Who, name: &str) -> Result<(), Status> {
        self.has_account(name).and_then(|()| match self.views_account(client, name) {
            true => Ok(()),
            false => Err(no_account(name)),
        })
    }

    pub(crate) fn views_account(&self, client: &Who, name: &str) -> bool {
        self.authz.allows(client, "ViewAccount", Res::Account(name), json!({}))
    }

    /// Those a client may see.
    pub(crate) async fn accounts_for(&self, client: &Who) -> Result<Vec<Account>, Status> {
        let names: Vec<String> =
            self.accounts.names().into_iter().filter(|name| self.views_account(client, name)).collect();
        let mut all = self.accounts_now(&names).await?;
        // With whom else it is shared is no business of one that it is shared with.
        all.iter_mut().filter(|a| !self.authz.knows_all(client, &a.name)).for_each(|a| a.shared_with.clear());
        Ok(all)
    }

    /// Shares an account with a person, or no more.
    pub(crate) async fn share_account(&self, client: &Who, name: &str, person: &str, ends: bool) -> Result<(), Status> {
        self.sees_account(client, name)?;
        self.authz.check(client, "ShareAccount", Res::Account(name), json!({}))?;
        crate::accounts::share(self, name, person, ends, &client.recorded()).await
    }

    /// Sets when an account's token expires, by hand or not (a year after it was first seen), and the model that its
    /// sessions start on when none is picked, empty for the harness's own: what is given, all of it or none.
    pub(crate) async fn set_account(
        &self,
        client: &Who,
        name: &str,
        expires_ms: Option<Option<i64>>,
        model: Option<&str>,
    ) -> Result<(), Status> {
        if expires_ms.is_some() {
            self.authz.check(client, "SetAccountExpiry", Res::Account(name), json!({}))?;
        }
        if let Some(model) = model {
            self.authz.check(client, "SetAccountModel", Res::Account(name), json!({}))?;
            if !valid_model(model) {
                return Err(Status::invalid_argument(format!("not a model Claude Code takes: {model:?}")));
            }
        }
        self.has_account(name)?;
        if let Some(expires_ms) = expires_ms {
            self.db.set_account_expiry(name, expires_ms).await.map_err(internal)?;
            tracing::info!(%client, account = %name, ?expires_ms, "account expiry set");
        }
        if let Some(model) = model {
            self.db.set_account_model(name, model).await.map_err(internal)?;
            tracing::info!(%client, account = %name, %model, "account default model set");
        }
        Ok(())
    }

    /// The models an account can use (ADR-0093), of the first the client may see when none is named; whose they
    /// are.
    pub(crate) async fn models_of(&self, client: &Who, name: String) -> Result<(String, Vec<Model>), Status> {
        let name = if name.is_empty() {
            let first = self.accounts.names().into_iter().find(|name| self.views_account(client, name));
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
    pub(crate) async fn set_usual_account(&self, client: &Who, node: &str, name: &str) -> Result<(), Status> {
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
