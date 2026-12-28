//! Whose a session is that an app or another session started (ADR-0110): the person it is for, the app, and the sessions above
//! it. It is written down before its machine is asked, and is the hub's word: nothing that is read later, a name that passed to
//! somebody else or a session that was deleted, changes it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use saarthi_proto::control::v2::{Bounds, failure::Why};
use saarthi_proto::failure;
use serde_json::{Value, json};
use sqlx::Row;
use tonic::Status;

use crate::authz::Res;
use crate::control::{Attempt, internal};
use crate::db::Db;
use crate::node_service::Hub;
use crate::who::Who;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Line {
    pub person: String,
    pub app: Option<String>,
    /// The first of all first.
    pub above: Vec<String>,
    /// Who launched the first of them, or this when none is above it.
    pub launcher: String,
}

/// The sessions that others are starting or going on with now, by the first above them.
#[derive(Default)]
pub struct Starting {
    now: Arc<Mutex<HashMap<String, Vec<String>>>>,
    /// Held while they are counted, so that two at once do not both have the last place.
    counting: tokio::sync::Mutex<()>,
}

/// A place among those that live below one session, until its session is one of them or came to nothing.
pub(crate) struct Place {
    now: Arc<Mutex<HashMap<String, Vec<String>>>>,
    first: String,
    session: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut now = self.now.lock().expect("not poisoned");
        if let Some(all) = now.get_mut(&self.first) {
            all.retain(|s| *s != self.session);
            if all.is_empty() {
                now.remove(&self.first);
            }
        }
    }
}

/// What a session gives another: its own bounds, to which it may add. A tool that it names to run without asking is kept in
/// what is asked, for the policies to refuse.
pub(crate) fn as_bound(own: &Bounds, asked: Option<Bounds>) -> Bounds {
    let Some(asked) = asked else { return own.clone() };
    let mut all = own.clone();
    all.system_prompt = [&own.system_prompt, &asked.system_prompt]
        .into_iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n\n");
    for (all, asked) in
        [(&mut all.allowed_tools, asked.allowed_tools), (&mut all.disallowed_tools, asked.disallowed_tools)]
    {
        for tool in asked {
            if !all.contains(&tool) {
                all.push(tool);
            }
        }
    }
    all
}

/// A refusal, with what a session may instead: an agent that heard only that it may not asked its person for another account,
/// and did not leave out what was too much ([[EXP-20261226-ktshq6]]). It is as the default policies have it.
pub(crate) fn instead(refused: Status, may: &str) -> Status {
    match failure::why(&refused) {
        Some(why @ Why::Refused(_)) => failure::fail(format!("{}. {may}", refused.message()), why),
        _ => refused,
    }
}

/// The same of a call on a session, itself or one that it started.
pub(crate) fn nor_that(refused: Status) -> Status {
    let may = "A session reads itself and those that it started, and steers those alone, and in `plan` gives work only to such as are \
               in `plan` too; how they run stays as it was begun, and what they ask a person answers";
    instead(refused, may)
}

/// The same of one more session, `deep` below the first with so many that `live`.
fn as_it_is(refused: Status, live: usize, deep: usize) -> Status {
    let may = format!(
        "A session starts another, or goes on with one that it started, only as it is itself: on its own machine, in its own \
         mode, profile and account, so leave those out; and in `plan` it goes on only with such as are in `plan`. No more than 8 of them live at once and none is more than 3 deep, \
         counted from the first: {live} live now, and this one would be {deep} deep. One that is done makes room when it is \
         ended (`saarthi kill <session>`)"
    );
    instead(refused, &may)
}

