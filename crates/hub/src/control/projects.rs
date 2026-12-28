//! The hub's page of projects (ADR-0088, ADR-0117): what a person's sessions were for, those of no project by where they
//! began, and the rules, each of what that person may see. A project's name is whatever anybody called it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use saarthi_proto::control::v2::State;
use saarthi_proto::event::v1::Session;
use serde_json::{Value, json};
use tonic::Status;

use super::internal;
use super::v2::sessions::state_of;
use crate::authz::Res;
use crate::db::{Filter, Known};
use crate::labels::{Kind, Rule, Setter};
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

const PROJECT: &str = "project";
/// Sessions of no project are asked about for as long after they were last at work.
const RECENT_MS: i64 = 30 * 86_400_000;
/// The sessions of a project that the page has at first, and how many it may ask for, or move.
const AT_ONCE: usize = 50;
const MOST_AT_ONCE: usize = 1000;

/// A project's sessions, or without one those of none, that hold these words; from so many on.
#[derive(serde::Deserialize)]
pub(crate) struct Asked {
    project: Option<String>,
    #[serde(default)]
    words: String,
    #[serde(default)]
    ended: bool,
    #[serde(default)]
    from: usize,
    /// So many of them, as it has them already.
    #[serde(default)]
    most: usize,
}

/// A rule as the page sends it: whose sessions of which place are of a project.
#[derive(serde::Deserialize)]
pub(crate) struct NewRule {
    /// The rule that it is in place of.
    of: Option<Of>,
    /// Empty for everybody's.
    #[serde(default)]
    person: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    remote: String,
    #[serde(default)]
    node: String,
    project: String,
    #[serde(default)]
    only_say: bool,
}

#[derive(serde::Deserialize)]
pub(crate) struct Of {
    person: String,
    id: String,
    #[serde(default)]
    only_say: bool,
}

/// None while it lives.
fn last(s: &Session) -> Option<i64> {
    s.ended_ms
}

/// What a session is called in a list: its title, or else how its first prompt begins.
fn title(k: &Known) -> String {
    let text = if k.session.title.is_empty() { &k.first_prompt } else { &k.session.title };
    text.lines().next().unwrap_or_default().chars().take(200).collect()
}

