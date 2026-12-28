//! Labels on sessions, a general tagging (ADR-0088): an app's set at a start (`job=1234`), anyone's set later on any session,
//! and what rules give the sessions that began in a directory or a repository (`project=saarthi`). Each says who set it
//! (ADR-0117): a rule takes back what it gave and touches nothing else, and what somebody sets who may make no rule for
//! everybody lies over what is there without them, by which a quota goes on counting the session.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use saarthi_proto::event::v1::Session;
use sqlx::{Row, SqliteConnection};

use crate::db::Db;

/// The most labels a session carries, as on a spawn.
pub const MAX_LABELS: usize = 16;

/// A change that would leave a session more than [`MAX_LABELS`].
#[derive(Debug)]
pub struct TooMany;

impl std::fmt::Display for TooMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at most {MAX_LABELS} labels on a session")
    }
}

impl std::error::Error for TooMany {}

/// What labels the sessions of a person, or of everybody, that began in a place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rule {
    pub id: String,
    /// Empty for everybody's.
    pub person: String,
    /// A directory, whole or from `~`; or else
    pub cwd: String,
    /// a repository by its name, or what several of them begin with.
    pub remote: String,
    /// On this machine alone.
    pub node: String,
    pub labels: BTreeMap<String, String>,
    pub set_by: String,
    pub set_ms: i64,
    /// Set by somebody who may set one for everybody: nothing for its person to change, and nothing that they leave a quota by.
    pub decided: bool,
}

/// A rule that somebody would change or take away who may not, as [`Rule::decided`] says.
#[derive(Debug)]
pub struct AnAdmins;

impl std::fmt::Display for AnAdmins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an admin set this rule for you: it is theirs to change")
    }
}

impl std::error::Error for AnAdmins {}

/// Where a session began.
#[derive(Debug, Clone, Default)]
pub struct Place {
    pub node: String,
    pub cwd: String,
    /// The home of its user, as its node says and as the path has it.
    pub homes: Vec<String>,
    pub remote: String,
    /// Of its checkout.
    pub top: String,
}

/// Who sets a label.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setter {
    pub kind: Kind,
    /// A rule's id, or a launcher, `client:phone`; empty when it was not written down.
    pub by: String,
    /// Whose the rule is; empty for everybody's.
    pub person: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    Rule,
    #[default]
    Person,
    App,
}

impl Kind {
    const ALL: [(Self, &'static str); 3] = [(Self::Rule, "rule"), (Self::Person, "person"), (Self::App, "app")];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(k, _)| *k == self).expect("each has one").1
    }

    fn named(name: &str) -> Self {
        Self::ALL.iter().find(|(_, n)| *n == name).map_or(Self::Person, |(k, _)| *k)
    }
}

impl Setter {
    /// Whoever launches so: `client:phone`, `app:notes.3f9c21ab`, `session:s_…`.
    pub fn launcher(by: &str) -> Self {
        let kind = if by.starts_with("app:") { Kind::App } else { Kind::Person };
        Self { kind, by: by.into(), person: String::new() }
    }
}

/// A label and who set it; one that was taken off has no value.
#[derive(Debug, Clone, Default, PartialEq)]
struct Set {
    value: Option<String>,
    set: Setter,
}

/// Whose a session is, by its id and who launched it, and whether a person decides for everybody.
#[derive(Clone)]
pub struct People {
    pub whose: crate::quotas::Whose,
    pub decides: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

/// The labels of a session: as those who decide have them, and over that what its own person, their apps and their rules
/// changed who do not.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Layers {
    decided: BTreeMap<String, Set>,
    own: BTreeMap<String, Set>,
}

impl Layers {
    fn of(&mut self, decides: bool) -> &mut BTreeMap<String, Set> {
        if decides { &mut self.decided } else { &mut self.own }
    }

    fn get(&self, key: &str) -> Option<&Set> {
        self.own.get(key).or(self.decided.get(key)).filter(|s| s.value.is_some())
    }

    /// As they stand.
    pub(crate) fn labels(&self) -> HashMap<String, String> {
        let keys: HashSet<&String> = self.own.keys().chain(self.decided.keys()).collect();
        keys.into_iter().filter_map(|k| Some((k.clone(), self.get(k)?.value.clone()?))).collect()
    }

    /// What those who decide have where the session's own person has something else.
    pub(crate) fn held(&self) -> HashMap<String, Option<String>> {
        self.own.keys().map(|k| (k.clone(), self.decided.get(k).and_then(|s| s.value.clone()))).collect()
    }

    pub(crate) fn sets(&mut self, key: &str, value: &str, by: &Setter, decides: bool) {
        if decides {
            self.own.remove(key);
        }
        self.of(decides).insert(key.into(), Set { value: Some(value.into()), set: by.clone() });
    }

    /// A rule does not give again what somebody took off.
    fn takes_off(&mut self, key: &str, by: &Setter, decides: bool) {
        let under = !decides && self.decided.get(key).is_some_and(|s| s.value.is_some());
        if decides {
            self.own.remove(key);
        }
        let layer = self.of(decides);
        match layer.get(key) {
            Some(s) if s.set.kind == Kind::Rule || s.value.is_none() => {}
            _ if under => {}
            _ => return drop(layer.remove(key)),
        }
        layer.insert(key.into(), Set { value: None, set: by.clone() });
    }

    /// What `rules` give a session of `person`'s that began there, in place of what rules gave it before, while it has room.
    /// What those who decide give it has for the quotas also without: else whoever fills it up would be out of them.
    pub(crate) fn filed(&mut self, rules: &[Rule], place: &Place, person: &str, decides: impl Fn(&str) -> bool) {
        for layer in [&mut self.decided, &mut self.own] {
            layer.retain(|_, s| s.set.kind != Kind::Rule);
        }
        // The one that wins comes last.
        let mut matching: Vec<_> = rules
            .iter()
            .filter(|r| r.person.is_empty() || r.person == person)
            .filter_map(|r| Some(((!r.person.is_empty(), r.fits(place)?, Reverse(&r.id)), r)))
            .collect();
        matching.sort_by_key(|(closely, _)| *closely);
        let mut given: BTreeMap<(bool, &String), (&String, &Rule)> = BTreeMap::new();
        for (_, r) in matching {
            let decides = r.decided || decides(&r.person);
            given.extend(r.labels.iter().map(|(k, v)| ((!decides, k), (v, r))));
        }
        for ((own, key), (value, r)) in given {
            let full = self.get(key).is_none() && self.labels().len() >= MAX_LABELS;
            if self.of(!own).contains_key(key) || (own && full) {
                continue;
            }
            let set = Setter { kind: Kind::Rule, by: r.id.clone(), person: r.person.clone() };
            if full && !self.own.contains_key(key) {
                self.own.insert(key.clone(), Set { value: None, set: set.clone() });
            }
            self.of(!own).insert(key.clone(), Set { value: Some(value.clone()), set });
        }
    }
}

impl Rule {
    /// As a hub of 0.31 and control v1 know them: everybody's, on every machine, by a whole directory.
    pub(crate) fn is_simple(&self) -> bool {
        self.person.is_empty() && self.node.is_empty() && self.cwd.starts_with('/')
    }

