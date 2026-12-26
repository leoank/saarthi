//! The rules that label sessions, and what was used by labels and the rest.

use std::collections::HashMap;

use saarthi_proto::control::v1::LabelRule;
use saarthi_proto::control::v2::StatsResponse;
use serde_json::json;
use tonic::Status;

use super::{check_labels, internal};
use crate::authz::Res;
use crate::node_service::{Hub, now_ms};
use crate::stats::{GroupBy, Scope};
use crate::who::Who;

impl Hub {
    pub(crate) async fn rules(&self, client: &Who) -> Result<Vec<LabelRule>, Status> {
        self.authz.check(client, "ViewLabelRules", Res::Hub, json!({}))?;
        self.db.label_rules().await.map_err(internal)
    }

    /// Sets a rule, or only says how many sessions it would label.
    pub(crate) async fn set_rule(
        &self,
        client: &Who,
        id: String,
        cwd_prefix: String,
        labels: HashMap<String, String>,
        only_say: bool,
    ) -> Result<u32, Status> {
        self.authz.check(client, "ManageLabelRules", Res::Hub, json!({}))?;
        check_labels(&labels)?;
        if labels.is_empty() || id.is_empty() || !cwd_prefix.starts_with('/') {
            return Err(Status::invalid_argument("a rule needs an id, an absolute directory and at least one label"));
        }
        let rule = LabelRule { id, cwd_prefix, labels, set_by: client.to_string(), set_ms: now_ms() };
        match only_say {
            true => self.db.would_label(&rule).await.map_err(internal),
            false => self.db.set_label_rule(&rule).await.map_err(internal),
        }
    }

    pub(crate) async fn remove_rule(&self, client: &Who, id: &str) -> Result<(), Status> {
        self.authz.check(client, "ManageLabelRules", Res::Hub, json!({}))?;
        match self.db.delete_label_rule(id).await.map_err(internal)? {
            true => Ok(()),
            false => Err(Status::not_found(format!("no label rule {id}"))),
        }
    }

    /// What was used, of the sessions a client may see.
    pub(crate) async fn stats_of(&self, client: &Who, scope: &Scope, by: &GroupBy) -> Result<StatsResponse, Status> {
        let mut rows = self.db.stats_rows(scope).await.map_err(internal)?;
        rows.sessions.retain(|s| self.wants(client, &scope.filter, s));
        Ok(crate::stats::compute(&rows, by))
    }
}
