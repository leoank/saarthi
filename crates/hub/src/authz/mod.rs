//! Authorization with Cedar (ADR-0081, phase PHS-20261126-f3e51h item 7): every control call
//! is a request of the schema's actions, allowed or refused by the policy set, against one
//! entity set the hub keeps live as nodes, sessions and accounts change.
//!
//! Until ADR-0082's principals land, the hub knows one person, the owner, an admin: every
//! client in the client-token file is a device of theirs, and every node and Claude account
//! is theirs. The default policies (`default.cedar`) then allow what a client token always
//! could.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use anyhow::{Result, anyhow};
use cedar_policy::{
    Authorizer, Context, Decision, Entities, Entity, EntityUid, PolicySet, Request, Schema, ValidationMode,
    Validator,
};
use saarthi_proto::event::v1::Session;
use serde_json::{Value, json};
use tonic::Status;

/// The schema every request and policy is checked against.
pub const SCHEMA: &str = include_str!("saarthi.cedarschema");
/// The policies the hub starts with.
pub const DEFAULT_POLICIES: &str = include_str!("default.cedar");
/// The one person the hub knows until people are onboarded (ADR-0082).
pub const OWNER: &str = "owner";

/// What a request is about.
#[derive(Debug, Clone, Copy)]
pub enum Res<'a> {
    Hub,
    Node(&'a str),
    Session { node: &'a str, id: &'a str },
    Account(&'a str),
    Shell { node: &'a str, id: &'a str },
    /// A person, whose own clients and apps are theirs to manage (phase item 20).
    Person(&'a str),
}

impl Res<'_> {
    fn uid(&self) -> EntityUid {
        match *self {
            Res::Hub => uid("Hub", "hub"),
            Res::Node(n) => uid("Node", n),
            Res::Session { node, id } => uid("Session", &format!("{node}/{id}")),
            Res::Account(a) => uid("ClaudeAccount", a),
            Res::Shell { node, id } => uid("Shell", &format!("{node}/{id}")),
            Res::Person(p) => uid("Person", p),
        }
    }

    /// The resource's kind, as a refusal names it.
    fn kind(&self) -> &'static str {
        match self {
            Res::Hub => "hub",
            Res::Node(_) => "node",
            Res::Session { .. } => "session",
            Res::Account(_) => "Claude account",
            Res::Shell { .. } => "shell",
            Res::Person(_) => "person",
        }
    }
}

fn uid(kind: &str, id: &str) -> EntityUid {
    EntityUid::from_type_name_and_id(
        format!("Saarthi::{kind}").parse().expect("a schema type"),
        id.parse().expect("an id"),
    )
}

/// An entity reference as Cedar's JSON writes it.
fn r(kind: &str, id: &str) -> Value {
    json!({"__entity": {"type": format!("Saarthi::{kind}"), "id": id}})
}

/// A spawn's or resume's context: the launch profile it runs under on `node` (empty for
/// the host), the Claude account (none for the node's own login) and the model.
pub fn spawn_context(node: &str, profile: &str, account: &str, model: &str) -> Value {
    let mut c = json!({"profile": r("Profile", &format!("{node}/{profile}")), "model": model});
    if !account.is_empty() {
        c["account"] = r("ClaudeAccount", account);
    }
    c
}

/// A resume's or a default account's context: the account, none for the node's own login.
pub fn account_context(account: &str) -> Value {
    if account.is_empty() { json!({}) } else { json!({"account": r("ClaudeAccount", account)}) }
}

pub struct Authz {
    schema: Schema,
    policies: RwLock<Arc<PolicySet>>,
    /// Where the policies in force come from (phase item 8): the bootstrap text (a file, or
    /// the defaults) and the stored ones by id.
    sources: std::sync::Mutex<(String, Vec<(String, String)>)>,
    /// Where the bootstrap policies were read from: a file, or "built in".
    bootstrap_source: std::sync::Mutex<String>,
    entities: RwLock<Entities>,
    /// Each entity's JSON as last set, so an unchanged one is not upserted again.
    known: RwLock<HashMap<String, Value>>,
    /// Who holds what (ADR-0082): `client:<name>`, `node:<name>` (by token name) and
    /// `nodeid:<id>` (by the hub's id) to a person; anything missing is the owner's.
    owners: RwLock<HashMap<String, String>>,
    /// People offboarded: still entities, for their sessions, in no role.
    retired: RwLock<HashSet<String>>,
    authorizer: Authorizer,
    /// Where each refusal goes to be recorded (phase item 11), once [`Self::record_refusals`]
    /// is called.
    refusals: std::sync::OnceLock<tokio::sync::mpsc::Sender<Refusal>>,
}

