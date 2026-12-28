//! The rules that label sessions, and what was used by labels and the rest.

use saarthi_proto::control::v2::{self, StatsResponse};
use saarthi_proto::repository;
use serde_json::json;
use tonic::Status;

use super::{check_labels, internal};
use crate::authz::Res;
use crate::labels::{AnAdmins, Filed, Kind, Rule, Setter, plain};
use crate::node_service::{Hub, now_ms, publish_session};
use crate::stats::{GroupBy, Scope};
use crate::who::Who;

fn not_theirs(e: anyhow::Error) -> Status {
    match e.downcast_ref::<AnAdmins>() {
        Some(e) => Status::permission_denied(e.to_string()),
        None => internal(e),
    }
}

/// The action of whoever sets rules for this person's sessions, or with none for everybody's.
fn sets_rules_of(client: &Who, person: &str) -> &'static str {
    if person == client.person() && !person.is_empty() { "ManageOwnLabelRules" } else { "ManageLabelRules" }
}

impl Hub {
    /// The rules that a client may see: whoever reads everything all of them, and anybody else their person's.
    pub(crate) async fn rules(&self, client: &Who) -> Result<Vec<Rule>, Status> {
        let all = self.authz.allows(client, "ViewLabelRules", Res::Hub, json!({}));
        if !all {
            self.authz.check(client, "ManageOwnLabelRules", Res::Hub, json!({}))?;
        }
        let mut rules = self.db.rules().await.map_err(internal)?;
        rules.retain(|r| all || r.person == client.person());
        // Of one that an admin set for them they are told by whom, and not with which device.
        for r in rules.iter_mut().filter(|r| !all && r.decided) {
            if !self.authz.is_person(&r.set_by) {
                r.set_by = self.person_of(&r.set_by).unwrap_or_else(|| "an admin".into());
            }
        }
        Ok(rules)
    }

    /// Whether a client may set rules for this person's sessions, or with none for everybody's.
    pub(crate) fn may_rule(&self, client: &Who, person: &str) -> Result<(), Status> {
        self.authz.check(client, sets_rules_of(client, person), Res::Hub, json!({}))
    }

    /// The same as a yes or no, for what is shown: nobody tried anything, so no refusal is written down.
    pub(crate) fn could_rule(&self, client: &Who, person: &str) -> bool {
        self.authz.allows(client, sets_rules_of(client, person), Res::Hub, json!({}))
    }

    pub(crate) fn decides_rules(&self, client: &Who) -> bool {
        self.authz.allows(client, "ManageLabelRules", Res::Hub, json!({}))
    }

    /// Sets a rule, or only says what it would come to.
    pub(crate) async fn set_rule(&self, client: &Who, rule: Rule, only_say: bool) -> Result<Filed, Status> {
        self.put_rule(client, rule, None, only_say).await
    }

    /// The same, in place of another as well: `(person, id)`.
    pub(crate) async fn put_rule(
        &self,
        client: &Who,
        mut rule: Rule,
        of: Option<(&str, &str)>,
        only_say: bool,
    ) -> Result<Filed, Status> {
        self.may_rule(client, &rule.person)?;
        if let Some((person, _)) = of {
            self.may_rule(client, person)?;
        }
        check_labels(&rule.labels.clone().into_iter().collect())?;
        let invalid = |why: &str| Err(Status::invalid_argument(why));
        if rule.labels.is_empty() || rule.id.trim().is_empty() || rule.id.len() > 64 {
            return invalid("a rule needs an id of at most 64 characters and at least one label");
        }
        if !rule.person.is_empty() && !self.authz.is_person(&rule.person) {
            return Err(Status::not_found(format!("no person {}", rule.person)));
        }
        match (rule.cwd.as_str(), rule.remote.as_str()) {
            ("", "") => return invalid("a rule needs a directory or a repository"),
            (cwd, "") if cwd.starts_with('/') || cwd == "~" || cwd.starts_with("~/") => rule.cwd = plain(cwd),
            (_, "") => return invalid("a rule's directory is a whole path, or one from ~"),
            ("", remote) => match repository::meant(remote) {
                Some(name) => rule.remote = name,
                None => return invalid("a rule's repository is as github.com/some/app"),
            },
            _ => return invalid("a rule goes by a directory or by a repository, not by both"),
        }
        if rule.cwd == "/" {
            return invalid("a rule for all there is would file everything: name a directory");
        }
        (rule.set_by, rule.set_ms) = (client.to_string(), now_ms());
        rule.decided = self.decides_rules(client);
        let filed = self.db.put_rule(&rule, of, only_say).await.map_err(not_theirs)?;
        if !only_say {
            self.labelled(&filed.sessions).await?;
        }
        Ok(filed)
    }

