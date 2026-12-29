//! Authorization with Cedar (ADR-0081, phase PHS-20261126-f3e51h item 7): every control call
//! is a request of the schema's actions, allowed or refused by the policy set, against one
//! entity set the hub keeps live as nodes, sessions and accounts change.
//!
//! The hub starts knowing one person, the owner, an admin: every client in the client-token
//! file is a device of theirs, and every node and Claude account is theirs, so the default
//! policies (`default.cedar`) allow what a client token always could. People onboarded from
//! the admin page (ADR-0082, phase item 20) hold their own clients, nodes and accounts.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use anyhow::{Result, anyhow};
use cedar_policy::{
    Authorizer, Context, Decision, Entities, Entity, EntityUid, PolicyId, PolicySet, Request, Schema, ValidationMode,
    Validator,
};
use saarthi_proto::control::v2::Refused;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::event::v1::Session;
use saarthi_proto::failure::fail;
use saarthi_proto::ids::is_id;
use serde_json::{Value, json};
use tonic::Status;

use crate::line::Line;
use crate::who::Who;

/// The schema every request and policy is checked against.
pub const SCHEMA: &str = include_str!("saarthi.cedarschema");
/// The policies the hub starts with.
pub const DEFAULT_POLICIES: &str = include_str!("default.cedar");
/// The hub's own, which hold whatever the others are.
pub const ALWAYS: &str = include_str!("always.cedar");
/// What the one person is called whom the hub knows until others are onboarded (ADR-0082), unless it is told.
pub const OWNER: &str = "owner";