/// A call the policies refused: who asked (`Saarthi::Client::"phone"`), what, on what
/// (`Saarthi::Session::"<node>/<id>"`), and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub time_ms: i64,
    pub principal: String,
    pub action: String,
    pub resource: String,
    pub reason: String,
}

impl Authz {
    /// The engine with `policies`, validated against the schema, and the owner with the
    /// given device clients and Claude accounts.
    pub fn new<'a>(
        policies: &str,
        clients: impl IntoIterator<Item = &'a str>,
        accounts: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self> {
        let schema = Schema::from_str(SCHEMA).map_err(|e| anyhow!("the authorization schema: {e:?}"))?;
        // The schema's actions and their groups (`read`, `operate`) are entities too: without
        // them a policy on a group matches nothing.
        let actions = Entities::from_entities(std::iter::empty(), Some(&schema)).map_err(|e| anyhow!("the schema's actions: {e}"))?;
        let this = Self {
            policies: RwLock::new(Arc::new(validated(&schema, policies)?)),
            sources: std::sync::Mutex::new((policies.to_string(), Vec::new())),
            bootstrap_source: std::sync::Mutex::new("built in".into()),
            schema,
            entities: RwLock::new(actions),
            known: RwLock::new(HashMap::new()),
            owners: RwLock::new(HashMap::new()),
            retired: RwLock::new(HashSet::new()),
            authorizer: Authorizer::new(),
            refusals: std::sync::OnceLock::new(),
        };
        this.upsert(vec![
            ent("Role", "admin", json!({}), &[]),
            ent("Role", "member", json!({}), &[]),
            ent("Role", "monitor", json!({}), &[]),
            ent("Person", OWNER, json!({"name": OWNER}), &[("Role", "admin")]),
            ent("Hub", "hub", json!({}), &[]),
        ])?;
        this.upsert(
            clients
                .into_iter()
                .map(|c| ent("Client", c, json!({"kind": "device"}), &[("Person", OWNER)]))
                .collect(),
        )?;
        for a in accounts {
            this.set_account(a)?;
        }
        Ok(this)
    }

    /// Whether `client` may do `action` on `res` in `context`; a refusal says which action
    /// on what kind of thing, and is logged.
    pub fn check(&self, client: &str, action: &str, res: Res, context: Value) -> Result<(), Status> {
        self.check_as(uid("Client", client), action, res, context)
    }

    /// The same for a node, by its hub id, asking the hub for something (phase item 9).
    pub fn check_node(&self, node: &str, action: &str, res: Res, context: Value) -> Result<(), Status> {
        self.check_as(uid("Node", node), action, res, context)
    }

    /// The same for a person signed in to the admin page (ADR-0082, phase item 18).
    pub fn check_person(&self, person: &str, action: &str, res: Res, context: Value) -> Result<(), Status> {
        self.check_as(uid("Person", person), action, res, context)
    }

    /// [`Self::check_person`] as a yes or no, for what the admin page offers: not logged.
    pub fn allows_person(&self, person: &str, action: &str, res: Res, context: Value) -> bool {
        self.decide(uid("Person", person), action, res, context).unwrap_or(false)
    }

    /// Whether the hub knows `name` as a person: the owner, or one onboarded and not
    /// offboarded (phase item 20).
    pub fn is_person(&self, name: &str) -> bool {
        name.parse::<cedar_policy::EntityId>().is_ok()
            && self.entities.read().unwrap().get(&uid("Person", name)).is_some()
            && !self.retired.read().unwrap().contains(name)
    }