    /// Takes a rule back: the caller's own of this id, or else everybody's.
    pub(crate) async fn remove_rule(&self, client: &Who, id: &str) -> Result<Filed, Status> {
        let all = self.rules(client).await?;
        let its = |person: &str| all.iter().find(|r| r.id == id && r.person == person);
        let Some(rule) = its(client.person()).or(its("")).or(all.iter().find(|r| r.id == id)) else {
            return Err(Status::not_found(format!("no label rule {id}")));
        };
        let person = rule.person.clone();
        self.take_rule(client, &person, id, false).await
    }

    /// Takes back the rule of this person and id, or only says what that would come to.
    pub(crate) async fn take_rule(
        &self,
        client: &Who,
        person: &str,
        id: &str,
        only_say: bool,
    ) -> Result<Filed, Status> {
        self.may_rule(client, person)?;
        let filed = self.db.take_rule(person, id, self.decides_rules(client), only_say).await.map_err(not_theirs)?;
        let filed = filed.ok_or_else(|| Status::not_found(format!("no label rule {id}")))?;
        if !only_say {
            self.labelled(&filed.sessions).await?;
        }
        Ok(filed)
    }

    /// Tells the policies, which know a session by its labels, and whoever watches the ones that live.
    async fn labelled(&self, ids: &[String]) -> Result<(), Status> {
        for k in self.db.sessions_of(ids).await.map_err(internal)? {
            let s = k.session;
            match s.ended_ms {
                None => publish_session(self, &s.node_id, &s.id).await.map_err(internal)?,
                Some(_) => self.authz.set_session(&s.node_id, &s).map_err(internal)?,
            }
        }
        Ok(())
    }

    /// Who set a label, as `client` is told (ADR-0117, 8): of a rule that it may not see that it is one, and of another's
    /// client whose that is.
    pub(crate) fn set_by(&self, client: &Who, set: &Setter) -> (v2::Setter, String) {
        match set.kind {
            Kind::Rule => {
                let sees = self.authz.allows(client, "ViewLabelRules", Res::Hub, json!({}));
                let own = !set.person.is_empty() && set.person == client.person();
                (v2::Setter::Rule, if sees || own { set.by.clone() } else { String::new() })
            }
            Kind::App => (v2::Setter::App, set.by.clone()),
            Kind::Person => {
                let whose = set.by.starts_with("client:").then(|| self.authz.owner_of(&set.by));
                let another = whose.filter(|p| p != client.person());
                let told = another.filter(|_| !self.authz.allows(client, "ManageTokens", Res::Hub, json!({})));
                (v2::Setter::Person, told.map_or_else(|| set.by.clone(), |p| format!("person:{p}")))
            }
        }
    }

    /// What was used, of the sessions a client may see.
    pub(crate) async fn stats_of(&self, client: &Who, scope: &Scope, by: &GroupBy) -> Result<StatsResponse, Status> {
        let mut rows = self.db.stats_rows(scope).await.map_err(internal)?;
        rows.sessions.retain(|s| self.wants(client, &scope.filter, s));
        Ok(crate::stats::compute(&rows, by))
    }
}