impl Hub {
    /// Whether `client` may start a session on a node as `context` has it, and writes down whose it will be when that is not
    /// said by who launched it alone.
    pub(crate) async fn may_start(
        &self,
        client: &Who,
        by: &Attempt,
        node: &str,
        mut context: Value,
    ) -> Result<Option<Place>, Status> {
        let line = match client {
            Who::App { id, person, .. } => {
                Line { person: person.clone(), app: Some(id.clone()), above: Vec::new(), launcher: client.launcher() }
            }
            Who::Session { id, person, app, first, .. } => {
                let mut above = self.db.line(id).await.map_err(internal)?.map(|l| l.above).unwrap_or_default();
                above.push(id.clone());
                Line { person: person.clone(), app: app.clone(), above, launcher: first.clone() }
            }
            _ => {
                self.authz.check(client, "Spawn", Res::Node(node), context)?;
                return Ok(None);
            }
        };
        let deep = line.above.len();
        let (place, live) = match line.above.first() {
            Some(first) => {
                let (place, live) = self.place_below(first, &by.session).await?;
                context["depth"] = json!(deep);
                context["live"] = json!(live);
                (Some(place), live)
            }
            None => (None, 0),
        };
        let may = self.authz.check(client, "Spawn", Res::Node(node), context);
        may.map_err(|e| if place.is_some() { as_it_is(e, live, deep) } else { e })?;
        self.db.write_line(&by.session, &line).await.map_err(internal)?;
        self.authz.set_line(&by.session, line);
        Ok(place)
    }

    /// Whether `client` may go on with a session under an account, or fork it. One that a session goes on with lives again,
    /// and takes its place.
    pub(crate) async fn may_go_on(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        mut context: Value,
    ) -> Result<Option<Place>, Status> {
        let Who::Session { id: own, .. } = client else {
            self.may_session(client, "Resume", node, id, context).await?;
            return Ok(None);
        };
        let above = self.db.line(own).await.map_err(internal)?.map(|l| l.above).unwrap_or_default();
        let (place, live) = self.place_below(above.first().unwrap_or(own), id).await?;
        context["live"] = json!(live);
        let deep = self.db.line(id).await.map_err(internal)?.map_or(0, |l| l.above.len());
        self.may_session(client, "Resume", node, id, context).await.map_err(|e| as_it_is(e, live, deep))?;
        Ok(Some(place))
    }

    /// Takes a place for `session` below `first`, and says how many others live there or are about to.
    async fn place_below(&self, first: &str, session: &str) -> Result<(Place, usize), Status> {
        let _one = self.starting.counting.lock().await;
        let mut live: HashSet<String> = self.db.live_below(first).await.map_err(internal)?.into_iter().collect();
        let place = Place { now: self.starting.now.clone(), first: first.into(), session: session.into() };
        let mut now = self.starting.now.lock().expect("not poisoned");
        let all = now.entry(first.into()).or_default();
        live.extend(all.iter().cloned());
        live.remove(session);
        all.push(session.into());
        Ok((place, live.len()))
    }

    /// Forgets whose a session was to be that did not come to be.
    pub(crate) async fn never_was(&self, by: &Attempt) {
        if by.may_be_done() {
            return;
        }
        match self.db.forget_line(&by.session).await {
            Ok(true) => self.authz.forget_line(&by.session),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %format!("{e:#}"), "whose a session was to be is not forgotten"),
        }
    }
}

fn line_from(r: &sqlx::sqlite::SqliteRow) -> anyhow::Result<Line> {
    let app: String = r.get("app");
    Ok(Line {
        person: r.get("person"),
        app: Some(app).filter(|a| !a.is_empty()),
        above: serde_json::from_str(r.get("above"))?,
        launcher: r.get("launcher"),
    })
}

impl Db {
    pub(crate) async fn lines(&self) -> anyhow::Result<HashMap<String, Line>> {
        let rows = sqlx::query("SELECT * FROM begun").fetch_all(&self.pool).await?;
        rows.iter().map(|r| Ok((r.get("session"), line_from(r)?))).collect()
    }

    async fn line(&self, session: &str) -> anyhow::Result<Option<Line>> {
        let row =
            sqlx::query("SELECT * FROM begun WHERE session = ?1").bind(session).fetch_optional(&self.pool).await?;
        row.as_ref().map(line_from).transpose()
    }