    /// A person in a role (`admin`, `member` or `monitor`), onboarded (phase item 20).
    pub fn set_person(&self, name: &str, role: &str) -> Result<()> {
        if !["admin", "member", "monitor"].contains(&role) {
            return Err(anyhow!("no role {role:?}: admin, member or monitor"));
        }
        self.retired.write().unwrap().remove(name);
        self.upsert(vec![ent("Person", name, json!({"name": name}), &[("Role", role)])])
    }

    /// A person offboarded: in no role, so nothing allows them anything a role gives, and
    /// no longer a person enrolment or sign-in knows.
    pub fn retire_person(&self, name: &str) -> Result<()> {
        self.retired.write().unwrap().insert(name.to_string());
        self.upsert(vec![ent("Person", name, json!({"name": name}), &[])])
    }

    /// A device client of a person, who it acts as.
    pub fn set_client(&self, name: &str, person: &str) -> Result<()> {
        self.owners.write().unwrap().insert(format!("client:{name}"), person.to_string());
        self.upsert(vec![ent("Client", name, json!({"kind": "device"}), &[("Person", person)])])
    }

    /// The person a node's token is held by, before it registers.
    pub fn own_node(&self, name: &str, person: &str) {
        self.owners.write().unwrap().insert(format!("node:{name}"), person.to_string());
    }

    /// The person holding `key` (`client:<name>`, `node:<name>`, `nodeid:<id>`), else the
    /// owner.
    fn owner_of(&self, key: &str) -> String {
        self.owners.read().unwrap().get(key).cloned().unwrap_or_else(|| OWNER.to_string())
    }

    fn check_as(&self, principal: EntityUid, action: &str, res: Res, context: Value) -> Result<(), Status> {
        let reason = match self.decide(principal.clone(), action, res, context) {
            Ok(true) => return Ok(()),
            Ok(false) => {
                tracing::info!(%principal, %action, resource = %res.uid(), "refused");
                "refused by the policies".to_string()
            }
            // A request the schema does not admit is refused the same way (ADR-0081).
            Err(e) => {
                tracing::warn!(%principal, %action, resource = %res.uid(), error = %format!("{e:#}"), "refused: the request does not fit the schema");
                format!("does not fit the schema: {e:#}")
            }
        };
        if let Some(tx) = self.refusals.get() {
            let refusal = Refusal {
                time_ms: crate::node_service::now_ms(),
                principal: principal.to_string(),
                action: action.to_string(),
                resource: res.uid().to_string(),
                reason,
            };
            // A flood of refusals is dropped rather than held: the log line has each.
            if tx.try_send(refusal).is_err() {
                tracing::warn!("a refusal went unrecorded: too many at once");
            }
        }
        Err(Status::permission_denied(format!("not allowed: {action} on this {}", res.kind())))
    }

    /// Records every refusal from now on in the hub's database, for the admin page (phase
    /// item 11), on a task of its own so a check never waits for it.
    pub fn record_refusals(&self, db: crate::db::Db) {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Refusal>(1024);
        if self.refusals.set(tx).is_err() {
            return;
        }
        tokio::spawn(async move {
            while let Some(r) = rx.recv().await {
                if let Err(e) = db.record_refusal(&r).await {
                    tracing::warn!(error = %format!("{e:#}"), "recording a refusal failed");
                }
            }
        });
    }

    /// [`Self::check`] as a yes or no, for filtering a list: a refusal there is not logged.
    pub fn allows(&self, client: &str, action: &str, res: Res, context: Value) -> bool {
        self.decide(uid("Client", client), action, res, context).unwrap_or(false)
    }

    /// Whether a notification about a session reaches `client`, or with `None` the owner,
    /// who the ntfy topic is for (phase item 10).
    pub fn notifies(&self, client: Option<&str>, node: &str, session: &str) -> bool {
        let principal = match client {
            Some(c) => uid("Client", c),
            None => uid("Person", OWNER),
        };
        self.decide(principal, "Notify", Res::Session { node, id: session }, json!({}))
            .unwrap_or(false)
    }