    /// How closely it names a place, if it does.
    fn fits(&self, at: &Place) -> Option<(u8, usize, bool)> {
        let here = !self.node.is_empty();
        if here && self.node != at.node {
            return None;
        }
        if !self.remote.is_empty() {
            return under(&at.remote, &self.remote).then_some((1, self.remote.len(), here));
        }
        let from =
            |home: &String| self.cwd.strip_prefix('~').map(|rest| format!("{}{rest}", home.trim_end_matches('/')));
        let dirs = match self.cwd.starts_with('~') {
            true => at.homes.iter().filter_map(from).collect(),
            false => vec![self.cwd.clone()],
        };
        let dir = dirs.into_iter().filter(|d| under(&at.cwd, d)).max_by_key(String::len)?;
        let within = !at.top.is_empty() && under(&dir, &at.top);
        Some((if within { 2 } else { 0 }, dir.len(), here))
    }
}

impl Place {
    /// What a rule for the sessions that begin here goes by: the repository, or else the directory, from `~` where it is in
    /// a home.
    pub(crate) fn named(&self) -> (String, bool) {
        if !self.remote.is_empty() {
            return (self.remote.clone(), true);
        }
        let dir = if self.top.is_empty() { &self.cwd } else { &self.top };
        let home = self.homes.iter().map(|h| h.trim_end_matches('/')).find(|h| under(dir, h));
        (home.map_or_else(|| dir.clone(), |h| format!("~{}", dir[h.len()..].trim_end_matches('/'))), false)
    }
}

/// Whether `cwd` is `prefix` or under it.
pub fn under(cwd: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    !prefix.is_empty() && (cwd == prefix || cwd.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/')))
}

/// A directory as somebody typed it, without its `.`, `..` and doubled slashes. A link in it only its machine can follow.
pub fn plain(cwd: &str) -> String {
    let (home, rest) = match cwd.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => ("~", rest),
        _ => ("/", cwd),
    };
    let mut parts = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    match (home, parts.is_empty()) {
        ("~", true) => "~".into(),
        ("~", false) => format!("~/{}", parts.join("/")),
        _ => format!("/{}", parts.join("/")),
    }
}

/// The home that a path is in, as it shows it: what is known of a node that does not say.
fn home_in(cwd: &str) -> Option<String> {
    let mut parts = cwd.split('/').skip(1);
    match (parts.next()?, parts.next()) {
        ("root", _) => Some("/root".into()),
        (all @ ("home" | "Users"), Some(name)) if !name.is_empty() => Some(format!("/{all}/{name}")),
        _ => None,
    }
}

/// What a change of a rule's came to.
#[derive(Debug, Default, PartialEq)]
pub struct Filed {
    /// The sessions that gain a label or have another value, and those that lose one.
    pub filed: u32,
    pub cleared: u32,
    pub sessions: Vec<String>,
}

impl Db {
    /// Whose the sessions are, for the rules: from here on, where before that all are nobody's and everybody decides.
    pub(crate) fn knows(&self, people: People) {
        let _ = self.people.set(people);
    }

    pub(crate) fn decides(&self, person: &str) -> bool {
        self.people.get().is_none_or(|p| (p.decides)(person))
    }

    fn whose(&self, session: &str, launched_by: &str) -> String {
        self.people.get().map(|p| (p.whose)(session, launched_by)).unwrap_or_default()
    }

    pub async fn rules(&self) -> Result<Vec<Rule>> {
        rules(&mut *self.pool.acquire().await?).await
    }

    /// Stores a rule in place of the one of its person and id, and looks again at the sessions that either labels; `only_say`
    /// says what that would come to. In one step, so that no label that is set meanwhile is written over, and no session that
    /// comes is counted by neither.
    pub async fn set_rule(&self, rule: &Rule, only_say: bool) -> Result<Filed> {
        self.put_rule(rule, None, only_say).await
    }

    /// The same, in place of one of another person's or id as well: `(person, id)`.
    pub(crate) async fn put_rule(&self, rule: &Rule, of: Option<(&str, &str)>, only_say: bool) -> Result<Filed> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut was = Vec::new();
        if let Some((person, id)) = of {
            was.extend(write_rule(&mut tx, person, id, None).await?);
        }
        was.extend(write_rule(&mut tx, &rule.person, &rule.id, Some(rule)).await?);
        if was.iter().any(|was| was.decided) && !rule.decided {
            anyhow::bail!(AnAdmins);
        }
        let filed = self.file_again(&mut tx, was.iter().chain([rule]).cloned().collect()).await?;
        match only_say {
            true => tx.rollback().await?,
            false => tx.commit().await?,
        }
        Ok(filed)
    }

    /// Takes a rule back, and with it the labels that it gave; none when there is no such rule. `decides`: whoever asks for it
    /// may set one for everybody.
    pub async fn delete_rule(&self, person: &str, id: &str, decides: bool) -> Result<Option<Filed>> {
        self.take_rule(person, id, decides, false).await
    }