impl Hub {
    pub(crate) async fn projects_of(&self, who: &Who) -> Result<Value, Status> {
        let mut sessions = self.db.sessions(&Filter::default()).await.map_err(internal)?;
        sessions.retain(|s| !s.harness.is_empty() && self.sees(who, s));
        let asking = self.db.asking().await.map_err(internal)?;
        let nodes = self.nodes_for(who).await?;
        let called = |id: &str| nodes.iter().find(|n| n.id == id).map_or_else(|| id.to_string(), |n| n.name.clone());
        let now = now_ms();

        #[derive(Default)]
        struct Project {
            sessions: u32,
            works: u32,
            needs: u32,
            last_ms: i64,
        }
        let mut projects: BTreeMap<&str, Project> = BTreeMap::new();
        for s in &sessions {
            let Some(name) = s.labels.get(PROJECT) else { continue };
            let p = projects.entry(name).or_default();
            p.sessions += 1;
            p.last_ms = p.last_ms.max(last(s).unwrap_or(now));
            match state_of(s, asking.get(&s.id).copied()) {
                State::Waiting => p.needs += 1,
                State::Busy => p.works += 1,
                _ => {}
            }
        }
        let mut projects: Vec<_> = projects.into_iter().collect();
        projects.sort_by_key(|(_, p)| std::cmp::Reverse(p.last_ms));

        let of_none = |s: &&Session| !s.labels.contains_key(PROJECT) && last(s).is_none_or(|ms| now - ms < RECENT_MS);
        let none: Vec<&Session> = sessions.iter().filter(of_none).collect();
        let began = self.db.places_of(&none).await.map_err(internal)?;
        let mut places: HashMap<(String, bool), (BTreeSet<String>, u32, i64)> = HashMap::new();
        for s in &none {
            let at = places.entry(began[&s.id].named()).or_default();
            at.0.insert(called(&s.node_id));
            at.1 += 1;
            at.2 = at.2.max(last(s).unwrap_or(now));
        }
        let mut places: Vec<_> = places.into_iter().collect();
        places.sort_by(|a, b| b.1.1.cmp(&a.1.1).then_with(|| a.0.cmp(&b.0)));

        let labels: Vec<_> = sessions.iter().map(|s| (s.id.as_str(), &s.labels)).collect();
        let layers = self.db.layers_of(&labels).await.map_err(internal)?;
        let mut filed: HashMap<(&str, &str), HashSet<&str>> = HashMap::new();
        for (id, all) in &layers {
            for (_, _, set) in all.told().filter(|(_, _, set)| set.kind == Kind::Rule) {
                filed.entry((&set.person, &set.by)).or_default().insert(id);
            }
        }
        // Whoever may make none reads no list of them, and has the rest of the page.
        let everyone = self.may_rule(who, "").is_ok();
        let own = self.authz.allows(who, "ManageOwnLabelRules", Res::Hub, json!({}));
        let rules = if everyone || own || self.authz.allows(who, "ViewLabelRules", Res::Hub, json!({})) {
            self.rules(who).await?
        } else {
            Vec::new()
        };
        let decides = self.decides_rules(who);
        let rule = |r: &Rule| {
            let others: BTreeMap<_, _> = r.labels.iter().filter(|(k, _)| *k != PROJECT).collect();
            json!({
                "id": r.id, "person": r.person, "cwd": r.cwd, "remote": r.remote,
                "node": if r.node.is_empty() { String::new() } else { called(&r.node) },
                "project": r.labels.get(PROJECT), "others": others,
                "sessions": filed.get(&(&*r.person, &*r.id)).map_or(0, HashSet::len),
                "may": self.may_rule(who, &r.person).is_ok() && (!r.decided || decides),
                // By whom, where that is an admin and the rule another's: it is not theirs to change.
                "set_by": if r.decided && !r.person.is_empty() { &*r.set_by } else { "" },
            })
        };
        Ok(json!({
            "now_ms": now,
            "projects": projects.iter().map(|(name, p)| json!({
                "name": name, "sessions": p.sessions, "works": p.works, "needs": p.needs, "last_ms": p.last_ms,
            })).collect::<Vec<_>>(),
            "none": none.len(),
            "places": places.iter().map(|((name, remote), (on, n, last_ms))| json!({
                "name": name, "remote": remote, "on": on, "sessions": n, "last_ms": last_ms,
            })).collect::<Vec<_>>(),
            "rules": rules.iter().map(rule).collect::<Vec<_>>(),
            "nodes": nodes.iter().map(|n| &n.name).collect::<BTreeSet<_>>(),
            "may": {"own": own, "everyone": everyone},
        }))
    }