    fn decide(&self, principal: EntityUid, action: &str, res: Res, context: Value) -> Result<bool> {
        let action = EntityUid::from_type_name_and_id("Saarthi::Action".parse()?, action.parse()?);
        let context = Context::from_json_value(context, Some((&self.schema, &action)))
            .map_err(|e| anyhow!("context: {e}"))?;
        let request = Request::new(principal, action, res.uid(), context, Some(&self.schema))
            .map_err(|e| anyhow!("request: {e}"))?;
        let policies = self.policies.read().unwrap().clone();
        let entities = self.entities.read().unwrap();
        let answer = self.authorizer.is_authorized(&request, &policies, &entities);
        Ok(answer.decision() == Decision::Allow)
    }

    /// Puts `bootstrap` in force with the stored policies, once the whole validates against
    /// the schema; otherwise the set in force stays and the error says which part failed.
    pub fn set_bootstrap(&self, bootstrap: &str, source: &str) -> Result<()> {
        let mut sources = self.sources.lock().unwrap();
        self.swap(bootstrap, &sources.1)?;
        sources.0 = bootstrap.to_string();
        *self.bootstrap_source.lock().unwrap() = source.to_string();
        Ok(())
    }

    /// The same for the stored policies, by id.
    pub fn set_stored(&self, stored: Vec<(String, String)>) -> Result<()> {
        let mut sources = self.sources.lock().unwrap();
        self.swap(&sources.0, &stored)?;
        sources.1 = stored;
        Ok(())
    }

    /// The policies stored in the hub's database, put in force at start.
    pub async fn load_stored(&self, db: &crate::db::Db) -> Result<()> {
        let stored = db.policies().await?.into_iter().map(|(id, text, ..)| (id, text)).collect();
        self.set_stored(stored)
    }

    /// The bootstrap policies in force, and where they were read from.
    pub fn bootstrap(&self) -> (String, String) {
        (self.sources.lock().unwrap().0.clone(), self.bootstrap_source.lock().unwrap().clone())
    }

    fn swap(&self, bootstrap: &str, stored: &[(String, String)]) -> Result<()> {
        // Each part alone first, so an error names the part.
        PolicySet::from_str(bootstrap).map_err(|e| anyhow!("the bootstrap policies do not parse: {e}"))?;
        for (id, text) in stored {
            validated(&self.schema, text).map_err(|e| anyhow!("policy {id}: {e:#}"))?;
        }
        let mut text = bootstrap.to_string();
        for (_, t) in stored {
            text.push('\n');
            text.push_str(t);
        }
        let set = validated(&self.schema, &text)?;
        *self.policies.write().unwrap() = Arc::new(set);
        Ok(())
    }

    /// A node, by its hub id, with its launch profiles (name, sandboxed); the host's profile,
    /// the empty name, always. Its owner is its token's person ([`Self::name_node`]).
    pub fn set_node(&self, node: &str, profiles: &[(String, bool)]) -> Result<()> {
        let owner = self.owner_of(&format!("nodeid:{node}"));
        let mut ents = vec![ent("Node", node, json!({"owner": r("Person", &owner), "shared_with": []}), &[])];
        for (name, sandboxed) in std::iter::once((String::new(), false)).chain(profiles.iter().cloned()) {
            ents.push(ent("Profile", &format!("{node}/{name}"), json!({"node": r("Node", node), "sandboxed": sandboxed}), &[]));
        }
        self.upsert(ents)
    }

    /// The hub's id for a node whose token is `name`'s, so the node is its token's person's.
    pub fn name_node(&self, id: &str, name: &str) {
        let owner = self.owner_of(&format!("node:{name}"));
        self.owners.write().unwrap().insert(format!("nodeid:{id}"), owner);
    }

    /// A session as stored: its node, its owner (the person of whoever launched it, else
    /// the node's), who launched it and its labels as tags.
    pub fn set_session(&self, node: &str, s: &Session) -> Result<()> {
        self.upsert(vec![self.session_entity(node, s)])
    }

    fn session_entity(&self, node: &str, s: &Session) -> Value {
        let owners = self.owners.read().unwrap();
        let owner = owners
            .get(&s.launched_by)
            .or_else(|| owners.get(&format!("nodeid:{node}")))
            .map(String::as_str)
            .unwrap_or(OWNER);
        let mut e = ent(
            "Session",
            &format!("{node}/{}", s.id),
            json!({"node": r("Node", node), "owner": r("Person", owner), "launched_by": s.launched_by}),
            &[],
        );
        e["tags"] = json!(s.labels);
        e
    }