    pub(crate) async fn take_rule(
        &self,
        person: &str,
        id: &str,
        decides: bool,
        only_say: bool,
    ) -> Result<Option<Filed>> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let Some(was) = write_rule(&mut tx, person, id, None).await? else { return Ok(None) };
        if was.decided && !decides {
            anyhow::bail!(AnAdmins);
        }
        let filed = self.file_again(&mut tx, vec![was]).await?;
        match only_say {
            true => tx.rollback().await?,
            false => tx.commit().await?,
        }
        Ok(Some(filed))
    }

    /// Has the rules that a hub of 0.31 cannot hold label what one wrote down in between, which knew nothing of them.
    /// The sessions with other labels by it.
    pub(crate) async fn file_what_was_missed(&self) -> Result<Vec<String>> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let rules = rules(&mut tx).await?.into_iter().filter(|r| !r.is_simple()).collect::<Vec<_>>();
        if rules.is_empty() {
            return Ok(Vec::new());
        }
        let filed = self.file_again(&mut tx, rules).await?;
        tx.commit().await?;
        Ok(filed.sessions)
    }

    /// Has the rules, as they are now, label each session that `changed` ones gave a label or would give one.
    async fn file_again(&self, c: &mut SqliteConnection, changed: Vec<Rule>) -> Result<Filed> {
        let rules = rules(&mut *c).await?;
        let mut sources = sources(&mut *c, None).await?;
        let of = |s: &Set| {
            let by = |r: &Rule| r.id == s.set.by && r.person == s.set.person;
            s.set.kind == Kind::Rule && changed.iter().any(by)
        };
        let mut out = Filed::default();
        for s in began(&mut *c, None).await? {
            let person = self.whose(&s.id, &s.launched_by);
            let was = with(&s.labels, sources.remove(&s.id).unwrap_or_default());
            let gave = was.decided.values().chain(was.own.values()).any(of);
            let gives = |r: &Rule| (r.person.is_empty() || r.person == person) && r.fits(&s.place).is_some();
            if !gave && !changed.iter().any(gives) {
                continue;
            }
            let mut now = was.clone();
            now.filed(&rules, &s.place, &person, |p| self.decides(p));
            if now == was {
                continue;
            }
            write(&mut *c, &s.id, &now).await?;
            let (had, has) = (was.labels(), now.labels());
            out.filed += u32::from(has.iter().any(|(k, v)| had.get(k) != Some(v)));
            out.cleared += u32::from(had.keys().any(|k| !has.contains_key(k)));
            if had != has {
                out.sessions.push(s.id);
            }
        }
        Ok(out)
    }

    /// Has the rules label a session that is first stored now, or whose repository is; whether that changed something.
    pub(crate) async fn label_by_rules(&self, id: &str) -> Result<bool> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let Some(s) = began(&mut tx, Some(id)).await?.pop() else { return Ok(false) };
        let was = with(&s.labels, sources(&mut tx, Some(id)).await?.remove(id).unwrap_or_default());
        let mut now = was.clone();
        now.filed(&rules(&mut tx).await?, &s.place, &self.whose(id, &s.launched_by), |p| self.decides(p));
        if now == was {
            return Ok(false);
        }
        write(&mut tx, id, &now).await?;
        tx.commit().await?;
        Ok(now.labels() != was.labels())
    }

    /// Where a session began, as its node says that and once; of its repository only what is not known yet. Whether that is new.
    pub(crate) async fn began_in(c: &mut SqliteConnection, id: &str, place: &Place) -> Result<bool> {
        let there = sqlx::query(
            "INSERT INTO session_places (session_id, node_id, cwd, remote, top) VALUES (?1, ?2, ?3, '', '')
             ON CONFLICT (session_id) DO UPDATE SET cwd = excluded.cwd WHERE cwd = '' AND excluded.cwd <> ''",
        )
        .bind(id)
        .bind(&place.node)
        .bind(&place.cwd)
        .execute(&mut *c)
        .await?;
        // A checkout that it did not begin in is one that it went to while nobody heard.
        let of = sqlx::query(
            "UPDATE session_places SET remote = ?2, top = ?3 WHERE session_id = ?1 AND top = '' AND ?3 <> ''
               AND (cwd = '' OR cwd = ?3 OR substr(cwd, 1, length(?3) + 1) = ?3 || '/')",
        )
        .bind(id)
        .bind(&place.remote)
        .bind(&place.top)
        .execute(&mut *c)
        .await?;
        Ok(there.rows_affected() + of.rows_affected() > 0)
    }

    pub async fn set_home(&self, node_id: &str, home: &str) -> Result<()> {
        sqlx::query("INSERT OR REPLACE INTO node_homes (node_id, home) VALUES (?1, ?2)")
            .bind(node_id)
            .bind(home)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The labels that a session of `person`'s will have that `by` starts with some there. Of which repository the directory is
    /// the hub knows by the last session that began in it.
    pub(crate) async fn labels_there(
        &self,
        node_id: &str,
        cwd: &str,
        person: &str,
        labels: &HashMap<String, String>,
        by: &Setter,
    ) -> Result<Layers> {
        let mut c = self.pool.acquire().await?;
        let home: Option<String> = sqlx::query_scalar("SELECT home FROM node_homes WHERE node_id = ?1")
            .bind(node_id)
            .fetch_optional(&mut *c)
            .await?;
        let mut cwd = plain(cwd);
        if let (Some(home), Some(rest)) = (&home, cwd.strip_prefix('~')) {
            cwd = format!("{home}{rest}");
        }
        let known: Option<(String, String)> = sqlx::query_as(
            "SELECT p.remote, p.top FROM session_places p JOIN sessions s ON s.id = p.session_id
             WHERE p.node_id = ?1 AND p.cwd = ?2 AND p.top <> '' ORDER BY s.started_ms DESC LIMIT 1",
        )
        .bind(node_id)
        .bind(&cwd)
        .fetch_optional(&mut *c)
        .await?;
        let (remote, top) = known.unwrap_or_default();
        let place = Place { node: node_id.into(), homes: homes(home, &cwd), cwd, remote, top };
        let mut all = Layers::default();
        labels.iter().for_each(|(k, v)| all.sets(k, v, by, self.decides(person)));
        all.filed(&rules(&mut c).await?, &place, person, |p| self.decides(p));
        Ok(all)
    }

    /// Writes down who set labels that a session has by its start.
    pub(crate) async fn note_setter(
        &self,
        id: &str,
        labels: &HashMap<String, String>,
        by: &Setter,
        decides: bool,
    ) -> Result<()> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for (key, value) in labels {
            let set = Set { value: Some(value.clone()), set: by.clone() };
            if decides {
                sqlx::query("DELETE FROM label_sources WHERE session_id = ?1 AND key = ?2 AND own")
                    .bind(id)
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
            write_source(&mut tx, id, key, !decides, &set).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Gives a fork its parent's labels, all as `by` whom it was made, over the same as are there, and then its own.
    pub(crate) async fn inherit_labels(
        c: &mut SqliteConnection,
        child: &crate::fork::Child<'_>,
        parent: &str,
        by: &Setter,
    ) -> Result<()> {
        // As they are read, and not the rows alone: a label from before there were any has none.
        let mut all = layers(&mut *c, parent).await?;
        all.decided.values_mut().chain(all.own.values_mut()).for_each(|s| s.set = by.clone());
        if let Some(key) = child.without {
            all.decided.remove(key);
            all.own.remove(key);
        }
        child.labels.iter().for_each(|(k, v)| all.sets(k, v, by, child.decides));
        write(c, child.id, &all).await
    }

    /// Adds labels that `by` gave a session which is there.
    pub(crate) async fn add_labels(
        c: &mut SqliteConnection,
        id: &str,
        given: &HashMap<String, String>,
        by: &Setter,
        decides: bool,
    ) -> Result<()> {
        let mut all = layers(&mut *c, id).await?;
        given.iter().for_each(|(k, v)| all.sets(k, v, by, decides));
        write(c, id, &all).await
    }

    /// The labels of these sessions, with who set each.
    pub(crate) async fn layers_of(
        &self,
        sessions: &[(&str, &HashMap<String, String>)],
    ) -> Result<HashMap<String, Layers>> {
        let ids: Vec<&str> = sessions.iter().map(|(id, _)| *id).collect();
        let mut rows = sources_of(&mut *self.pool.acquire().await?, &serde_json::to_string(&ids)?).await?;
        let of = |(id, labels): &(&str, &HashMap<String, String>)| {
            (id.to_string(), with(labels, rows.remove(*id).unwrap_or_default()))
        };
        Ok(sessions.iter().map(of).collect())
    }

    /// Where these sessions began, as far as that is known.
    pub(crate) async fn places_of(&self, sessions: &[&Session]) -> Result<HashMap<String, Place>> {
        let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
        let homes_: Vec<(String, String)> =
            sqlx::query_as("SELECT node_id, home FROM node_homes").fetch_all(&self.pool).await?;
        let homes_: HashMap<String, String> = homes_.into_iter().collect();
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT session_id, cwd, remote, top FROM session_places WHERE session_id IN (SELECT value FROM json_each(?1))",
        )
        .bind(serde_json::to_string(&ids)?)
        .fetch_all(&self.pool)
        .await?;
        let mut known: HashMap<String, _> = rows.into_iter().map(|(id, c, r, t)| (id, (c, r, t))).collect();
        let place = |s: &&Session| {
            let (cwd, remote, top) = known.remove(&s.id).unwrap_or_default();
            let cwd = if cwd.is_empty() { s.cwd.clone() } else { cwd };
            let homes = homes(homes_.get(&s.node_id).cloned(), &cwd);
            (s.id.clone(), Place { node: s.node_id.clone(), cwd, homes, remote, top })
        };
        Ok(sessions.iter().map(place).collect())
    }

    pub(crate) async fn remotes_of(
        &self,
        sessions: &[(&str, &HashMap<String, String>)],
    ) -> Result<HashMap<String, String>> {
        let ids: Vec<&str> = sessions.iter().map(|(id, _)| *id).collect();
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT session_id, remote FROM session_places WHERE remote <> '' AND session_id IN (SELECT value FROM json_each(?1))",
        )
        .bind(serde_json::to_string(&ids)?)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The sessions that began in a repository.
    pub(crate) async fn sessions_in(&self, remote: &str) -> Result<HashSet<String>> {
        let ids: Vec<String> = sqlx::query_scalar("SELECT session_id FROM session_places WHERE remote = ?1")
            .bind(remote)
            .fetch_all(&self.pool)
            .await?;
        Ok(ids.into_iter().collect())
    }

    /// Of each session on which its own person changed a label, what those who decide have in its place.
    pub(crate) async fn held_labels(&self) -> Result<HashMap<String, HashMap<String, Option<String>>>> {
        // Read as every other reading is, so that what a hub of 0.31 changed since is held no more. One that is deleted has its
        // labels where its use is.
        let labels: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, labels FROM sessions WHERE id IN (SELECT session_id FROM label_sources WHERE own)
             UNION ALL SELECT session_id, labels FROM spenders WHERE session_id IN (SELECT session_id FROM label_sources WHERE own)
               AND session_id NOT IN (SELECT id FROM sessions)",
        )
        .fetch_all(&self.pool)
        .await?;
        let labels: Vec<(String, HashMap<String, String>)> =
            labels.into_iter().map(|(id, text)| (id, serde_json::from_str(&text).unwrap_or_default())).collect();
        let of: Vec<_> = labels.iter().map(|(id, labels)| (id.as_str(), labels)).collect();
        let layers = self.layers_of(&of).await?;
        Ok(layers.into_iter().map(|(id, l)| (id, l.held())).filter(|(_, held)| !held.is_empty()).collect())
    }

    /// Sets and removes labels on sessions, on all or none; the labels of each after, or None when the hub lacks
    /// one of them. `decides`: for everybody, and so for the quotas.
    pub async fn set_labels(
        &self,
        ids: &[&str],
        set: &HashMap<String, String>,
        remove: &[String],
        by: &Setter,
        decides: bool,
    ) -> Result<Option<Vec<HashMap<String, String>>>> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut all = Vec::new();
        for id in ids {
            let text: Option<String> = sqlx::query_scalar("SELECT labels FROM sessions WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
            let Some(text) = text else { return Ok(None) };
            let rows = sources(&mut tx, Some(id)).await?.remove(*id).unwrap_or_default();
            let mut labels = with(&serde_json::from_str(&text).unwrap_or_default(), rows);
            remove.iter().for_each(|k| labels.takes_off(k, by, decides));
            set.iter().for_each(|(k, v)| labels.sets(k, v, by, decides));
            if labels.labels().len() > MAX_LABELS {
                anyhow::bail!(TooMany);
            }
            write(&mut tx, id, &labels).await?;
            all.push(labels.labels());
        }
        tx.commit().await?;
        Ok(Some(all))
    }
}