    /// The sessions of one project, what waits for somebody first, then what works, and the latest of the rest; and how many
    /// there are that count for it though their person files them elsewhere.
    pub(crate) async fn sessions_in(&self, who: &Who, asked: Asked) -> Result<Value, Status> {
        let mut filter = Filter { ended: (!asked.ended).then_some(false), ..Default::default() };
        match &asked.project {
            Some(name) => drop(filter.labels.insert(PROJECT.into(), name.clone())),
            None => filter.without.push(PROJECT.into()),
        }
        let sessions = self.db.sessions(&filter).await.map_err(internal)?;
        let asking = self.db.asking().await.map_err(internal)?;
        let nodes = self.db.nodes().await.map_err(internal)?;
        let nodes: HashMap<String, String> = nodes.into_iter().map(|n| (n.id, n.name)).collect();
        let now = now_ms();
        let mut theirs: Vec<&Session> =
            sessions.iter().filter(|s| !s.harness.is_empty() && self.sees(who, s)).collect();
        let words = asked.words.trim().to_lowercase();
        if !words.is_empty() {
            let ids: Vec<String> = theirs.iter().map(|s| s.id.clone()).collect();
            let known = self.db.sessions_of(&ids).await.map_err(internal)?;
            let has = |text: &str| text.to_lowercase().contains(&words);
            let of = |k: &Known| {
                let s = &k.session;
                has(&title(k)) || has(&self.authz.whose(s)) || nodes.get(&s.node_id).is_some_and(|name| has(name))
            };
            let held: HashSet<String> = known.iter().filter(|k| of(k)).map(|k| k.session.id.clone()).collect();
            theirs.retain(|s| held.contains(&s.id));
        }
        let mut found: Vec<(u8, i64, &Session)> = Vec::new();
        for s in theirs {
            let rank = match state_of(s, asking.get(&s.id).copied()) {
                State::Waiting => 0,
                State::Busy => 1,
                State::Ended => 3,
                _ => 2,
            };
            found.push((rank, -last(s).unwrap_or(s.started_ms), s));
        }
        found.sort_by(|a, b| (a.0, a.1, &a.2.id).cmp(&(b.0, b.1, &b.2.id)));
        let of = found.len();
        let ids: Vec<String> = found
            .iter()
            .skip(asked.from)
            .take(asked.most.clamp(AT_ONCE, MOST_AT_ONCE))
            .map(|(.., s)| s.id.clone())
            .collect();
        let known = self.db.sessions_of(&ids).await.map_err(internal)?;
        let mut known: HashMap<String, Known> = known.into_iter().map(|k| (k.session.id.clone(), k)).collect();
        let row = |k: Known| {
            let s = &k.session;
            let state = match state_of(s, asking.get(&s.id).copied()) {
                State::Waiting => "needs",
                State::Busy => "works",
                State::Ended => "ended",
                _ => "ready",
            };
            let set = k.sources.told().find(|(key, ..)| *key == PROJECT).map(|(_, _, set)| self.filed_by(who, set));
            json!({
                "id": s.id, "node_id": s.node_id, "node": nodes.get(&s.node_id), "state": state,
                "title": title(&k),
                "person": self.authz.whose(s), "last_ms": last(s).unwrap_or(now), "by": set,
                // That its model does not answer, while it works.
                "unanswered": k.unanswered.as_ref().filter(|_| state == "works").map(|u| json!({"since_ms": u.since_ms, "why": u.why})),
                // Of which it is for whoever decides, where that is another (ADR-0117, 6).
                "held": k.sources.held().get(PROJECT).map(|value| json!({"project": value})),
                "may": self.authz.allows(who, "SetLabels", Res::Session { node: &s.node_id, id: &s.id }, json!({})),
            })
        };
        let rows: Vec<Value> = ids.iter().filter_map(|id| known.remove(id)).map(row).collect();
        let elsewhere = if asked.from == 0 { self.counted_too(who, &asked.project).await? } else { Vec::new() };
        Ok(json!({"now_ms": now, "of": of, "sessions": rows, "elsewhere": elsewhere}))
    }

    /// Whose sessions are of a project for those who decide, and of another for their person.
    async fn counted_too(&self, who: &Who, project: &Option<String>) -> Result<Vec<Value>, Status> {
        let held = self.db.held_labels().await.map_err(internal)?;
        let of = |labels: &HashMap<String, Option<String>>| labels.get(PROJECT) == Some(project);
        let ids: Vec<String> = held.into_iter().filter(|(_, labels)| of(labels)).map(|(id, _)| id).collect();
        let mut out: BTreeMap<(String, Option<String>), u32> = BTreeMap::new();
        for k in self.db.sessions_of(&ids).await.map_err(internal)? {
            let is = k.session.labels.get(PROJECT);
            if is != project.as_ref() && self.sees(who, &k.session) {
                *out.entry((self.authz.whose(&k.session), is.cloned())).or_default() += 1;
            }
        }
        let one = |((person, project), n)| json!({"person": person, "project": project, "sessions": n});
        Ok(out.into_iter().map(one).collect())
    }