/// What a request is about.
#[derive(Debug, Clone, Copy)]
pub enum Res<'a> {
    Hub,
    Node(&'a str),
    Session {
        node: &'a str,
        id: &'a str,
    },
    Account(&'a str),
    Shell {
        node: &'a str,
        id: &'a str,
    },
    /// A person, whose own clients and apps are theirs to manage (phase item 20).
    Person(&'a str),
}

impl Res<'_> {
    fn uid(&self) -> EntityUid {
        match *self {
            Res::Hub => uid("Hub", "hub"),
            Res::Node(n) => uid("Node", n),
            Res::Session { node, id } => uid("Session", &format!("{node}/{id}")),
            Res::Account(a) => uid("Account", a),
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
            Res::Account(_) => "account",
            Res::Shell { .. } => "shell",
            Res::Person(_) => "person",
        }
    }
}

pub(crate) fn uid(kind: &str, id: &str) -> EntityUid {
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
/// the host), the Claude account (none for the node's own login), the model and the mode. How
/// deep it is below others is said by [`crate::line`].
pub fn spawn_context(node: &str, profile: &str, account: &str, model: &str, mode: &str) -> Value {
    let mut c = json!({
        "profile": r("Profile", &format!("{node}/{profile}")), "model": model, "mode": mode, "depth": 0, "live": 0,
    });
    if !account.is_empty() {
        c["account"] = r("Account", account);
    }
    c
}

/// A resume's or a default account's context: the account, none for the node's own login.
pub fn account_context(account: &str) -> Value {
    if account.is_empty() { json!({}) } else { json!({"account": r("Account", account)}) }
}

pub struct Authz {
    owner: String,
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
    /// Whose the sessions are that an app or a session started, by their ids.
    lines: RwLock<HashMap<String, Line>>,
    /// People offboarded: still entities, for their sessions, in no role.
    retired: RwLock<HashSet<String>>,
    authorizer: Authorizer,
    /// Where each refusal goes to be recorded (phase item 11), once [`Self::record_refusals`]
    /// is called.
    refusals: std::sync::OnceLock<tokio::sync::mpsc::Sender<Refusal>>,
}

/// What a request would come to (phase item 21): see [`Authz::trial`].
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    pub allowed: bool,
    /// The policies that decided it: (`bootstrap` or a stored id, the policy's `@id` or `#n`).
    pub reasons: Vec<(String, String)>,
    pub errors: Vec<String>,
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
        Self::of(OWNER, policies, clients, accounts)
    }

    /// The same of an owner who is called otherwise.
    pub fn of<'a>(
        owner: &str,
        policies: &str,
        clients: impl IntoIterator<Item = &'a str>,
        accounts: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self> {
        let schema = Schema::from_str(SCHEMA).map_err(|e| anyhow!("the authorization schema: {e:?}"))?;
        // The schema's actions and their groups (`read`, `operate`) are entities too: without
        // them a policy on a group matches nothing.
        let actions = Entities::from_entities(std::iter::empty(), Some(&schema))
            .map_err(|e| anyhow!("the schema's actions: {e}"))?;
        let this = Self {
            owner: owner.into(),
            policies: RwLock::new(Arc::new(validated(&schema, &format!("{ALWAYS}\n{policies}"))?)),
            sources: std::sync::Mutex::new((policies.to_string(), Vec::new())),
            bootstrap_source: std::sync::Mutex::new("built in".into()),
            schema,
            entities: RwLock::new(actions),
            known: RwLock::new(HashMap::new()),
            owners: RwLock::new(HashMap::new()),
            lines: RwLock::new(HashMap::new()),
            retired: RwLock::new(HashSet::new()),
            authorizer: Authorizer::new(),
            refusals: std::sync::OnceLock::new(),
        };
        this.upsert(vec![
            ent("Role", "admin", json!({}), &[]),
            ent("Role", "member", json!({}), &[]),
            ent("Role", "monitor", json!({}), &[]),
            ent("Person", owner, json!({"name": owner}), &[("Role", "admin")]),
            ent("Hub", "hub", json!({}), &[]),
        ])?;
        this.upsert(
            clients.into_iter().map(|c| ent("Client", c, json!({"kind": "device"}), &[("Person", owner)])).collect(),
        )?;
        for a in accounts {
            this.set_account(a)?;
        }
        Ok(this)
    }

    /// Whether `who` may do `action` on `res` in `context`, and everybody whom they do it for: the first that may
    /// not is named. A refusal says which action on what kind of thing, and is logged.
    pub fn check(&self, who: &Who, action: &str, res: Res, context: Value) -> Result<(), Status> {
        who.chain().try_for_each(|one| self.check_as(who.principal(), one, action, res, context.clone()))
    }

    /// The same for a node, by its hub id, asking the hub for something of its own (phase item 9).
    pub fn check_node(&self, node: &str, action: &str, res: Res, context: Value) -> Result<(), Status> {
        self.check_as(uid("Node", node), uid("Node", node), action, res, context)
    }

    /// [`Self::check_node`] as a yes or no.
    pub(crate) fn node_may(&self, node: &str, action: &str, res: Res) -> bool {
        self.decide(uid("Node", node), action, res, json!({})).unwrap_or(false)
    }

    /// What the hub's first person is called.
    pub fn owner(&self) -> &str {
        &self.owner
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

    /// A device client of a person, who it acts as; or a machine's, which any program there can use ([`ALWAYS`]).
    pub fn set_client(&self, name: &str, person: &str, machine: bool) -> Result<()> {
        let kind = if machine { "machine" } else { "device" };
        self.owners.write().unwrap().insert(format!("client:{name}"), person.to_string());
        self.upsert(vec![ent("Client", name, json!({"kind": kind}), &[("Person", person)])])
    }

    /// An app of a person's, held to what it was granted; one that does not live has no credential any more.
    pub(crate) fn set_app(&self, id: &str, person: &str, may: &crate::apps::May, lives: bool) -> Result<()> {
        self.owners.write().unwrap().insert(format!("app:{id}"), person.to_string());
        let all = |kind: &str, ids: &[String]| ids.iter().map(|id| r(kind, id)).collect::<Vec<_>>();
        let profiles: Vec<String> =
            may.nodes.iter().flat_map(|n| may.profiles.iter().map(move |p| format!("{n}/{p}"))).collect();
        let grant = json!({
            "nodes": all("Node", &may.nodes), "profiles": all("Profile", &profiles), "accounts": all("Account", &may.accounts),
            "terminal": may.terminal, "bounds": may.bounds, "extras": may.extras, "own_node": may.own_node,
        });
        self.upsert(vec![ent("App", id, json!({"owner": r("Person", person), "grant": grant, "lives": lives}), &[])])
    }

    /// Whether an app may link nodes of its own.
    pub(crate) fn links_nodes(&self, app: &str) -> bool {
        let known = self.known.read().unwrap();
        known.get(&format!("Saarthi::App|{app}")).is_some_and(|a| a["attrs"]["grant"]["own_node"] == true)
    }

    /// A node, by its hub id, that is an app's own, `app:<id>`.
    pub(crate) fn embed_node(&self, node: &str, app: &str) {
        self.owners.write().unwrap().insert(format!("app of {node}"), app.to_string());
    }

    fn node_entity(&self, node: &str) -> Value {
        let owner = self.owner_of(&format!("nodeid:{node}"));
        let mut e = ent("Node", node, json!({"owner": r("Person", &owner), "shared_with": []}), &[]);
        if let Some(app) =
            self.owners.read().unwrap().get(&format!("app of {node}")).and_then(|a| a.strip_prefix("app:"))
        {
            e["attrs"]["app"] = r("App", app);
        }
        e
    }

    /// Whoever goes by this name in the record, as [`Who`] writes it: a client, or an app by its id.
    fn by_name(&self, name: &str) -> Who {
        match name.strip_prefix("app:") {
            Some(id) => Who::App { id: id.into(), person: self.owner_of(name), token: String::new() },
            None => Who::client(name, &self.owner_of(&format!("client:{name}"))),
        }
    }

    /// The person a node's token is held by, before it registers.
    pub fn own_node(&self, name: &str, person: &str) {
        self.owners.write().unwrap().insert(format!("node:{name}"), person.to_string());
    }

    /// Whose a session is: the person of whoever launched it, else its node's.
    pub fn whose(&self, s: &Session) -> String {
        self.line(&s.node_id, s).person
    }

    /// The app that a session is of, if any, by its id.
    pub(crate) fn app_of(&self, s: &Session) -> Option<String> {
        self.line(&s.node_id, s).app
    }

    /// Who launched a session, or the first of those above it.
    pub(crate) fn first_of(&self, s: &Session) -> String {
        self.line(&s.node_id, s).launcher
    }

    /// Whose a session is and what stands above it: as it was written down when an app or a session started it, and else
    /// by who launched it.
    pub(crate) fn line(&self, node: &str, s: &Session) -> Line {
        if let Some(line) = self.lines.read().unwrap().get(&s.id) {
            return line.clone();
        }
        let owners = self.owners.read().unwrap();
        let owner = owners.get(&s.launched_by).or_else(|| owners.get(&format!("nodeid:{node}")));
        let owner = s.launched_by.strip_prefix("person:").map(str::to_string).or_else(|| owner.cloned());
        Line {
            person: owner.unwrap_or_else(|| self.owner.clone()),
            app: s.launched_by.strip_prefix("app:").map(str::to_string),
            above: Vec::new(),
            launcher: s.launched_by.clone(),
        }
    }

    /// Whom something is for that is known by who launched it alone, as what is left of a session that was deleted.
    pub(crate) fn person_for(&self, session: &str, launched_by: &str) -> String {
        if let Some(line) = self.lines.read().unwrap().get(session) {
            return line.person.clone();
        }
        launched_by.strip_prefix("person:").map_or_else(|| self.owner_of(launched_by), str::to_string)
    }

    /// Whose a client was that is no more: what it launched stays theirs.
    pub(crate) fn once_held(&self, kind: &str, name: &str, person: &str) {
        self.owners.write().unwrap().entry(format!("{kind}:{name}")).or_insert_with(|| person.to_string());
    }

    pub(crate) fn set_line(&self, session: &str, line: Line) {
        self.lines.write().unwrap().insert(session.to_string(), line);
    }

    pub(crate) fn forget_line(&self, session: &str) {
        self.lines.write().unwrap().remove(session);
    }

    /// The person holding `key` (`client:<name>`, `node:<name>`, `nodeid:<id>`), else the
    /// owner.
    pub(crate) fn owner_of(&self, key: &str) -> String {
        self.owners.read().unwrap().get(key).cloned().unwrap_or_else(|| self.owner.clone())
    }

    /// Whether `one` may, who is the caller, `principal`, or whom that acts for.
    fn check_as(
        &self,
        principal: EntityUid,
        one: EntityUid,
        action: &str,
        res: Res,
        context: Value,
    ) -> Result<(), Status> {
        let reason = match self.decide(one.clone(), action, res, context) {
            Ok(true) => return Ok(()),
            Ok(false) if one != principal => {
                tracing::info!(%principal, %one, %action, resource = %res.uid(), "refused, as whom it acts for may not");
                format!("refused by the policies to {one}, for whom this acts")
            }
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
        let refused =
            Refused { action: action.to_string(), resource: res.uid().to_string(), reason: reason.to_string() };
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
        Err(fail(format!("not allowed: {action} on this {}", res.kind()), Why::Refused(refused)))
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

    /// [`Self::check`] as a yes or no, for what is listed or offered: a refusal there is not logged.
    pub fn allows(&self, who: &Who, action: &str, res: Res, context: Value) -> bool {
        // Whatever a hub before 0.32 took from a node as an id is shown to nobody who may paste it.
        if let Res::Session { id, .. } | Res::Shell { id, .. } = res
            && !is_id(id)
        {
            return false;
        }
        who.chain().all(|one| self.decide(one, action, res, context.clone()).unwrap_or(false))
    }

    /// Whether a client's person may do an admin's work, and so the client.
    pub(crate) fn is_admin(&self, client: &str) -> bool {
        self.allows(&self.by_name(client), "ManageTokens", Res::Hub, json!({}))
    }

    /// Whether a person's word on a label is for everybody, and so for what a quota counts (ADR-0117).
    pub(crate) fn decides(&self, person: &str) -> bool {
        self.allows(&Who::Person(person.into()), "ManageLabelRules", Res::Hub, json!({}))
    }

    /// Whether a notification reaches `client`, or with `None` the owner, who the ntfy topic is for: one about a session
    /// whom the policies let hear of that, one about an account who may see it, and one about a machine who may read its
    /// health. What is about none of them is for who may read the audit. Of an account that is only shared with somebody
    /// they hear when a window of it is wholly used up, and of the quotas that hold them ([`Self::notifies_of`]): `holds` are
    /// the people, and the apps.
    pub fn notifies(&self, client: Option<&str>, push: &Value) -> bool {
        self.notifies_of(client, push, &[])
    }

    pub(crate) fn notifies_of(&self, client: Option<&str>, push: &Value, holds: &[String]) -> bool {
        let who = client.map_or_else(|| Who::Person(self.owner.clone()), |name| self.by_name(name));
        let of = |key: &str| push[key].as_str().filter(|name| !name.is_empty());
        // What is said to one person, whatever it is about, is no other's to hear, nor an app's.
        if let Some(to) = of("to") {
            return !matches!(who, Who::App { .. }) && who.person() == to;
        }
        let (action, on) = match (of("node_id"), of("session_id"), of("account")) {
            (Some(node), Some(id), _) => ("Notify", Res::Session { node, id }),
            (_, _, Some(account)) => ("ViewAccount", Res::Account(account)),
            (Some(node), None, None) => ("GetHealth", Res::Node(node)),
            _ => ("ViewAudit", Res::Hub),
        };
        let of_theirs = || match of("quota") {
            Some(_) => match &who {
                Who::App { .. } => holds.contains(&who.launcher()),
                _ => holds.iter().any(|p| p == who.person()),
            },
            None => push["used_up"] == true,
        };
        if let (None, Some(account)) = (of("session_id"), of("account"))
            && !self.knows_all(&who, account)
            && !of_theirs()
        {
            return false;
        }
        // A machine's limits are its person's own login's.
        if let (Some(node), "GetHealth") = (of("node_id"), action)
            && self.owner_of(&format!("nodeid:{node}")) != who.person()
        {
            return false;
        }
        self.allows(&who, action, on, json!({}))
    }

    fn decide(&self, principal: EntityUid, action: &str, res: Res, context: Value) -> Result<bool> {
        let action = EntityUid::from_type_name_and_id("Saarthi::Action".parse()?, action.parse()?);
        let context =
            Context::from_json_value(context, Some((&self.schema, &action))).map_err(|e| anyhow!("context: {e}"))?;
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

    /// Whether a member's sessions may use an account of their own. A bootstrap file from before 0.31 lacks the policy for
    /// it, `member-use`, and nothing is put in its place: the file is somebody's, and may mean it.
    pub fn members_may_use_accounts(&self) -> Result<bool> {
        let (bootstrap, stored) = self.sources.lock().unwrap().clone();
        let asked = Self::new(&bootstrap, [], [])?;
        asked.set_stored(stored)?;
        asked.set_person("somebody", "member")?;
        asked.set_account_of("theirs", "somebody", &[])?;
        Ok(asked.allows(&Who::Person("somebody".into()), "UseAccount", Res::Account("theirs"), json!({})))
    }

    /// Says so in the log when they may not.
    pub fn warn_of_members(&self) {
        if !self.members_may_use_accounts().unwrap_or(true) {
            tracing::warn!(
                from = %self.bootstrap().1,
                "the policies have no `member-use`: every session of a member's is refused under every account of this hub. \
                 It is in saarthi's default.cedar. If that is meant, there is nothing to do"
            );
        }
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

    /// The stored policies in force, by id.
    pub fn stored(&self) -> Vec<(String, String)> {
        self.sources.lock().unwrap().1.clone()
    }

    /// What a request would come to under the bootstrap policies and `stored` in place of
    /// the stored ones (phase item 21), against the entities as they are now: allowed or
    /// not, the policies that decided it (each named by where it is, `bootstrap` or a stored
    /// id, and its `@id` or place there) and any errors evaluating them. `stored` that does
    /// not fit the schema is an error, as it would be refused if saved.
    pub fn trial(
        &self,
        stored: &[(String, String)],
        principal: (&str, &str),
        action: &str,
        resource: (&str, &str),
        mut context: Value,
    ) -> Result<Trial> {
        // What whoever tries a start need not say.
        if let (true, Some(c)) = (action == "Spawn", context.as_object_mut()) {
            for (what, usual) in [("mode", json!("")), ("depth", json!(0)), ("live", json!(0))] {
                c.entry(what).or_insert(usual);
            }
        }
        const PRINCIPALS: [&str; 5] = ["Person", "Client", "App", "Session", "Node"];
        const RESOURCES: [&str; 7] = ["Session", "Node", "Account", "Shell", "Hub", "Person", "Profile"];
        if !PRINCIPALS.contains(&principal.0) {
            return Err(anyhow!("a principal is a Person, Client, App, Session or Node"));
        }
        if !RESOURCES.contains(&resource.0) {
            return Err(anyhow!("a resource is a {}", RESOURCES.join(", ")));
        }
        let entity = |(kind, id): (&str, &str)| -> Result<EntityUid> {
            Ok(EntityUid::from_type_name_and_id(
                format!("Saarthi::{kind}").parse()?,
                id.parse().map_err(|e| anyhow!("{kind} id {id:?}: {e}"))?,
            ))
        };
        let bootstrap = self.sources.lock().unwrap().0.clone();
        // Checked as saving would check it, then labelled part by part.
        self.fit(stored)?;
        let mut set = PolicySet::new();
        for (part, text) in [("always", ALWAYS), ("bootstrap", bootstrap.as_str())]
            .into_iter()
            .chain(stored.iter().map(|(i, t)| (i.as_str(), t.as_str())))
        {
            let parsed = PolicySet::from_str(&by_todays_names(text)).map_err(|e| anyhow!("{part}: {e}"))?;
            let mut policies: Vec<_> = parsed.policies().collect();
            policies.sort_by_key(|p| p.id().to_string());
            for (n, p) in policies.into_iter().enumerate() {
                let name = p.annotation("id").map(str::to_string).unwrap_or_else(|| format!("#{}", n + 1));
                set.add(p.new_id(PolicyId::new(format!("{part}/{name}")))).map_err(|e| anyhow!("{part}: {e}"))?;
            }
        }
        let action = EntityUid::from_type_name_and_id(
            "Saarthi::Action".parse()?,
            action.parse().map_err(|e| anyhow!("action {action:?}: {e}"))?,
        );
        let context = Context::from_json_value(context, Some((&self.schema, &action)))
            .map_err(|e| anyhow!("the context: {e}"))?;
        let request = Request::new(entity(principal)?, action, entity(resource)?, context, Some(&self.schema))
            .map_err(|e| anyhow!("the request does not fit the schema: {e}"))?;
        let entities = self.entities.read().unwrap();
        let answer = self.authorizer.is_authorized(&request, &set, &entities);
        let mut reasons: Vec<(String, String)> = answer
            .diagnostics()
            .reason()
            .map(|id| {
                let id = id.to_string();
                let (part, name) = id.split_once('/').unwrap_or((&id, ""));
                (part.to_string(), name.to_string())
            })
            .collect();
        reasons.sort();
        Ok(Trial {
            allowed: answer.decision() == Decision::Allow,
            reasons,
            errors: answer.diagnostics().errors().map(|e| e.to_string()).collect(),
        })
    }

    /// Whether the bootstrap policies with `stored` in place of the stored ones fit the
    /// schema, as saving them would require; the error names the policy that does not.
    pub fn fit(&self, stored: &[(String, String)]) -> Result<()> {
        let mut whole = self.sources.lock().unwrap().0.clone();
        for (id, text) in stored {
            validated(&self.schema, text).map_err(|e| anyhow!("policy {id}: {e:#}"))?;
            whole.push('\n');
            whole.push_str(text);
        }
        validated(&self.schema, &whole)?;
        Ok(())
    }

    /// The schema's actions, without the groups (`read`, `operate`, ...), for the page.
    pub fn actions(&self) -> Vec<String> {
        let mut actions: Vec<String> = self
            .schema
            .actions()
            .map(|a| a.id().unescaped().to_string())
            .filter(|a| a.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
            .collect();
        actions.sort();
        actions
    }

    /// The ids of the entities the hub knows, by type, at most `each` of a type, for the page
    /// to suggest.
    pub fn entity_ids(&self, each: usize) -> std::collections::BTreeMap<String, Vec<String>> {
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for k in self.known.read().unwrap().keys() {
            let Some((kind, id)) = k.split_once('|') else { continue };
            let kind = kind.trim_start_matches("Saarthi::");
            if kind == "Role" {
                continue;
            }
            let ids = out.entry(kind.to_string()).or_default();
            if ids.len() < each {
                ids.push(id.to_string());
            }
        }
        for ids in out.values_mut() {
            ids.sort();
        }
        out
    }

    fn swap(&self, bootstrap: &str, stored: &[(String, String)]) -> Result<()> {
        // Each part alone first, so an error names the part.
        PolicySet::from_str(bootstrap).map_err(|e| anyhow!("the bootstrap policies do not parse: {e}"))?;
        for (id, text) in stored {
            validated(&self.schema, text).map_err(|e| anyhow!("policy {id}: {e:#}"))?;
        }
        let mut text = format!("{ALWAYS}\n{bootstrap}");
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
        let mut ents = vec![self.node_entity(node)];
        for (name, sandboxed) in std::iter::once((String::new(), false)).chain(profiles.iter().cloned()) {
            ents.push(ent(
                "Profile",
                &format!("{node}/{name}"),
                json!({"node": r("Node", node), "sandboxed": sandboxed}),
                &[],
            ));
        }
        self.upsert(ents)
    }

    /// The hub's id for a node whose token is `name`'s, so the node is its token's person's.
    pub fn name_node(&self, id: &str, name: &str) {
        let owner = self.owner_of(&format!("node:{name}"));
        self.owners.write().unwrap().insert(format!("nodeid:{id}"), owner);
    }

    /// A session as stored: its node, its owner (the person of whoever launched it, else
    /// the node's), who launched it and what it stands below, how it runs, and its labels as tags.
    pub fn set_session(&self, node: &str, s: &Session) -> Result<()> {
        self.upsert(vec![self.session_entity(node, s)])
    }

    fn session_entity(&self, node: &str, s: &Session) -> Value {
        let line = self.line(node, s);
        let above: Vec<String> = line.above.iter().map(|id| format!("{node}/{id}")).collect();
        let mut e = ent(
            "Session",
            &format!("{node}/{}", s.id),
            json!({
                "node": r("Node", node), "owner": r("Person", &line.person), "launched_by": s.launched_by,
                "profile": r("Profile", &format!("{node}/{}", s.profile)), "mode": crate::control::runs_in(s),
                "only_plans": crate::control::only_plans(s),
            }),
            &above.iter().map(|id| ("Session", id.as_str())).collect::<Vec<_>>(),
        );
        if let Some(app) = &line.app {
            e["attrs"]["app"] = r("App", app);
        }
        if !s.account.is_empty() {
            e["attrs"]["account"] = r("Account", &s.account);
        }
        e["tags"] = json!(s.labels);
        e
    }

    /// Every node and session the hub has recorded, at start, in one update.
    pub async fn fill(&self, db: &crate::db::Db) -> Result<()> {
        let mut ents = Vec::new();
        *self.lines.write().unwrap() = db.lines().await?;
        for n in db.nodes().await? {
            if n.app.starts_with("app:") {
                self.own_node(&n.name, &self.owner_of(&n.app));
                self.embed_node(&n.id, &n.app);
            }
            self.name_node(&n.id, &n.name);
            ents.push(self.node_entity(&n.id));
            ents.push(ent(
                "Profile",
                &format!("{}/", n.id),
                json!({"node": r("Node", &n.id), "sandboxed": false}),
                &[],
            ));
        }
        let sessions = db.sessions(&Default::default()).await?;
        ents.extend(sessions.iter().map(|s| self.session_entity(&s.node_id, s)));
        tracing::info!(entities = ents.len(), "authorization entities loaded");
        self.upsert(ents)
    }

    pub fn set_account(&self, name: &str) -> Result<()> {
        self.set_account_of(name, &self.owner, &[])
    }

    /// An account of a person's (phase item 20), and whom it is shared with.
    pub fn set_account_of(&self, name: &str, person: &str, with: &[String]) -> Result<()> {
        self.owners.write().unwrap().insert(format!("account:{name}"), person.to_string());
        let with: Vec<Value> = with.iter().map(|p| r("Person", p)).collect();
        self.upsert(vec![ent("Account", name, json!({"owner": r("Person", person), "shared_with": with}), &[])])
    }

    /// Whether `who` is told of an account whatever there is: its owner, and people who read everything. Whoever may see it
    /// beside them has it by being shared with, and an app has its own part of it.
    pub(crate) fn knows_all(&self, who: &Who, account: &str) -> bool {
        let person = match who {
            Who::Client { person, .. } | Who::Person(person) => person,
            Who::App { .. } | Who::Session { .. } | Who::Socket => return false,
        };
        let role =
            self.known.read().unwrap().get(&format!("Saarthi::Person|{person}")).map(|p| p["parents"][0]["id"].clone());
        self.owner_of(&format!("account:{account}")) == *person || role.is_some_and(|r| r == "admin" || r == "monitor")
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
        let changed: Vec<Value> = ents.into_iter().filter(|e| known.get(&key(e)) != Some(e)).collect();
        if changed.is_empty() {
            return Ok(());
        }
        let parsed = changed
            .iter()
            .map(|e| {
                Entity::from_json_value(e.clone(), Some(&self.schema))
                    .map_err(|err| anyhow!("entity {}: {err}", e["uid"]))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut entities = self.entities.write().unwrap();
        *entities =
            entities.clone().upsert_entities(parsed, Some(&self.schema)).map_err(|e| anyhow!("entities: {e}"))?;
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
            Ok(()) => {
                tracing::info!(path = %path.display(), "bootstrap policies read again");
                authz.warn_of_members();
            }
            Err(e) => {
                tracing::error!(path = %path.display(), error = %format!("{e:#}"), "bootstrap policies refused; the ones in force stay")
            }
        }
        last = text;
    }
}

/// What a policy written for a hub of 0.29 calls things (ADR-0103), and their names today.
const RENAMED: [(&str, &str); 6] = [
    ("Saarthi::ClaudeAccount", "Saarthi::Account"),
    ("\"SetClaudeTokenExpiry\"", "\"SetAccountExpiry\""),
    ("\"SetClaudeTokenModel\"", "\"SetAccountModel\""),
    ("\"SetDefaultClaudeToken\"", "\"SetDefaultAccount\""),
    ("\"GetClaudeToken\"", "\"GetAccount\""),
    ("\"UseClaudeApi\"", "\"UseAccount\""),
];

/// A policy's text by today's names. Each is read so, in the file and among those stored, and a stored one is
/// written so when the record is moved: one that forbids something must not stop to.
pub fn by_todays_names(text: &str) -> String {
    RENAMED.iter().fold(text.to_string(), |text, (was, is)| text.replace(was, is))
}

/// `text` as a policy set, refused unless it validates against `schema`.
fn validated(schema: &Schema, text: &str) -> Result<PolicySet> {
    let policies =
        PolicySet::from_str(&by_todays_names(text)).map_err(|e| anyhow!("the policies do not parse: {e}"))?;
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
        a.set_session("n1", &Session { id: "s1".into(), launched_by: "client:phone".into(), ..Default::default() })
            .unwrap();
        a.set_shell("n1", "sh1").unwrap();
        a
    }

    /// The caller that a device called so is.
    fn who(name: &str) -> Who {
        Who::client(name, OWNER)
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
        for action in [
            "ViewSession",
            "StreamSession",
            "History",
            "SessionAbout",
            "TaskOutput",
            "Prompt",
            "Interrupt",
            "Unqueue",
            "Resolve",
            "SetModel",
            "SetPermissionMode",
            "StopTask",
            "Kill",
            "DeleteSession",
            "SetLabels",
        ] {
            a.check(&who("phone"), action, session, json!({})).unwrap();
        }
        a.check(&who("ctl"), "Resume", session, account_context("work")).unwrap();
        a.check(&who("ctl"), "Resume", session, account_context("")).unwrap();
        a.check(&who("ctl"), "SwitchAccount", session, account_context("work")).unwrap();
        for action in ["ViewNode", "GetHealth", "SetKeepAwake", "ServiceRequest", "Terminal", "ListShells", "Exec"] {
            a.check(&who("phone"), action, Res::Node("n1"), json!({})).unwrap();
        }
        a.check(&who("phone"), "Spawn", Res::Node("n1"), spawn_context("n1", "", "work", "", "")).unwrap();
        a.check(&who("phone"), "Spawn", Res::Node("n1"), spawn_context("n1", "sandbox", "", "opus", "")).unwrap();
        a.check(&who("phone"), "SetDefaultAccount", Res::Node("n1"), account_context("work")).unwrap();
        a.check(&who("phone"), "SetDefaultAccount", Res::Node("n1"), account_context("")).unwrap();
        a.check(&who("phone"), "KillShell", Res::Shell { node: "n1", id: "sh1" }, json!({})).unwrap();
        for action in ["ViewAccount", "SetAccountExpiry", "SetAccountModel"] {
            a.check(&who("phone"), action, Res::Account("work"), json!({})).unwrap();
        }
        for action in ["RegisterPush", "Notifications"] {
            a.check(&who("phone"), action, Res::Hub, json!({})).unwrap();
        }
    }

    /// Whoever trusts a folder has programs of it run as its machine's person (ADR-0114): so nobody does it for them, whatever
    /// the policies permit.
    #[test]
    fn a_folder_is_trusted_by_its_machines_person_alone() {
        let all = r#"@id("all") permit (principal, action, resource);"#;
        for policies in [DEFAULT_POLICIES, all] {
            let a = Authz::new(policies, ["phone"], ["work"]).unwrap();
            for (name, role) in [("ana", "member"), ("ben", "member"), ("mo", "monitor")] {
                a.set_person(name, role).unwrap();
                a.set_client(&format!("{name}s"), name, false).unwrap();
            }
            a.set_client("box", "owner", true).unwrap();
            a.set_node("n1", &[]).unwrap();
            let grant = crate::apps::May {
                nodes: vec!["n1".into()],
                terminal: true,
                bounds: true,
                extras: true,
                ..Default::default()
            };
            a.set_app("a1", "owner", &grant, true).unwrap();
            let may = |who: &Who| a.check(who, "TrustFolder", Res::Node("n1"), json!({})).map_err(|e| e.code());
            may(&who("phone")).unwrap();
            may(&Who::Person("owner".into())).unwrap();
            let app = Who::App { id: "a1".into(), person: "owner".into(), token: String::new() };
            let session = Who::Session {
                id: "s1".into(),
                node: "n1".into(),
                person: "owner".into(),
                app: None,
                first: "client:phone".into(),
            };
            for never in [&app, &session, &who("box"), &Who::Socket] {
                assert_eq!(may(never), Err(tonic::Code::PermissionDenied), "{never:?}");
            }
            if policies == DEFAULT_POLICIES {
                for other in ["ana", "mo"] {
                    assert_eq!(may(&Who::client(&format!("{other}s"), other)), Err(tonic::Code::PermissionDenied));
                }
            }
        }
    }

    #[test]
    fn a_principal_the_hub_does_not_know_is_refused() {
        let a = authz();
        let e = a.check(&who("stranger"), "ViewSession", Res::Session { node: "n1", id: "s1" }, json!({})).unwrap_err();
        assert_eq!(e.code(), tonic::Code::PermissionDenied);
        assert_eq!(e.message(), "not allowed: ViewSession on this session");
        // An action the schema does not have is refused too, not an error.
        assert!(!a.allows(&who("phone"), "Nonsense", Res::Hub, json!({})));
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
        assert!(a.allows(&who("phone"), "Kill", res, json!({})));
        s.labels.insert("keep".into(), "true".into());
        a.set_session("n1", &s).unwrap();
        assert!(!a.allows(&who("phone"), "Kill", res, json!({})));
        assert!(a.allows(&who("phone"), "Prompt", res, json!({})));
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
        assert!(a.allows(&who("phone"), "Resolve", ci, json!({})));
        assert!(
            a.notifies(Some("phone"), &json!({"node_id": "n1", "session_id": "s2"}))
                && a.notifies(None, &json!({"node_id": "n1", "session_id": "s2"}))
        );

        a.set_stored(vec![("ci".into(), app.into())]).unwrap();
        assert!(!a.allows(&who("phone"), "Resolve", ci, json!({})));
        assert!(a.allows(&who("ci"), "Resolve", ci, json!({})));
        assert!(
            !a.notifies(Some("phone"), &json!({"node_id": "n1", "session_id": "s2"}))
                && !a.notifies(None, &json!({"node_id": "n1", "session_id": "s2"}))
        );
        assert!(a.notifies(Some("ci"), &json!({"node_id": "n1", "session_id": "s2"})));
        // Still a session the phone reads, and the phone's own as before.
        assert!(a.allows(&who("phone"), "ViewSession", ci, json!({})));
        assert!(a.allows(&who("phone"), "Resolve", Res::Session { node: "n1", id: "s1" }, json!({})));
        assert!(
            a.notifies(Some("phone"), &json!({"node_id": "n1", "session_id": "s1"}))
                && a.notifies(None, &json!({"node_id": "n1", "session_id": "s1"}))
        );
    }

    /// Of an account that is shared with ana she hears when it is used up and what her quota says; its owner hears all of it.
    #[test]
    fn who_an_account_is_shared_with_hears_what_stops_them() {
        let a = authz();
        for (name, role) in [("ana", "member"), ("bo", "member"), ("mo", "monitor")] {
            a.set_person(name, role).unwrap();
            a.set_client(&format!("{name}s"), name, false).unwrap();
        }
        a.set_account_of("work", OWNER, &["ana".into()]).unwrap();
        let hears = |push: &Value, holds: &[&str]| {
            let holds: Vec<String> = holds.iter().map(|h| h.to_string()).collect();
            ["phone", "anas", "bos", "mos"].map(|c| a.notifies_of(Some(c), push, &holds))
        };
        let window = |used_up| json!({"account": "work", "node_id": "n1", "used_up": used_up});
        assert_eq!(hears(&window(false), &[]), [true, false, false, true]);
        assert_eq!(hears(&window(true), &[]), [true, true, false, true]);
        assert_eq!(hears(&json!({"account": "work", "kind": "token"}), &[]), [true, false, false, true]);
        let quota = json!({"account": "work", "quota": "q_1"});
        assert_eq!(hears(&quota, &["owner"]), [true, false, false, true]);
        assert_eq!(hears(&quota, &["ana", "owner"]), [true, true, false, true]);
        a.set_account_of("work", OWNER, &[]).unwrap();
        assert_eq!(hears(&window(true), &["ana"]), [true, false, false, true]);
        // What is said to her alone she hears when she has it no more, and the owner and a monitor do not.
        assert_eq!(hears(&json!({"to": "ana", "account": "work"}), &[]), [false, true, false, false]);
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
        assert!(!a.allows(&who("phone"), "ViewSession", res, json!({})));
        assert!(!a.allows(&who("phone"), "StreamSession", res, json!({})));
        assert!(a.allows(&who("phone"), "Kill", res, json!({})));
    }

    /// What a sandbox holds, no policy lets out by way of another machine, where nobody knows the session's directory.
    #[test]
    fn a_session_in_a_sandbox_starts_none_on_another_machine_whatever_the_policies() {
        let a = Authz::new(DEFAULT_POLICIES, ["phone"], []).unwrap();
        a.set_stored(vec![("all".into(), "permit (principal, action, resource);".into())]).unwrap();
        a.set_node("n1", &[("box".into(), true)]).unwrap();
        a.set_node("n2", &[("box".into(), true)]).unwrap();
        for (id, profile) in [("boxed", "box"), ("host", "")] {
            let s = Session {
                id: id.into(),
                profile: profile.into(),
                launched_by: "client:phone".into(),
                ..Default::default()
            };
            a.set_session("n1", &s).unwrap();
        }
        let starts = |id: &str, node: &str| {
            let first = "client:phone".to_string();
            let who = Who::Session { id: id.into(), node: "n1".into(), person: OWNER.into(), app: None, first };
            a.allows(&who, "Spawn", Res::Node(node), spawn_context(node, "", "", "", ""))
        };
        assert!(starts("boxed", "n1") && !starts("boxed", "n2"));
        assert!(starts("host", "n1") && starts("host", "n2"));
    }

    /// A policy written before there was such a right gives none of them.
    #[test]
    fn a_permit_on_operating_gives_nothing_beside_a_persons_settings() {
        let shared = r#"
            permit (principal == Saarthi::Client::"guest", action in Saarthi::Action::"operate", resource);
        "#;
        let a = Authz::new(&format!("{DEFAULT_POLICIES}\n{shared}"), ["phone"], []).unwrap();
        a.set_node("n1", &[]).unwrap();
        a.set_person("gus", "member").unwrap();
        a.set_client("guest", "gus", false).unwrap();
        assert!(a.allows(&who("guest"), "Spawn", Res::Node("n1"), spawn_context("n1", "", "", "", "")));
        for right in ["AddSystemPrompt", "AllowTools", "ForbidTools", "LendVariables", "LendServers"] {
            assert!(!a.allows(&who("guest"), right, Res::Node("n1"), json!({})), "{right}");
            assert!(a.allows(&who("phone"), right, Res::Node("n1"), json!({})), "{right}");
        }
        let all = r#"permit (principal, action in Saarthi::Action::"beside", resource);"#;
        a.set_stored(vec![("all".into(), all.into())]).unwrap();
        assert!(a.allows(&who("guest"), "AllowTools", Res::Node("n1"), json!({})));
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
            ent(
                "Session",
                "n2/s2",
                json!({"node": r("Node", "n2"), "owner": r("Person", "ana"), "launched_by": "client:ana-phone", "profile": r("Profile", "n2/"), "mode": "", "only_plans": false}),
                &[],
            ),
        ])
        .unwrap();
        let owners = Res::Session { node: "n1", id: "s1" };
        let hers = Res::Session { node: "n2", id: "s2" };
        assert!(!a.allows(&who("ana-phone"), "ViewSession", owners, json!({})));
        assert!(a.allows(&who("ana-phone"), "ViewSession", hers, json!({})));
        assert!(a.allows(&who("ana-phone"), "Prompt", hers, json!({})));
        assert!(!a.allows(&who("ana-phone"), "Spawn", Res::Node("n1"), spawn_context("n1", "", "", "", "")));
        // Her own node's login is hers to spawn under; the owner's Claude account is not.
        assert!(a.allows(&who("ana-phone"), "Spawn", Res::Node("n2"), spawn_context("n2", "", "", "", "")));
        assert!(!a.allows(&who("ana-phone"), "Spawn", Res::Node("n2"), spawn_context("n2", "", "work", "", "")));
        // Nor may she move her session onto it (ADR-0086).
        assert!(!a.allows(&who("ana-phone"), "SwitchAccount", hers, account_context("work")));
        // Nor go on with it under that.
        assert!(!a.allows(&who("ana-phone"), "Resume", hers, account_context("work")));
        assert!(a.allows(&who("ana-phone"), "Resume", hers, account_context("")));
        assert!(a.allows(&who("mo-tv"), "ViewSession", owners, json!({})));
        assert!(a.allows(&who("mo-tv"), "StreamSession", hers, json!({})));
        // Reading is not carrying on: a monitor may not resume, so not fork (ADR-0087).
        assert!(!a.allows(&who("mo-tv"), "Resume", owners, account_context("work")));
        assert!(!a.allows(&who("ana-phone"), "Resume", owners, account_context("")));
        assert!(!a.allows(&who("mo-tv"), "Kill", owners, json!({})));
        assert!(!a.allows(&who("mo-tv"), "Terminal", Res::Node("n1"), json!({})));
    }

    #[test]
    fn stored_policies_apply_at_once_and_one_that_does_not_fit_changes_nothing() {
        let a = authz();
        let node = Res::Node("n1");
        assert!(a.allows(&who("phone"), "ListShells", node, json!({})));
        let no_shells = r#"forbid (principal, action == Saarthi::Action::"ListShells", resource);"#;
        a.set_stored(vec![("no-shells".into(), no_shells.into())]).unwrap();
        assert!(!a.allows(&who("phone"), "ListShells", node, json!({})));
        let bad = r#"forbid (principal, action, resource) when { resource.nope };"#;
        let e = a.set_stored(vec![("no-shells".into(), no_shells.into()), ("bad".into(), bad.into())]).unwrap_err();
        assert!(format!("{e:#}").starts_with("policy bad:"), "{e:#}");
        // Still the set before.
        assert!(!a.allows(&who("phone"), "ListShells", node, json!({})));
        assert!(a.allows(&who("phone"), "Prompt", Res::Session { node: "n1", id: "s1" }, json!({})));
        a.set_stored(Vec::new()).unwrap();
        assert!(a.allows(&who("phone"), "ListShells", node, json!({})));
        // A bootstrap set without the admin's permit allows only what it says.
        a.set_bootstrap(r#"permit (principal, action == Saarthi::Action::"ViewNode", resource);"#, "test").unwrap();
        assert!(a.allows(&who("phone"), "ViewNode", node, json!({})));
        assert!(!a.allows(&who("phone"), "ListShells", node, json!({})));
        assert_eq!(a.bootstrap().1, "test");
    }

    #[test]
    fn a_node_runs_under_its_owners_accounts_and_reads_its_own_transcripts() {
        let a = authz();
        a.set_node("n2", &[]).unwrap();
        a.set_session("n2", &Session { id: "s2".into(), ..Default::default() }).unwrap();
        for action in ["GetAccount", "UseAccount"] {
            a.check_node("n1", action, Res::Account("work"), json!({})).unwrap();
        }
        a.check_node("n1", "GetTranscript", Res::Session { node: "n1", id: "s1" }, json!({})).unwrap();
        let e = a.check_node("n1", "GetTranscript", Res::Session { node: "n2", id: "s2" }, json!({})).unwrap_err();
        assert_eq!(e.message(), "not allowed: GetTranscript on this session");
        // A node is not a client: it may not prompt.
        assert!(a.check_node("n1", "Prompt", Res::Session { node: "n1", id: "s1" }, json!({})).is_err());
    }

    /// What acts as the person is theirs alone, whoever may prompt (ADR-0120).
    #[test]
    fn nobody_acts_as_the_person_whose_session_it_is_but_they() {
        let a = authz();
        a.set_person("ana", "admin").unwrap();
        a.set_client("anas", "ana", false).unwrap();
        let on = Res::Session { node: "n1", id: "s1" };
        let ana = Who::client("anas", "ana");
        let session = Who::Session {
            id: "s1".into(),
            node: "n1".into(),
            person: OWNER.into(),
            app: None,
            first: "client:phone".into(),
        };
        let may = |who: &Who| a.allows(who, "ActAsPerson", on, json!({}));
        assert!(may(&who("phone")) && may(&Who::Person(OWNER.into())));
        assert!(a.allows(&ana, "Prompt", on, json!({})) && !may(&ana) && !may(&session));
        // A permit on all that is done with a session is no more than it was.
        let all = |action: &str| {
            let text = format!(r#"permit (principal in Saarthi::Person::"ana", action {action}, resource);"#);
            a.set_stored(vec![("ana".into(), text)]).unwrap();
        };
        all(r#"in Saarthi::Action::"operate""#);
        assert!(!may(&ana));
        all(r#"== Saarthi::Action::"ActAsPerson""#);
        assert!(may(&ana) && !may(&session));
    }

    /// Said by what comes of it and not by a name: a policy of one's own may give the same, stored or in the file.
    #[test]
    fn a_policy_file_from_before_member_use_is_known_as_one() {
        let a = authz();
        assert!(a.members_may_use_accounts().unwrap());
        let i = DEFAULT_POLICIES.find("@id(\"member-use\")").unwrap();
        let j = i + DEFAULT_POLICIES[i..].find("};").unwrap() + 2;
        let (its, old) = (&DEFAULT_POLICIES[i..j], format!("{}{}", &DEFAULT_POLICIES[..i], &DEFAULT_POLICIES[j..]));
        a.set_bootstrap(&old, "a file").unwrap();
        assert!(!a.members_may_use_accounts().unwrap());
        a.set_stored(vec![("mine".into(), its.replace("member-use", "mine"))]).unwrap();
        assert!(a.members_may_use_accounts().unwrap());
    }

    #[test]
    fn a_policy_by_the_names_of_029_does_what_it_did() {
        let a = authz();
        a.set_account("personal").unwrap();
        let old = r#"forbid (principal, action in [Saarthi::Action::"SetClaudeTokenExpiry", Saarthi::Action::"SetClaudeTokenModel"], resource)
            when { resource is Saarthi::ClaudeAccount && resource == Saarthi::ClaudeAccount::"personal" };"#;
        let may = |a: &Authz| a.allows(&who("phone"), "SetAccountExpiry", Res::Account("personal"), json!({}));
        assert!(may(&a));
        a.set_stored(vec![("old".into(), old.into())]).unwrap();
        assert!(!may(&a));
        let as_file = authz();
        as_file.set_account("personal").unwrap();
        as_file.set_bootstrap(&format!("{DEFAULT_POLICIES}\n{old}"), "a file").unwrap();
        assert!(!may(&as_file));
    }

    #[test]
    fn policies_that_do_not_fit_the_schema_are_refused() {
        let bad = r#"permit (principal, action, resource) when { resource.no_such_attribute == 1 };"#;
        let e = Authz::new(bad, ["phone"], []).err().expect("refused");
        assert!(format!("{e:#}").contains("do not fit the schema"), "{e:#}");
    }

    #[test]
    fn a_trial_says_what_a_request_comes_to_and_which_policies_decided_it() {
        let a = authz();
        let kill = |stored: &[(String, String)], who: &str| {
            a.trial(stored, ("Client", who), "Kill", ("Session", "n1/s1"), json!({})).unwrap()
        };
        // In force: the owner's device may, by the bootstrap's admin policy.
        let now = kill(&[], "phone");
        assert!(now.allowed);
        assert!(now.reasons.contains(&("bootstrap".to_string(), "admin".to_string())), "{:?}", now.reasons);
        // With a forbid stored, refused by it, named by its id and its place there.
        let draft = [(
            "no-kill".to_string(),
            r#"forbid (principal == Saarthi::Client::"phone", action == Saarthi::Action::"Kill", resource);"#
                .to_string(),
        )];
        let then = kill(&draft, "phone");
        assert!(!then.allowed);
        assert_eq!(then.reasons, [("no-kill".to_string(), "#1".to_string())]);
        assert!(kill(&draft, "ctl").allowed);
        // Nothing was put in force by trying.
        assert!(a.allows(&who("phone"), "Kill", Res::Session { node: "n1", id: "s1" }, json!({})));
        // A draft that does not fit the schema, or a request that does not, is an error.
        let bad =
            [("bad".to_string(), "permit (principal, action, resource) when { resource.nope == 1 };".to_string())];
        assert!(
            format!("{:#}", a.trial(&bad, ("Client", "phone"), "Kill", ("Session", "n1/s1"), json!({})).unwrap_err())
                .contains("policy bad")
        );
        assert!(a.fit(&bad).is_err() && a.fit(&draft).is_ok());
        assert!(a.trial(&[], ("Client", "phone"), "NoSuchAction", ("Session", "n1/s1"), json!({})).is_err());
        assert!(a.trial(&[], ("Client", "phone"), "Kill", ("Node", "n1"), json!({})).is_err());
        assert!(a.trial(&[], ("Room", "x"), "Kill", ("Session", "n1/s1"), json!({})).is_err());
        // What the page offers.
        assert!(a.actions().contains(&"Kill".to_string()) && !a.actions().contains(&"read".to_string()));
        assert_eq!(a.entity_ids(10)["Session"], ["n1/s1"]);
    }
}
