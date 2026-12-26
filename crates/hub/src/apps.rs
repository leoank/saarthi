//! Apps (ADR-0110): programs of a person's, each held to a grant and, of that, to what its owner has on the day of the
//! call. An app goes by an id that no other ever has, so that what one did is never another's of the same name.

use saarthi_proto::control::v2::{App, Grant};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use tonic::Status;

use crate::authz::{Authz, Res};
use crate::db::Db;
use crate::live::News;
use crate::node_service::{Hub, now_ms};
use crate::people::internal;
use crate::who::Who;

/// The machine itself, as a profile.
const HOST: &str = "host";

/// A grant as it is kept: machines by their ids, and the machine itself, as a profile, by the empty name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct May {
    pub nodes: Vec<String>,
    pub profiles: Vec<String>,
    pub accounts: Vec<String>,
    pub terminal: bool,
    pub bounds: bool,
    pub extras: bool,
    /// It links nodes of its own.
    pub own_node: bool,
}

/// The name in an app's id.
pub fn name_in(id: &str) -> &str {
    id.rsplit_once('.').map_or(id, |(name, _)| name)
}

/// Whose node this is by its name, `notes.3f9c21ab/worker`, if an app's.
pub(crate) fn of_node(name: &str) -> Option<&str> {
    name.split_once('/').map(|(app, _)| app)
}