    /// Every node and session the hub has recorded, at start, in one update.
    pub async fn fill(&self, db: &crate::db::Db) -> Result<()> {
        let mut ents = Vec::new();
        for n in db.nodes().await? {
            self.name_node(&n.id, &n.name);
            let owner = self.owner_of(&format!("nodeid:{}", n.id));
            ents.push(ent("Node", &n.id, json!({"owner": r("Person", &owner), "shared_with": []}), &[]));
            ents.push(ent("Profile", &format!("{}/", n.id), json!({"node": r("Node", &n.id), "sandboxed": false}), &[]));
        }
        let sessions = db.sessions("", true, &Default::default()).await?;
        ents.extend(sessions.iter().map(|s| self.session_entity(&s.node_id, s)));
        tracing::info!(entities = ents.len(), "authorization entities loaded");
        self.upsert(ents)
    }

    pub fn set_account(&self, name: &str) -> Result<()> {
        self.set_account_of(name, OWNER)
    }

    /// A Claude account of a person's (phase item 20).
    pub fn set_account_of(&self, name: &str, person: &str) -> Result<()> {
        self.upsert(vec![ent("ClaudeAccount", name, json!({"owner": r("Person", person), "shared_with": []}), &[])])
    }

    /// A shell on a node, before a request about it.
    pub fn set_shell(&self, node: &str, id: &str) -> Result<()> {
        self.upsert(vec![ent("Shell", &format!("{node}/{id}"), json!({"node": r("Node", node)}), &[])])
    }

    /// Whether the session is in the entity set yet.
    pub fn knows_session(&self, node: &str, id: &str) -> bool {
        self.known.read().unwrap().contains_key(&format!("Saarthi::Session|{node}/{id}"))
    }

    /// Puts entities into the live set, those not already there as they are.
    fn upsert(&self, ents: Vec<Value>) -> Result<()> {
        let mut known = self.known.write().unwrap();
        let changed: Vec<Value> = ents
            .into_iter()
            .filter(|e| {
                known.get(&key(e)) != Some(e)
            })
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        let parsed = changed
            .iter()
            .map(|e| Entity::from_json_value(e.clone(), Some(&self.schema)).map_err(|err| anyhow!("entity {}: {err}", e["uid"])))
            .collect::<Result<Vec<_>>>()?;
        let mut entities = self.entities.write().unwrap();
        *entities = entities
            .clone()
            .upsert_entities(parsed, Some(&self.schema))
            .map_err(|e| anyhow!("entities: {e}"))?;
        for e in changed {
            known.insert(key(&e), e);
        }
        Ok(())
    }
}

/// Reads the bootstrap policies file again whenever it changes, until the hub stops: one
/// that does not fit is logged and the set in force stays (phase item 8).
pub async fn watch_file(authz: Arc<Authz>, path: std::path::PathBuf) {
    let mut last = authz.bootstrap().0;
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
    loop {
        tick.tick().await;
        let Ok(text) = tokio::fs::read_to_string(&path).await else { continue };
        if text == last {
            continue;
        }
        match authz.set_bootstrap(&text, &path.display().to_string()) {
            Ok(()) => tracing::info!(path = %path.display(), "bootstrap policies read again"),
            Err(e) => tracing::error!(path = %path.display(), error = %format!("{e:#}"), "bootstrap policies refused; the ones in force stay"),
        }
        last = text;
    }
}

/// `text` as a policy set, refused unless it validates against `schema`.
fn validated(schema: &Schema, text: &str) -> Result<PolicySet> {
    let policies = PolicySet::from_str(text).map_err(|e| anyhow!("the policies do not parse: {e}"))?;
    let result = Validator::new(schema.clone()).validate(&policies, ValidationMode::Strict);
    if !result.validation_passed() {
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        return Err(anyhow!("the policies do not fit the schema: {}", errors.join("; ")));
    }
    Ok(policies)
}

/// An entity's key in [`Authz::known`]: its type and id.
fn key(e: &Value) -> String {
    format!("{}|{}", e["uid"]["type"].as_str().unwrap_or_default(), e["uid"]["id"].as_str().unwrap_or_default())
}