async fn rules(c: &mut SqliteConnection) -> Result<Vec<Rule>> {
    let rows = sqlx::query("SELECT * FROM rules ORDER BY person, cwd, remote, id").fetch_all(c).await?;
    Ok(rows
        .iter()
        .map(|r| Rule {
            id: r.get("id"),
            person: r.get("person"),
            cwd: r.get("cwd"),
            remote: r.get("remote"),
            node: r.get("node_id"),
            labels: serde_json::from_str(r.get("labels")).unwrap_or_default(),
            set_by: r.get("set_by"),
            set_ms: r.get("set_ms"),
            decided: r.get("decided"),
        })
        .collect())
}

/// Puts a rule in place of the one of this person and id, or none, and gives back what was there. One that a hub of 0.31 can
/// hold is written where that reads it too.
async fn write_rule(c: &mut SqliteConnection, person: &str, id: &str, rule: Option<&Rule>) -> Result<Option<Rule>> {
    let was = rules(&mut *c).await?.into_iter().find(|r| r.person == person && r.id == id);
    if person.is_empty() {
        sqlx::query("DELETE FROM label_rules WHERE id = ?1").bind(id).execute(&mut *c).await?;
    }
    let Some(r) = rule else {
        sqlx::query("DELETE FROM rules WHERE person = ?1 AND id = ?2").bind(person).bind(id).execute(c).await?;
        return Ok(was);
    };
    let labels = serde_json::to_string(&r.labels)?;
    if r.is_simple() {
        sqlx::query("INSERT INTO label_rules (id, cwd_prefix, labels, set_by, set_ms) VALUES (?1, ?2, ?3, ?4, ?5)")
            .bind(id)
            .bind(&r.cwd)
            .bind(&labels)
            .bind(&r.set_by)
            .bind(r.set_ms)
            .execute(&mut *c)
            .await?;
    }
    sqlx::query(
        "INSERT OR REPLACE INTO rules (person, id, cwd, remote, node_id, labels, set_by, set_ms, decided)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )
    .bind(person)
    .bind(id)
    .bind(&r.cwd)
    .bind(&r.remote)
    .bind(&r.node)
    .bind(&labels)
    .bind(&r.set_by)
    .bind(r.set_ms)
    .bind(r.decided)
    .execute(c)
    .await?;
    Ok(was)
}

/// A session as the rules see it.
struct Began {
    id: String,
    place: Place,
    labels: HashMap<String, String>,
    launched_by: String,
}

/// The session of this id, or all.
async fn began(c: &mut SqliteConnection, id: Option<&str>) -> Result<Vec<Began>> {
    // Asked for by its id, an index is gone by.
    let of = |id: &str| serde_json::to_string(&[id]);
    let rows = sqlx::query(
        "SELECT s.id, s.node_id, coalesce(nullif(p.cwd, ''), s.cwd) AS cwd, coalesce(p.remote, '') AS remote,
           coalesce(p.top, '') AS top, h.home, s.labels, s.launched_by
         FROM sessions s LEFT JOIN session_places p ON p.session_id = s.id LEFT JOIN node_homes h ON h.node_id = s.node_id
         WHERE s.harness <> '' AND s.id IN (SELECT value FROM json_each(?1) UNION ALL SELECT id FROM sessions WHERE ?2)",
    )
    .bind(id.map_or(Ok("[]".into()), of)?)
    .bind(id.is_none())
    .fetch_all(c)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let cwd: String = r.get("cwd");
            let homes = homes(r.get("home"), &cwd);
            Began {
                id: r.get("id"),
                place: Place { node: r.get("node_id"), cwd, homes, remote: r.get("remote"), top: r.get("top") },
                labels: serde_json::from_str(r.get("labels")).unwrap_or_default(),
                launched_by: r.get("launched_by"),
            }
        })
        .collect())
}

/// As its node says it; of one that does not, as the path has it.
fn homes(home: Option<String>, cwd: &str) -> Vec<String> {
    home.or_else(|| home_in(cwd)).into_iter().collect()
}

type Rows = Vec<(String, bool, Set)>;

/// Who set the labels of the session of this id, or of all.
async fn sources(c: &mut SqliteConnection, id: Option<&str>) -> Result<HashMap<String, Rows>> {
    match id {
        Some(id) => sources_of(c, &serde_json::to_string(&[id])?).await,
        None => Ok(by_session(sqlx::query("SELECT * FROM label_sources").fetch_all(c).await?)),
    }
}

/// The same of a JSON list of ids.
async fn sources_of(c: &mut SqliteConnection, ids: &str) -> Result<HashMap<String, Rows>> {
    let sql = "SELECT * FROM label_sources WHERE session_id IN (SELECT value FROM json_each(?1))";
    Ok(by_session(sqlx::query(sql).bind(ids).fetch_all(c).await?))
}

fn by_session(rows: Vec<sqlx::sqlite::SqliteRow>) -> HashMap<String, Rows> {
    let mut out: HashMap<String, Rows> = HashMap::new();
    for r in rows {
        let set = Setter { kind: Kind::named(r.get("kind")), by: r.get("by"), person: r.get("person") };
        let set = Set { value: r.get("value"), set };
        out.entry(r.get("session_id")).or_default().push((r.get("key"), r.get("own"), set));
    }
    out
}