    async fn write_line(&self, session: &str, l: &Line) -> anyhow::Result<()> {
        sqlx::query("INSERT OR REPLACE INTO begun (session, person, app, above, launcher) VALUES (?1, ?2, ?3, ?4, ?5)")
            .bind(session)
            .bind(&l.person)
            .bind(l.app.as_deref().unwrap_or_default())
            .bind(serde_json::to_string(&l.above)?)
            .bind(&l.launcher)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Whether it was forgotten: not one that there is.
    async fn forget_line(&self, session: &str) -> anyhow::Result<bool> {
        let done =
            sqlx::query("DELETE FROM begun WHERE session = ?1 AND NOT EXISTS (SELECT 1 FROM sessions WHERE id = ?1)")
                .bind(session)
                .execute(&self.pool)
                .await?;
        Ok(done.rows_affected() > 0)
    }

    async fn live_below(&self, first: &str) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT s.id FROM begun b JOIN sessions s ON s.id = b.session
             WHERE b.above ->> 0 = ?1 AND s.ended_ms IS NULL AND s.harness <> ''",
        )
        .bind(first)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use saarthi_proto::event::v1::Session;

    use super::*;
    use crate::tokens::Tokens;

    /// What stands below what is known after a restart, though one between them was deleted, and is counted for who launched
    /// the first.
    #[tokio::test]
    async fn a_line_outlives_the_hub_and_the_sessions_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let none = || Tokens::parse("").unwrap();
        let build = || Hub::build(crate::config::Config::new(dir.path().join("hub.db"), none(), none()));
        let hub = build().await.unwrap();
        let (node, _) = hub.db.register_node("mac", "0", 1).await.unwrap();
        for (id, above) in [("s_1", vec![]), ("s_3", vec!["s_1".to_string(), "s_2".into()])] {
            if !above.is_empty() {
                let line = Line { person: "owner".into(), app: None, above, launcher: "client:phone".into() };
                hub.db.write_line(id, &line).await.unwrap();
            }
            let (none, held) = (Default::default(), Default::default());
            hub.db.record_launch(&node, id, "session:s_2", &none, &held, &Session::default()).await.unwrap();
            let s = Session { id: id.into(), harness: "claude-code".into(), started_ms: 1, ..Default::default() };
            hub.db.store_session(&node, &s).await.unwrap();
        }
        assert_eq!(hub.db.live_below("s_1").await.unwrap(), ["s_3"]);
        let hub = build().await.unwrap();
        let who = |id: &str| Who::Session {
            id: id.into(),
            node: node.clone(),
            person: "owner".into(),
            app: None,
            first: String::new(),
        };
        let sees =
            |by: &str, id| hub.authz.allows(&who(by), "ViewSession", Res::Session { node: &node, id }, json!({}));
        assert!(sees("s_1", "s_3") && sees("s_3", "s_3") && !sees("s_3", "s_1"));
        let s = hub.db.session(&node, "s_3").await.unwrap().unwrap();
        assert_eq!(hub.spends(&s).await.unwrap().launched_by, "client:phone");
    }

    /// What a client launched that was revoked since is its person's still, after a restart too.
    #[tokio::test]
    async fn what_a_revoked_client_launched_stays_its_persons() {
        let dir = tempfile::tempdir().unwrap();
        let none = || Tokens::parse("").unwrap();
        let build = || Hub::build(crate::config::Config::new(dir.path().join("hub.db"), none(), none()));
        let hub = build().await.unwrap();
        crate::people::onboard(&hub, "ana", "member", "x").await.unwrap();
        let kind = crate::people::Kind::Client;
        let (id, _) = crate::people::add_token(&hub, kind, "old", "ana", "", "", "x").await.unwrap();
        crate::people::revoke_token(&hub, &id, false, "x").await.unwrap();
        let s = Session { launched_by: "client:old".into(), node_id: "owners".into(), ..Default::default() };
        for hub in [hub, build().await.unwrap()] {
            assert_eq!((hub.authz.whose(&s), hub.authz.person_for("", "client:old")), ("ana".into(), "ana".into()));
        }
    }
}