    /// Who filed a session, as `who` is told (ADR-0117, 8).
    fn filed_by(&self, who: &Who, set: &Setter) -> Value {
        let (_, by) = self.set_by(who, set);
        match set.kind {
            Kind::Rule => json!({"rule": by}),
            // Its id ends in digits that tell two of one name apart.
            Kind::App => json!({"app": by.trim_start_matches("app:").rsplit_once('.').map_or(&*by, |(name, _)| name)}),
            Kind::Person if by.starts_with("session:") => json!({"session": true}),
            Kind::Person if by.is_empty() => json!({}),
            Kind::Person => json!({"person": match by.strip_prefix("person:") {
                Some(name) => name.to_string(),
                None => self.authz.owner_of(&by),
            }}),
        }
    }

    /// Makes a rule or changes one, or only says of how many sessions that would be.
    pub(crate) async fn file_by(&self, who: &Who, new: NewRule) -> Result<Value, Status> {
        self.may_rule(who, &new.person)?;
        let project = new.project.trim().to_string();
        if project.is_empty() {
            return Err(Status::invalid_argument("name a project"));
        }
        let rules = self.rules(who).await?;
        let of = new.of.as_ref();
        let was = match of {
            None => None,
            Some(of) => {
                let was = rules.iter().find(|r| r.person == of.person && r.id == of.id);
                Some(was.ok_or_else(|| Status::not_found("this rule is there no more"))?)
            }
        };
        let taken = |id: &str| {
            let another = |r: &&Rule| was.is_none_or(|was| (&was.person, &was.id) != (&r.person, &r.id));
            rules.iter().filter(another).any(|r| r.person == new.person && r.id == id)
        };
        // What it is called in a terminal: as the project, as far as that can be typed.
        let word: String = project.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(40).collect();
        let word = Some(word.trim_matches('-')).filter(|w| !w.is_empty()).unwrap_or("rule");
        let named = std::iter::once(word.to_string()).chain((2..).map(|n| format!("{word}-{n}")));
        let id = was.map(|r| r.id.clone()).into_iter().chain(named).find(|id| !taken(id)).expect("there is no last");
        // It keeps what else it gives.
        let mut labels = was.map(|r| r.labels.clone()).unwrap_or_default();
        labels.insert(PROJECT.into(), project);
        let node = if new.node.is_empty() { new.node } else { self.node_called(who, &new.node).await? };
        let rule =
            Rule { id, person: new.person, cwd: new.cwd, remote: new.remote, node, labels, ..Default::default() };
        let of = of.map(|of| (of.person.as_str(), of.id.as_str()));
        let filed = self.put_rule(who, rule, of, new.only_say).await?;
        Ok(json!({"gain": filed.filed, "lose": filed.cleared}))
    }

    pub(crate) async fn file_no_more_by(&self, who: &Who, of: Of) -> Result<Value, Status> {
        let filed = self.take_rule(who, &of.person, &of.id, of.only_say).await?;
        Ok(json!({"gain": filed.filed, "lose": filed.cleared}))
    }

    /// Files sessions under a project, or none, all of them or none of them.
    pub(crate) async fn file(&self, who: &Who, ids: &[String], project: Option<String>) -> Result<(), Status> {
        let project = project.map(|p| p.trim().to_string());
        if project.as_deref() == Some("") {
            return Err(Status::invalid_argument("name a project"));
        }
        if ids.len() > MOST_AT_ONCE {
            return Err(Status::invalid_argument(format!("at most {MOST_AT_ONCE} sessions at once")));
        }
        let known = self.db.sessions_of(ids).await.map_err(internal)?;
        let theirs = known.iter().map(|k| &k.session).filter(|s| self.sees(who, s));
        let sessions: Vec<(String, String)> = theirs.map(|s| (s.node_id.clone(), s.id.clone())).collect();
        if sessions.is_empty() || sessions.len() != ids.iter().collect::<HashSet<_>>().len() {
            return Err(Status::not_found("a session of these is not there"));
        }
        let remove = if project.is_none() { vec![PROJECT.to_string()] } else { Vec::new() };
        let set = project.map(|p| (PROJECT.to_string(), p)).into_iter().collect();
        self.label_sessions(who, &sessions, &set, &remove).await.map(drop)
    }
}