fn ent(kind: &str, id: &str, attrs: Value, parents: &[(&str, &str)]) -> Value {
    json!({
        "uid": {"type": format!("Saarthi::{kind}"), "id": id},
        "attrs": attrs,
        "parents": parents.iter().map(|(k, i)| json!({"type": format!("Saarthi::{k}"), "id": i})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authz() -> Authz {
        let a = Authz::new(DEFAULT_POLICIES, ["phone", "ctl"], ["work"]).unwrap();
        a.set_node("n1", &[("sandbox".into(), true)]).unwrap();
        a.set_session("n1", &Session { id: "s1".into(), launched_by: "client:phone".into(), ..Default::default() }).unwrap();
        a.set_shell("n1", "sh1").unwrap();
        a
    }

    #[test]
    fn the_defaults_and_schema_validate() {
        let schema = Schema::from_str(SCHEMA).unwrap();
        validated(&schema, DEFAULT_POLICIES).unwrap();
    }

    #[test]
    fn the_owners_devices_may_do_what_a_client_token_could() {
        let a = authz();
        let session = Res::Session { node: "n1", id: "s1" };
        for action in ["ViewSession", "StreamSession", "History", "SessionAbout", "Prompt", "Interrupt", "Unqueue", "Resolve", "SetModel", "Kill", "DeleteSession"] {
            a.check("phone", action, session, json!({})).unwrap();
        }
        a.check("ctl", "Resume", session, account_context("work")).unwrap();
        a.check("ctl", "Resume", session, account_context("")).unwrap();
        for action in ["ViewNode", "GetHealth", "SetKeepAwake", "ServiceRequest", "Terminal", "ListShells"] {
            a.check("phone", action, Res::Node("n1"), json!({})).unwrap();
        }
        a.check("phone", "Spawn", Res::Node("n1"), spawn_context("n1", "", "work", "")).unwrap();
        a.check("phone", "Spawn", Res::Node("n1"), spawn_context("n1", "sandbox", "", "opus")).unwrap();
        a.check("phone", "SetDefaultClaudeToken", Res::Node("n1"), account_context("work")).unwrap();
        a.check("phone", "SetDefaultClaudeToken", Res::Node("n1"), account_context("")).unwrap();
        a.check("phone", "KillShell", Res::Shell { node: "n1", id: "sh1" }, json!({})).unwrap();
        for action in ["ViewAccount", "SetClaudeTokenExpiry", "SetClaudeTokenModel"] {
            a.check("phone", action, Res::Account("work"), json!({})).unwrap();
        }
        for action in ["RegisterPush", "Notifications"] {
            a.check("phone", action, Res::Hub, json!({})).unwrap();
        }
    }

    #[test]
    fn a_principal_the_hub_does_not_know_is_refused() {
        let a = authz();
        let e = a.check("stranger", "ViewSession", Res::Session { node: "n1", id: "s1" }, json!({})).unwrap_err();
        assert_eq!(e.code(), tonic::Code::PermissionDenied);
        assert_eq!(e.message(), "not allowed: ViewSession on this session");
        // An action the schema does not have is refused too, not an error.
        assert!(!a.allows("phone", "Nonsense", Res::Hub, json!({})));
    }

    #[test]
    fn a_policy_that_forbids_is_obeyed_over_the_admins_permit() {
        let keep = r#"
            @id("keep")
            forbid (principal, action in [Saarthi::Action::"Kill", Saarthi::Action::"DeleteSession"], resource is Saarthi::Session)
            when { resource.hasTag("keep") && resource.getTag("keep") == "true" };
        "#;
        let a = Authz::new(&format!("{DEFAULT_POLICIES}\n{keep}"), ["phone"], []).unwrap();
        a.set_node("n1", &[]).unwrap();
        let mut s = Session { id: "s1".into(), launched_by: "client:phone".into(), ..Default::default() };
        a.set_session("n1", &s).unwrap();
        let res = Res::Session { node: "n1", id: "s1" };
        assert!(a.allows("phone", "Kill", res, json!({})));
        s.labels.insert("keep".into(), "true".into());
        a.set_session("n1", &s).unwrap();
        assert!(!a.allows("phone", "Kill", res, json!({})));
        assert!(a.allows("phone", "Prompt", res, json!({})));
    }

    /// Phase item 10: an app's sessions answered by the app alone and kept off the owner's
    /// phone and topic, while the owner's own sessions are untouched; by default both hear.
    #[test]
    fn an_apps_requests_are_answered_and_heard_where_the_policies_say() {
        let app = r#"
            @id("ci-answers-alone")
            forbid (principal, action == Saarthi::Action::"Resolve", resource is Saarthi::Session)
            when { resource.launched_by == "client:ci" }
            unless { principal == Saarthi::Client::"ci" };
            @id("ci-quiet")
            forbid (principal, action == Saarthi::Action::"Notify", resource is Saarthi::Session)
            when { resource.launched_by == "client:ci" }
            unless { principal == Saarthi::Client::"ci" };
        "#;
        let a = Authz::new(DEFAULT_POLICIES, ["phone", "ci"], []).unwrap();
        a.set_node("n1", &[]).unwrap();
        for (id, by) in [("s1", "client:phone"), ("s2", "client:ci")] {
            a.set_session("n1", &Session { id: id.into(), launched_by: by.into(), ..Default::default() }).unwrap();
        }
        let ci = Res::Session { node: "n1", id: "s2" };
        assert!(a.allows("phone", "Resolve", ci, json!({})));
        assert!(a.notifies(Some("phone"), "n1", "s2") && a.notifies(None, "n1", "s2"));

        a.set_stored(vec![("ci".into(), app.into())]).unwrap();
        assert!(!a.allows("phone", "Resolve", ci, json!({})));
        assert!(a.allows("ci", "Resolve", ci, json!({})));
        assert!(!a.notifies(Some("phone"), "n1", "s2") && !a.notifies(None, "n1", "s2"));
        assert!(a.notifies(Some("ci"), "n1", "s2"));
        // Still a session the phone reads, and the phone's own as before.
        assert!(a.allows("phone", "ViewSession", ci, json!({})));
        assert!(a.allows("phone", "Resolve", Res::Session { node: "n1", id: "s1" }, json!({})));
        assert!(a.notifies(Some("phone"), "n1", "s1") && a.notifies(None, "n1", "s1"));
    }

    #[test]
    fn a_forbid_on_an_action_group_hides_a_session() {
        let hidden = r#"
            @id("hidden")
            forbid (principal, action in Saarthi::Action::"read", resource is Saarthi::Session)
            when { resource.hasTag("hidden") && resource.getTag("hidden") == "true" };
        "#;
        let a = Authz::new(&format!("{DEFAULT_POLICIES}\n{hidden}"), ["phone"], []).unwrap();
        a.set_node("n1", &[]).unwrap();
        let mut s = Session { id: "s1".into(), launched_by: "client:phone".into(), ..Default::default() };
        s.labels.insert("hidden".into(), "true".into());
        a.set_session("n1", &s).unwrap();
        let res = Res::Session { node: "n1", id: "s1" };
        assert!(!a.allows("phone", "ViewSession", res, json!({})));
        assert!(!a.allows("phone", "StreamSession", res, json!({})));
        assert!(a.allows("phone", "Kill", res, json!({})));
    }

    #[test]
    fn a_member_is_held_to_their_own_and_a_monitor_only_reads() {
        // Until ADR-0082's principals land the hub makes neither; built here by hand.
        let a = authz();
        a.upsert(vec![
            ent("Person", "ana", json!({"name": "ana"}), &[("Role", "member")]),
            ent("Client", "ana-phone", json!({"kind": "device"}), &[("Person", "ana")]),
            ent("Person", "mo", json!({"name": "mo"}), &[("Role", "monitor")]),
            ent("Client", "mo-tv", json!({"kind": "device"}), &[("Person", "mo")]),
            ent("Node", "n2", json!({"owner": r("Person", "ana"), "shared_with": []}), &[]),
            ent("Profile", "n2/", json!({"node": r("Node", "n2"), "sandboxed": false}), &[]),
            ent("Session", "n2/s2", json!({"node": r("Node", "n2"), "owner": r("Person", "ana"), "launched_by": "client:ana-phone"}), &[]),
        ])
        .unwrap();
        let owners = Res::Session { node: "n1", id: "s1" };
        let hers = Res::Session { node: "n2", id: "s2" };
        assert!(!a.allows("ana-phone", "ViewSession", owners, json!({})));
        assert!(a.allows("ana-phone", "ViewSession", hers, json!({})));
        assert!(a.allows("ana-phone", "Prompt", hers, json!({})));
        assert!(!a.allows("ana-phone", "Spawn", Res::Node("n1"), spawn_context("n1", "", "", "")));
        // Her own node's login is hers to spawn under; the owner's Claude account is not.
        assert!(a.allows("ana-phone", "Spawn", Res::Node("n2"), spawn_context("n2", "", "", "")));
        assert!(!a.allows("ana-phone", "Spawn", Res::Node("n2"), spawn_context("n2", "", "work", "")));
        assert!(a.allows("mo-tv", "ViewSession", owners, json!({})));
        assert!(a.allows("mo-tv", "StreamSession", hers, json!({})));
        assert!(!a.allows("mo-tv", "Kill", owners, json!({})));
        assert!(!a.allows("mo-tv", "Terminal", Res::Node("n1"), json!({})));
    }

    #[test]
    fn stored_policies_apply_at_once_and_one_that_does_not_fit_changes_nothing() {
        let a = authz();
        let node = Res::Node("n1");
        assert!(a.allows("phone", "ListShells", node, json!({})));
        let no_shells = r#"forbid (principal, action == Saarthi::Action::"ListShells", resource);"#;
        a.set_stored(vec![("no-shells".into(), no_shells.into())]).unwrap();
        assert!(!a.allows("phone", "ListShells", node, json!({})));
        let bad = r#"forbid (principal, action, resource) when { resource.nope };"#;
        let e = a.set_stored(vec![("no-shells".into(), no_shells.into()), ("bad".into(), bad.into())]).unwrap_err();
        assert!(format!("{e:#}").starts_with("policy bad:"), "{e:#}");
        // Still the set before.
        assert!(!a.allows("phone", "ListShells", node, json!({})));
        assert!(a.allows("phone", "Prompt", Res::Session { node: "n1", id: "s1" }, json!({})));
        a.set_stored(Vec::new()).unwrap();
        assert!(a.allows("phone", "ListShells", node, json!({})));
        // A bootstrap set without the admin's permit allows only what it says.
        a.set_bootstrap(r#"permit (principal, action == Saarthi::Action::"ViewNode", resource);"#, "test").unwrap();
        assert!(a.allows("phone", "ViewNode", node, json!({})));
        assert!(!a.allows("phone", "ListShells", node, json!({})));
        assert_eq!(a.bootstrap().1, "test");
    }

    #[test]
    fn a_node_runs_under_its_owners_accounts_and_reads_its_own_transcripts() {
        let a = authz();
        a.set_node("n2", &[]).unwrap();
        a.set_session("n2", &Session { id: "s2".into(), ..Default::default() }).unwrap();
        for action in ["GetClaudeToken", "UseClaudeApi"] {
            a.check_node("n1", action, Res::Account("work"), json!({})).unwrap();
        }
        a.check_node("n1", "GetTranscript", Res::Session { node: "n1", id: "s1" }, json!({})).unwrap();
        let e = a.check_node("n1", "GetTranscript", Res::Session { node: "n2", id: "s2" }, json!({})).unwrap_err();
        assert_eq!(e.message(), "not allowed: GetTranscript on this session");
        // A node is not a client: it may not prompt.
        assert!(a.check_node("n1", "Prompt", Res::Session { node: "n1", id: "s1" }, json!({})).is_err());
    }

    #[test]
    fn policies_that_do_not_fit_the_schema_are_refused() {
        let bad = r#"permit (principal, action, resource) when { resource.no_such_attribute == 1 };"#;
        let e = Authz::new(bad, ["phone"], []).err().expect("refused");
        assert!(format!("{e:#}").contains("do not fit the schema"), "{e:#}");
    }
}