/// The labels of a session that is there, with who set each.
async fn layers(c: &mut SqliteConnection, id: &str) -> Result<Layers> {
    let labels: String =
        sqlx::query_scalar("SELECT labels FROM sessions WHERE id = ?1").bind(id).fetch_one(&mut *c).await?;
    let rows = sources(c, Some(id)).await?.remove(id).unwrap_or_default();
    Ok(with(&serde_json::from_str(&labels).unwrap_or_default(), rows))
}

/// The labels as they stand, with who set each. What the two do not agree on a hub of 0.31 changed, or it is from before: that
/// is a person's.
fn with(labels: &HashMap<String, String>, rows: Rows) -> Layers {
    let mut out = Layers::default();
    for (key, own, set) in rows {
        out.of(!own).insert(key, set);
    }
    let keys: HashSet<String> = out.own.keys().chain(out.decided.keys()).chain(labels.keys()).cloned().collect();
    for key in keys {
        let is = labels.get(&key);
        if out.get(&key).and_then(|s| s.value.as_ref()) == is {
            continue;
        }
        out.own.remove(&key);
        out.decided.remove(&key);
        if let Some(value) = is {
            out.decided.insert(key, Set { value: Some(value.clone()), ..Default::default() });
        }
    }
    out
}

/// Writes a session's labels down, as they stand and with who set each.
async fn write(c: &mut SqliteConnection, id: &str, all: &Layers) -> Result<()> {
    let labels = serde_json::to_string(&all.labels().into_iter().collect::<BTreeMap<_, _>>())?;
    sqlx::query("UPDATE sessions SET labels = ?2 WHERE id = ?1").bind(id).bind(labels).execute(&mut *c).await?;
    sqlx::query("DELETE FROM label_sources WHERE session_id = ?1").bind(id).execute(&mut *c).await?;
    for (own, layer) in [(false, &all.decided), (true, &all.own)] {
        for (key, set) in layer {
            write_source(&mut *c, id, key, own, set).await?;
        }
    }
    Ok(())
}

async fn write_source(c: &mut SqliteConnection, id: &str, key: &str, own: bool, s: &Set) -> Result<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO label_sources (session_id, key, own, value, kind, by, person)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(id)
    .bind(key)
    .bind(own)
    .bind(&s.value)
    .bind(s.set.kind.name())
    .bind(&s.set.by)
    .bind(&s.set.person)
    .execute(c)
    .await?;
    Ok(())
}