/// The id of a new app called so.
pub(crate) fn new_id(name: &str) -> String {
    format!("{name}.{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

/// Tells the policies of an app, or of all: whose each is, what it may, and whether it has a credential still.
pub(crate) async fn tell(db: &Db, authz: &Authz, id: &str) -> anyhow::Result<()> {
    let rows = sqlx::query(
        "SELECT id, person, may, EXISTS (SELECT 1 FROM tokens WHERE kind = 'app' AND name = apps.id AND revoked_ms IS NULL) AS lives
         FROM apps WHERE ?1 IN ('', id)",
    )
    .bind(id)
    .fetch_all(&db.pool)
    .await?;
    for r in rows {
        authz.set_app(r.get("id"), r.get("person"), &serde_json::from_str(r.get("may"))?, r.get("lives"))?;
    }
    Ok(())
}

impl Hub {
    /// A grant for an app of `person`'s, whose names are of what they have now.
    pub(crate) async fn granted(&self, person: &str, g: &Grant) -> Result<May, Status> {
        if g.nodes.is_empty() && !g.own_node {
            return Err(Status::invalid_argument(
                "name the machines that the app may use, or give it a node of its own: there is no grant of everything",
            ));
        }
        let owner = Who::Person(person.into());
        let seen = self.nodes_for(&owner).await?;
        let mut may = May {
            terminal: g.terminal,
            bounds: g.bounds,
            extras: g.extras,
            own_node: g.own_node,
            ..Default::default()
        };
        for name in &g.nodes {
            let node = seen.iter().find(|n| n.name == *name || n.id == *name);
            let node = node.ok_or_else(|| Status::not_found(format!("{person} has no machine called {name}")))?;
            may.nodes.push(node.id.clone());
        }
        for name in &g.accounts {
            self.sees_account(&owner, name)
                .map_err(|_| Status::not_found(format!("{person} has no account named {name}")))?;
        }
        may.accounts = g.accounts.clone();
        may.profiles = g.profiles.iter().map(|p| if p == HOST { String::new() } else { p.clone() }).collect();
        for all in [&mut may.nodes, &mut may.accounts, &mut may.profiles] {
            all.sort();
            all.dedup();
        }
        Ok(may)
    }

    /// A kept grant in the names of today.
    pub(crate) async fn as_granted(&self, may: May) -> Result<Grant, Status> {
        let mut nodes = Vec::new();
        for id in &may.nodes {
            nodes.extend(self.db.node(id).await.map_err(internal)?.map(|n| n.name));
        }
        let profiles = may.profiles.into_iter().map(|p| if p.is_empty() { HOST.into() } else { p }).collect();
        let May { accounts, terminal, bounds, extras, own_node, .. } = may;
        Ok(Grant { nodes, profiles, accounts, terminal, bounds, extras, own_node })
    }

    /// The apps that somebody may see, by name: an admin everybody's, and anybody else their own.
    pub(crate) async fn apps_for(&self, who: &Who) -> Result<Vec<App>, Status> {
        let all = self.authz.allows(who, "ManageTokens", Res::Hub, json!({}));
        if !all {
            self.authz.check(who, "ManageClients", Res::Person(who.person()), json!({}))?;
        }
        self.apps_where(all, who.person(), "").await
    }

    async fn apps_where(&self, all: bool, person: &str, id: &str) -> Result<Vec<App>, Status> {
        let rows = sqlx::query(
            "SELECT a.*, coalesce((SELECT t.id FROM tokens t WHERE t.kind = 'app' AND t.name = a.id AND t.revoked_ms IS NULL), '') AS credential,
               coalesce((SELECT max(t.revoked_ms) FROM tokens t WHERE t.kind = 'app' AND t.name = a.id), 0) AS ended_ms
             FROM apps a WHERE (?1 OR a.person = ?2) AND ?3 IN ('', a.id) ORDER BY a.name, a.created_ms, a.id",
        )
        .bind(all)
        .bind(person)
        .bind(id)
        .fetch_all(&self.db.pool)
        .await
        .map_err(internal)?;
        let mut apps = Vec::with_capacity(rows.len());
        for r in rows {
            let may: May = serde_json::from_str(r.get("may")).map_err(internal)?;
            let (person, credential): (String, String) = (r.get("person"), r.get("credential"));
            let owner = Who::Person(person.clone());
            let mut lost: Vec<String> =
                may.accounts.iter().filter(|a| self.sees_account(&owner, a).is_err()).cloned().collect();
            for node in &may.nodes {
                if !self.authz.allows(&owner, "ViewNode", Res::Node(node), json!({})) {
                    lost.extend(self.db.node(node).await.map_err(internal)?.map(|n| n.name));
                }
            }
            apps.push(App {
                id: r.get("id"),
                name: r.get("name"),
                person,
                grant: Some(self.as_granted(may).await?),
                created_ms: r.get("created_ms"),
                ended_ms: if credential.is_empty() { r.get("ended_ms") } else { 0 },
                credential,
                granted_ms: r.get("granted_ms"),
                granted_by: r.get("granted_by"),
                lost,
            });
        }
        Ok(apps)
    }

    /// Gives an app another grant, which holds from its next call.
    pub(crate) async fn set_grant(&self, who: &Who, id: &str, grant: &Grant) -> Result<App, Status> {
        let none = || Status::not_found("no such app");
        let _changing = self.changing.lock().await;
        let app = self.apps_where(true, "", id).await?.pop().filter(|_| !id.is_empty()).ok_or_else(none)?;
        // Another's is not there for them.
        self.authz.check(who, "ManageClients", Res::Person(&app.person), json!({})).map_err(|_| none())?;
        if app.credential.is_empty() {
            return Err(Status::failed_precondition("this app was revoked: invite it again, and it is another"));
        }
        let may = self.granted(&app.person, grant).await?;
        sqlx::query("UPDATE apps SET may = ?2, granted_ms = ?3, granted_by = ?4 WHERE id = ?1")
            .bind(id)
            .bind(json!(may).to_string())
            .bind(now_ms())
            .bind(who.recorded())
            .execute(&self.db.pool)
            .await
            .map_err(internal)?;
        self.authz.set_app(id, &app.person, &may, true).map_err(internal)?;
        if !may.own_node {
            self.live.stop_serving(&format!("{id}/")).await;
        }
        // What it watches is cut to what it may now.
        self.live.tell(News::Rights);
        tracing::info!(app = %id, by = %who.recorded(), "another grant");
        self.apps_where(true, "", id).await?.pop().ok_or_else(none)
    }
}