impl Layers {
    /// As they stand, each with who set it.
    pub(crate) fn told(&self) -> impl Iterator<Item = (&str, &str, &Setter)> {
        let keys: std::collections::BTreeSet<&String> = self.own.keys().chain(self.decided.keys()).collect();
        keys.into_iter().filter_map(|k| self.get(k).and_then(|s| Some((k.as_str(), s.value.as_deref()?, &s.set))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `~` and `/` begin a directory, and anything else a repository.
    fn rule(id: &str, person: &str, at: &str, labels: &[(&str, &str)]) -> Rule {
        let dir = at.starts_with(['/', '~']);
        Rule {
            id: id.into(),
            person: person.into(),
            cwd: if dir { at.into() } else { String::new() },
            remote: if dir { String::new() } else { at.into() },
            labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            set_by: "ctl".into(),
            set_ms: 1,
            decided: person.is_empty(),
            ..Default::default()
        }
    }

    fn map(labels: &[(&str, &str)]) -> HashMap<String, String> {
        labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn by(launcher: &str) -> Setter {
        Setter::launcher(launcher)
    }

    /// A record with a machine; `ank` decides for everybody, and nobody else.
    async fn record() -> (tempfile::TempDir, Db, String) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let whose = |_: &str, by: &str| if by.contains("ana") { "ana" } else { "ank" }.to_string();
        db.knows(People { whose: Arc::new(whose), decides: Arc::new(|p| p == "ank") });
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        (dir, db, node)
    }

    async fn comes(db: &Db, node: &str, id: &str, cwd: &str) {
        let s = Session { id: id.into(), harness: "h".into(), cwd: cwd.into(), ..Default::default() };
        db.store_session(node, &s).await.unwrap();
    }

    /// As it stands: `key=value by whom`.
    async fn of(db: &Db, id: &str) -> Vec<String> {
        let k = db.sessions_of(&[id.to_string()]).await.unwrap().remove(0);
        let told = k.sources.told().map(|(k, v, s)| format!("{k}={v} {}{}", s.person, s.by)).collect::<Vec<_>>();
        assert_eq!(k.sources.labels(), k.session.labels, "{id}: what the queries read");
        told
    }

    #[test]
    fn a_directory_is_under_itself_and_its_children_only() {
        assert!(under("/w/app", "/w/app") && under("/w/app/src", "/w/app/"));
        assert!(!under("/w/apple", "/w/app") && !under("/w", ""));
        for (typed, is) in [
            ("/w//x/../app/./", "/w/app"),
            ("/../w", "/w"),
            ("/", "/"),
            ("/w/..app", "/w/..app"),
            ("~/w/x/..//app/", "~/w/app"),
            ("~", "~"),
            ("~/", "~"),
        ] {
            assert_eq!(plain(typed), is);
        }
        let home = |cwd: &str| home_in(cwd).unwrap_or_default();
        assert_eq!([home("/home/ank/w"), home("/Users/ank"), home("/root/w")], ["/home/ank", "/Users/ank", "/root"]);
        assert_eq!([home("/srv/x"), home("/home"), home("")], ["", "", ""]);
    }

    #[test]
    fn the_rule_that_names_a_place_most_closely_wins_a_key() {
        let place = |cwd: &str| Place {
            node: "n1".into(),
            cwd: cwd.into(),
            homes: vec!["/Users/ank".into()],
            remote: "github.com/some/app".into(),
            top: "/Users/ank/w/app".into(),
        };
        let project = |rules: &[Rule], cwd: &str| {
            let mut l = Layers::default();
            l.filed(rules, &place(cwd), "ank", |_| true);
            l.labels().remove("project").unwrap_or_default()
        };
        let here = "/Users/ank/w/app/crates";
        let p = |id: &str, at: &str| rule(id, "", at, &[("project", id)]);
        let mut rules = vec![p("home", "~/w")];
        assert_eq!((project(&rules, here), project(&rules, "/srv/w")), ("home".into(), String::new()));
        for (id, at) in [
            ("absolute", "/Users/ank/w/"),
            ("all-of-theirs", "github.com/some"),
            ("repository", "github.com/some/app"),
            ("top", "~/w/app"),
            ("part", "~/w/app/crates"),
        ] {
            rules.insert(0, p(id, at));
            assert_eq!(project(&rules, here), id);
        }
        assert_eq!(project(&rules, "/Users/ank/w/app"), "top");
        // Two that say the same place: the one for this machine, and then the first by its id.
        rules = vec![p("b", "~/w"), p("a", "~/w"), Rule { node: "n2".into(), ..p("other", "~/w/app") }];
        assert_eq!(project(&rules, here), "a");
        rules.push(Rule { node: "n1".into(), ..p("z", "~/w") });
        assert_eq!(project(&rules, here), "z");
        // A person's own is before everybody's, whatever it names, and nobody else's is one.
        rules = vec![p("everybody", "~/w/app/crates"), rule("own", "ank", "~", &[("project", "own")])];
        rules.push(rule("anas", "ana", "~/w/app/crates", &[("project", "anas")]));
        assert_eq!(project(&rules, here), "own");
        assert_eq!(project(&[p("apple", "github.com/some/apple"), p("ap", "github.com/some/ap")], here), "");
    }

    #[tokio::test]
    async fn a_rule_takes_back_what_it_gave_and_nothing_else() {
        let (_dir, db, node) = record().await;
        for (id, cwd) in
            [("a", "/w/app"), ("b", "/w/app/sub"), ("hand", "/w/app"), ("off", "/w/app"), ("other", "/w/apple")]
        {
            comes(&db, &node, id, cwd).await;
        }
        let phone = by("client:phone");
        db.set_labels(&["hand"], &map(&[("project", "mine")]), &[], &phone, true).await.unwrap();
        let app = rule("app", "", "/w/app", &[("project", "app"), ("team", "x")]);
        let would = db.set_rule(&app, true).await.unwrap();
        assert_eq!(
            (would.filed, would.cleared, of(&db, "a").await.len(), db.rules().await.unwrap().len()),
            (4, 0, 0, 0)
        );
        assert_eq!(db.set_rule(&app, false).await.unwrap(), would);
        assert_eq!(of(&db, "a").await, ["project=app app", "team=x app"]);
        assert_eq!(of(&db, "hand").await, ["project=mine client:phone", "team=x app"]);
        assert!(of(&db, "other").await.is_empty());
        // One that comes, and one from which somebody took it.
        comes(&db, &node, "new", "/w/app").await;
        assert_eq!(of(&db, "new").await, ["project=app app", "team=x app"]);
        db.set_labels(&["off"], &map(&[]), &["project".into()], &phone, true).await.unwrap();
        assert_eq!(of(&db, "off").await, ["team=x app"]);

        // It says another, and one less.
        let done = db.set_rule(&rule("app", "", "/w/app", &[("project", "app2")]), false).await.unwrap();
        assert_eq!((done.filed, done.cleared), (3, 5), "a, b and new; and each loses the other");
        assert_eq!((of(&db, "a").await, of(&db, "off").await.len()), (vec!["project=app2 app".to_string()], 0));
        assert_eq!(of(&db, "hand").await, ["project=mine client:phone"]);
        // Another names a part of it, and goes again.
        assert_eq!(db.set_rule(&rule("sub", "", "/w/app/sub", &[("project", "sub")]), false).await.unwrap().filed, 1);
        assert_eq!(
            (of(&db, "b").await, of(&db, "a").await),
            (vec!["project=sub sub".into()], vec!["project=app2 app".to_string()])
        );
        let back = db.delete_rule("", "sub", true).await.unwrap().unwrap();
        assert_eq!((back.filed, back.cleared, of(&db, "b").await), (1, 0, vec!["project=app2 app".into()]));
        // It goes elsewhere.
        let moved = db.set_rule(&rule("app", "", "/w/apple", &[("project", "app2")]), false).await.unwrap();
        assert_eq!((moved.filed, moved.cleared), (1, 3));
        assert_eq!((of(&db, "other").await.len(), of(&db, "a").await.len()), (1, 0));
        assert_eq!(db.delete_rule("", "app", true).await.unwrap().unwrap().cleared, 1);
        assert!(db.delete_rule("", "app", true).await.unwrap().is_none());
        assert_eq!(of(&db, "hand").await, ["project=mine client:phone"]);
    }

    #[tokio::test]
    async fn a_session_is_filed_by_where_it_began_and_its_repository_once_that_is_known() {
        let (_dir, db, node) = record().await;
        db.set_rule(&rule("w", "", "~/w", &[("project", "misc")]), false).await.unwrap();
        db.set_rule(&rule("app", "", "github.com/some/app", &[("project", "app")]), false).await.unwrap();
        // Its node says no home, as one of 0.31; the path does.
        comes(&db, &node, "a", "/home/ank/w/wt").await;
        assert_eq!(of(&db, "a").await, ["project=misc w"]);
        let at = |remote: &str, top: &str| Place {
            node: node.clone(),
            remote: remote.into(),
            top: top.into(),
            ..Default::default()
        };
        let mut c = db.pool.acquire().await.unwrap();
        assert!(
            !Db::began_in(&mut c, "a", &at("github.com/some/other", "/home/ank/elsewhere")).await.unwrap(),
            "not there"
        );
        assert!(Db::began_in(&mut c, "a", &at("github.com/some/app", "/home/ank/w/wt")).await.unwrap());
        assert!(!Db::began_in(&mut c, "a", &at("github.com/some/other", "/home/ank/w")).await.unwrap(), "once");
        drop(c);
        assert!(db.label_by_rules("a").await.unwrap());
        assert_eq!(of(&db, "a").await, ["project=app app"]);
        assert_eq!(db.sessions_of(&["a".into()]).await.unwrap()[0].remote, "github.com/some/app");
        // It goes on elsewhere, and is of what it was.
        comes(&db, &node, "a", "/srv/x").await;
        let again = db.set_rule(&rule("app", "", "github.com/some/app", &[("project", "app2")]), false).await.unwrap();
        assert_eq!((again.filed, of(&db, "a").await), (1, vec!["project=app2 app".to_string()]));
        // A home that no path shows.
        db.set_home(&node, "/fsx/ank").await.unwrap();
        comes(&db, &node, "b", "/fsx/ank/w/x").await;
        comes(&db, &node, "c", "/home/ank/w/x").await;
        assert_eq!((of(&db, "b").await.len(), of(&db, "c").await.len()), (1, 0));
        // Before one starts, by the last that began there.
        let there = async |cwd: &str| {
            db.labels_there(&node, cwd, "ank", &map(&[]), &by("client:phone")).await.unwrap().labels().remove("project")
        };
        assert_eq!(there("/home/ank/w/wt").await.as_deref(), Some("app2"));
        assert_eq!((there("~/w/y").await.as_deref(), there("/srv").await), (Some("misc"), None));
    }

    /// What somebody sets who decides for nobody else lies over what is there, which is kept and counted by.
    #[tokio::test]
    async fn a_label_of_a_members_own_hides_what_is_there_and_takes_nothing_away() {
        let (_dir, db, node) = record().await;
        db.set_rule(&rule("app", "", "/w", &[("project", "app")]), false).await.unwrap();
        comes(&db, &node, "s", "/w").await;
        db.record_launch(&node, "s", "client:ana-phone", &map(&[]), &Default::default(), &Default::default())
            .await
            .unwrap();
        let held = async || db.held_labels().await.unwrap().remove("s").unwrap_or_default();
        db.label_by_rules("s").await.unwrap();
        let (ana, ank) = (by("client:ana-phone"), by("client:phone"));
        let app = Some("app".to_string());

        db.set_labels(&["s"], &map(&[("project", "hers"), ("mood", "blue")]), &[], &ana, false).await.unwrap();
        assert_eq!(of(&db, "s").await, ["mood=blue client:ana-phone", "project=hers client:ana-phone"]);
        assert_eq!(held().await, HashMap::from([("project".into(), app.clone()), ("mood".into(), None)]));
        db.set_labels(&["s"], &map(&[]), &["project".into(), "mood".into()], &ana, false).await.unwrap();
        assert!(of(&db, "s").await.is_empty());
        assert_eq!(held().await, HashMap::from([("project".into(), app.clone())]), "taken off, for her");
        // By a rule of her own it is the same, and she has it back without.
        db.set_labels(&["s"], &map(&[("project", "x")]), &[], &ana, false).await.unwrap();
        db.set_labels(&["s"], &map(&[]), &["project".into()], &ank, true).await.unwrap();
        db.set_labels(&["s"], &map(&[("project", "app")]), &[], &ank, true).await.unwrap();
        assert_eq!(
            (of(&db, "s").await, held().await.len()),
            (vec!["project=app client:phone".to_string()], 0),
            "his word is the last"
        );
        let hers = db.set_rule(&rule("app", "ana", "/w", &[("project", "hers")]), false).await.unwrap();
        assert_eq!((hers.filed, of(&db, "s").await), (1, vec!["project=hers anaapp".to_string()]));
        assert_eq!(held().await["project"], app);
        // Everybody's of the same id is another.
        assert_eq!(db.delete_rule("ana", "app", true).await.unwrap().unwrap().filed, 1);
        assert_eq!(
            (of(&db, "s").await, db.rules().await.unwrap().len()),
            (vec!["project=app client:phone".to_string()], 1)
        );
    }

    /// Whoever is counted by a quota is out of it by none of these: a session that they fill up, a rule that an admin made for
    /// them, and what their node says twice.
    #[tokio::test]
    async fn what_those_who_decide_say_is_held_whatever_a_member_does_beside_it() {
        let (_dir, db, node) = record().await;
        db.set_rule(&rule("all", "", "/w", &[("project", "a")]), false).await.unwrap();
        let (ana, none) = (by("client:ana-phone"), Default::default());
        let held = async |id: &str| db.held_labels().await.unwrap().remove(id).unwrap_or_default().remove("project");
        let a = Some(Some("a".to_string()));
        for n in [15, 16] {
            let id = format!("full{n}");
            let labels: HashMap<String, String> = (0..n).map(|i| (format!("k{i}"), "x".into())).collect();
            db.record_launch(&node, &id, "client:ana-phone", &labels, &none, &Session::default()).await.unwrap();
            db.note_setter(&id, &labels, &ana, false).await.unwrap();
            comes(&db, &node, &id, "/w").await;
            let k = db.sessions_of(std::slice::from_ref(&id)).await.unwrap().remove(0);
            assert_eq!((k.session.labels.len(), k.session.labels.contains_key("project")), (16, n == 15));
            assert_eq!(held(&id).await, a.clone().filter(|_| n == 16), "with {n} of their own");
        }
        // It comes to stand there once there is room, and the rules are looked at.
        db.set_labels(&["full16"], &map(&[]), &["k0".into()], &ana, false).await.unwrap();
        assert_eq!(held("full16").await, a);
        assert!(db.label_by_rules("full16").await.unwrap());
        assert_eq!((held("full16").await, of(&db, "full16").await.pop().unwrap()), (None, "project=a all".into()));

        // An admin's rule for her: she can neither change it nor take it away, and calls her session what she likes.
        assert!(db.delete_rule("", "all", true).await.unwrap().is_some());
        comes(&db, &node, "s", "/w").await;
        db.record_launch(&node, "s", "client:ana-phone", &map(&[]), &none, &Session::default()).await.unwrap();
        let admins = Rule { decided: true, ..rule("hers", "ana", "/w", &[("project", "a")]) };
        db.set_rule(&admins, false).await.unwrap();
        assert_eq!(of(&db, "s").await, ["project=a anahers"]);
        for refused in [
            db.delete_rule("ana", "hers", false).await.map(drop),
            db.set_rule(&rule("hers", "ana", "/elsewhere", &[("x", "y")]), false).await.map(drop),
        ] {
            assert!(refused.unwrap_err().is::<AnAdmins>());
        }
        assert_eq!(db.rules().await.unwrap(), [admins]);
        db.set_labels(&["s"], &map(&[("project", "b")]), &[], &ana, false).await.unwrap();
        assert_eq!((held("s").await, of(&db, "s").await), (a.clone(), vec!["project=b client:ana-phone".to_string()]));
        db.set_rule(&rule("own", "ana", "/w", &[("project", "c")]), false).await.unwrap();
        assert_eq!(held("s").await, a);

        // The hub knows how it began: another word on that is none.
        let odd = map(&[("project", "zzz")]);
        let told =
            db.begun_there(&node, "s", ("client:ana-phone", false), &odd, &none, &Session::default()).await.unwrap();
        assert_eq!(told, crate::db::Told::Not);
        db.record_launch(&node, "coming", "client:phone", &map(&[]), &none, &Session::default()).await.unwrap();
        let told = db
            .begun_there(&node, "coming", ("client:ana-phone", false), &odd, &none, &Session::default())
            .await
            .unwrap();
        assert_eq!(told, crate::db::Told::Not, "nor of one that was started by way of it and has not come");
    }

    /// A label from before it was written down who set it is as good as an admin's, wherever a session's labels come from
    /// another's or from its node.
    #[tokio::test]
    async fn a_label_that_is_nobodys_by_name_is_held_in_a_fork_and_under_a_nodes_word() {
        let (_dir, db, node) = record().await;
        let (ana, a) = (by("client:ana-phone"), Some("a".to_string()));
        let held = async |id: &str| db.held_labels().await.unwrap().remove(id).unwrap_or_default().remove("project");
        let old = async |id: &str| {
            comes(&db, &node, id, "/w").await;
            let was = r#"UPDATE sessions SET labels = '{"mcp":"x","project":"a"}' WHERE id = ?1"#;
            sqlx::query(was).bind(id).execute(&db.pool).await.unwrap();
        };
        old("s").await;
        let (none, begun) = (Default::default(), Session::default());
        let b = map(&[("project", "b")]);
        let parent = db.session(&node, "s").await.unwrap().unwrap();
        for (id, labels, is) in
            [("fork", &b, "project=b client:ana-phone"), ("plain", &map(&[]), "project=a client:ana-phone")]
        {
            let child = crate::fork::Child {
                id,
                node_id: &node,
                by: "client:ana-phone",
                upto: 0,
                labels,
                without: Some("mcp"),
                decides: false,
                held: &none,
                begun: &begun,
            };
            db.begin_fork(&parent, &child).await.unwrap();
            comes(&db, &node, id, "/w").await;
            let k = db.sessions_of(&[id.to_string()]).await.unwrap().remove(0);
            assert_eq!(k.sources.labels(), k.session.labels);
            let said = k.sources.told().map(|(k, v, s)| format!("{k}={v} {}", s.by)).collect::<Vec<_>>();
            assert_eq!(said, [is]);
        }
        assert_eq!((held("fork").await, held("plain").await), (Some(a.clone()), None));
        // And of that fork again, which she calls something else.
        db.set_labels(&["plain"], &map(&[("project", "c")]), &[], &ana, false).await.unwrap();
        assert_eq!(held("plain").await, Some(a.clone()));

        // What the node says of a beginning is written down with whose word it is, in one step.
        old("t").await;
        let told = db.begun_there(&node, "t", ("client:mac", false), &b, &none, &begun).await.unwrap();
        assert_eq!((told, held("t").await), (crate::db::Told::After, Some(a)));
        assert_eq!(of(&db, "t").await, ["mcp=x ", "project=b client:mac"]);

        // Of one that is deleted it says nothing any more, and what it used is counted as it was.
        sqlx::query("UPDATE sessions SET ended_ms = 5 WHERE id = 't'").execute(&db.pool).await.unwrap();
        assert!(matches!(db.delete_session(&node, "t", 9).await.unwrap(), crate::keep::Deleted::Done));
        let was = db.held_labels().await.unwrap().remove("t");
        let z = map(&[("project", "z")]);
        let again = db.begun_there(&node, "t", ("client:mac", false), &z, &none, &begun).await.unwrap();
        assert_eq!((again, db.held_labels().await.unwrap().remove("t")), (crate::db::Told::Not, was));
        old("t2").await;
        db.begun_there(&node, "t2", ("client:mac", false), &b, &none, &begun).await.unwrap();

        // What a hub of 0.31 set since is what stands, and nothing is held beside it.
        sqlx::query(r#"UPDATE sessions SET labels = '{"project":"z"}' WHERE id = 't2'"#)
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(held("t2").await, None);
    }

    /// A rule is put over the sessions there are while others come and some are labelled by hand: each has what both say,
    /// and the rule says of how many it was.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_rule_overwrites_nothing_that_is_set_meanwhile() {
        let (_dir, db, node) = record().await;
        let ids: Vec<String> = (0..60).map(|n| format!("s{n}")).collect();
        for id in &ids {
            comes(&db, &node, id, "/w/app").await;
        }
        for round in 0..12 {
            let mut by_hand = tokio::task::JoinSet::new();
            for some in ids.chunks(10) {
                let (db, some, round) = (db.clone(), some.to_vec(), round.to_string());
                by_hand.spawn(async move {
                    for id in &some {
                        db.set_labels(&[id], &map(&[("job", &round)]), &[], &Setter::default(), true).await.unwrap();
                    }
                });
            }
            let key = format!("k{round}");
            assert_eq!(db.set_rule(&rule(&key, "", "/w/app", &[(&key, "app")]), false).await.unwrap().filed, 60);
            by_hand.join_all().await;
            for id in &ids {
                let labels = db.session(&node, id).await.unwrap().unwrap().labels;
                assert_eq!((labels.len(), &labels["job"]), (round + 2, &round.to_string()), "{id}: {labels:?}");
            }
        }
    }

    #[tokio::test]
    async fn a_session_has_sixteen_labels_at_most_and_a_rule_fills_what_room_is_left() {
        let (_dir, db, node) = record().await;
        comes(&db, &node, "s", "/w").await;
        let many = |n: usize| -> HashMap<String, String> { (0..n).map(|i| (format!("k{i:02}"), "v".into())).collect() };
        let none = Setter::default();
        let err = db.set_labels(&["s"], &many(17), &[], &none, true).await.unwrap_err();
        assert!(err.downcast_ref::<TooMany>().is_some() && of(&db, "s").await.is_empty());
        assert!(db.set_labels(&["s", "nope"], &many(1), &[], &none, true).await.unwrap().is_none());
        assert!(of(&db, "s").await.is_empty(), "on all or on none");
        db.set_labels(&["s"], &many(15), &[], &none, true).await.unwrap();
        db.set_rule(&rule("wide", "", "/w", &[("a", "1"), ("b", "2")]), false).await.unwrap();
        assert_eq!((of(&db, "s").await.len(), of(&db, "s").await[0].as_str()), (16, "a=1 wide"));
    }

    /// The labels of a record of 0.31: what the rule that wins still gives is its, and all else a person's.
    #[tokio::test]
    async fn what_a_hub_of_0_31_wrote_is_a_rules_where_that_gives_it_still() {
        let (_dir, db, node) = record().await;
        for (id, cwd) in [("a", "/w/app/x"), ("b", "/w/app"), ("c", "/w"), ("d", "/w/apple")] {
            comes(&db, &node, id, cwd).await;
        }
        for (id, labels) in [
            ("a", r#"{"project":"app","team":"x"}"#),
            ("b", r#"{"project":"mine","job":"7","team":"x"}"#),
            ("c", r#"{"project":"work"}"#),
            ("d", r#"{"project":"app"}"#),
        ] {
            sqlx::query("UPDATE sessions SET labels = ?2 WHERE id = ?1")
                .bind(id)
                .bind(labels)
                .execute(&db.pool)
                .await
                .unwrap();
        }
        let old = "INSERT INTO label_rules VALUES ('w', '/w', '{\"project\":\"work\",\"team\":\"x\"}', 'ctl', 1), ('app', '/w/app', '{\"project\":\"app\"}', 'ctl', 1)";
        sqlx::query(old).execute(&db.pool).await.unwrap();
        let taken = include_str!("../migrations/0009_labels.sql").split_once("-- What is there:").unwrap().1;
        sqlx::raw_sql(taken.split_once('\n').unwrap().1).execute(&db.pool).await.unwrap();
        assert_eq!(of(&db, "a").await, ["project=app app", "team=x w"]);
        assert_eq!(of(&db, "b").await, ["job=7 ", "project=mine ", "team=x w"]);
        assert_eq!(of(&db, "c").await, ["project=work w"]);
        assert_eq!(of(&db, "d").await, ["project=app "]);
        // And gone with it.
        assert_eq!(db.delete_rule("", "app", true).await.unwrap().unwrap().filed, 1);
        assert_eq!(
            (of(&db, "a").await, of(&db, "d").await),
            (vec!["project=work w".into(), "team=x w".into()], vec!["project=app ".to_string()])
        );

        // Back at 0.31 a rule that it can hold is there, and what is changed there is a person's.
        db.set_rule(&rule("new", "", "/w/apple", &[("team", "y")]), false).await.unwrap();
        db.set_rule(&rule("home", "", "~/w", &[("team", "z")]), false).await.unwrap();
        db.set_rule(&rule("hers", "ana", "/w", &[("team", "z")]), false).await.unwrap();
        let left: Vec<String> =
            sqlx::query_scalar("SELECT id FROM label_rules ORDER BY id").fetch_all(&db.pool).await.unwrap();
        assert_eq!(left, ["new", "w"]);
        sqlx::query("UPDATE sessions SET labels = '{\"project\":\"theirs\"}' WHERE id = 'a'")
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(of(&db, "a").await, ["project=theirs "]);
        // It took one of the rules away and changed another, and this one is here again; and one began there meanwhile.
        db.set_rule(&rule("new", "", "/w/apple", &[("team", "y"), ("job", "9")]), false).await.unwrap();
        assert_eq!(of(&db, "d").await, ["job=9 new", "project=app ", "team=y new"]);
        let there =
            "DELETE FROM label_rules WHERE id = 'new'; UPDATE label_rules SET cwd_prefix = '/w/app' WHERE id = 'w'";
        sqlx::raw_sql(there).execute(&db.pool).await.unwrap();
        sqlx::raw_sql(include_str!("../migrations/0009_labels.sql")).execute(&db.pool).await.unwrap();
        let now: Vec<_> = db.rules().await.unwrap().into_iter().map(|r| (r.id, r.person, r.cwd)).collect();
        let is = |id: &str, person: &str, cwd: &str| (id.to_string(), person.to_string(), cwd.to_string());
        assert_eq!(now, [is("w", "", "/w/app"), is("home", "", "~/w"), is("hers", "ana", "/w")]);
        assert_eq!(of(&db, "c").await, ["project=work w"], "as it was given");
        assert_eq!(
            of(&db, "d").await,
            ["job=9 ", "project=app ", "team=y "],
            "what a rule gave that is gone is nobody's rule any more"
        );
        sqlx::query("INSERT INTO sessions (node_id, id, harness, cwd, transcript_path, launch, pid, account_label, status, started_ms, labels, launched_by, harness_session)
             VALUES (?1, 'late', 'h', '/home/ank/w/x', '', '', 0, '', '', 1, '{}', 'client:phone', 'late')")
            .bind(&node)
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(db.file_what_was_missed().await.unwrap(), ["late"]);
        assert_eq!(of(&db, "late").await, ["team=z home"], "by a rule that 0.31 knew nothing of");
        assert_eq!(db.delete_rule("", "w", true).await.unwrap().unwrap().cleared, 2, "b and c");
        assert_eq!(of(&db, "a").await, ["project=theirs "]);
    }
}
