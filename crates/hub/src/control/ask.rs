//! A question that an app puts to people on a session it launched (ADR-0103, 13): an open request like any other,
//! with who asked on it. The hub alone holds it: no node hears of it, nor the agent.

use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

use saarthi_harness::Question;
use saarthi_proto::control::v1::{PendingClosedOnNode, PendingOnNode, update};
use saarthi_proto::control::v2::{Refused, State, WrongState, failure::Why};
use saarthi_proto::event::v1::{Answers, PendingClosed, PendingKind, PendingRequest, ReleaseReason};
use saarthi_proto::event::v2::{self, CloseReason, RequestClosed, RequestKind, fact::Body};
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::CommandResult;
use saarthi_proto::prost::Message;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::Row;
use tokio::sync::broadcast::error::RecvError;
use tonic::Status;

use super::requests::{by_launcher, taken};
use super::{Decision, internal};
use crate::db::{Db, Known};
use crate::live::News;
use crate::node_service::{Hub, now_ms, tell};
use crate::who::Who;

/// How long a question stays when its asker does not say.
const OPEN: Duration = Duration::from_secs(24 * 3600);

/// How many questions of apps may be open on a session: a person answers them one after the other.
const MOST: i64 = 10;

/// Held while one is put and told of, so that no two count the same, and none is told to be over before it is told to be there.
static PUTTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What became of a question.
pub(crate) enum Asked {
    Answered(Answers),
    Open,
}

/// One that the hub holds.
struct Held {
    node: String,
    session: String,
    asked_by: String,
    input: String,
}

/// The same for the same asker and request, so that a call made again is about the same question.
fn name(client: &str, request: &str) -> String {
    let of = match request {
        "" => uuid::Uuid::new_v4().to_string(),
        request => format!("{client} {request}"),
    };
    format!("q_{}", &format!("{:x}", Sha256::digest(of))[..24])
}

/// Goes on with it to its end when the caller hangs up: what is written down is told of too.
async fn through<T: Send + 'static>(f: impl Future<Output = Result<T, Status>> + Send + 'static) -> Result<T, Status> {
    tokio::spawn(f).await.map_err(|e| internal(e.into()))?
}

impl Hub {
    /// Whether a client asks people on a session: what it launched, and an app also what that started in turn.
    pub(crate) fn asks_on(&self, client: &Who, s: &saarthi_proto::event::v1::Session) -> bool {
        match client {
            Who::App { id, .. } => self.authz.app_of(s).as_deref() == Some(id),
            _ => s.launched_by == client.launcher(),
        }
    }

    /// Whether a client may put questions on a session: it is its own, and the policies let it.
    pub(crate) fn may_ask(&self, client: &Who, k: &Known) -> Result<(), Status> {
        let s = &k.session;
        if !self.asks_on(client, s) {
            let why =
                Refused { action: "Ask".into(), resource: s.id.clone(), reason: "it was launched by another".into() };
            return Err(fail("only who launched a session asks people on it", Why::Refused(why)));
        }
        let of = crate::authz::Res::Session { node: &s.node_id, id: &s.id };
        self.authz.check(client, "Ask", of, json!({}))
    }

    /// Puts the questions, or finds them put by the same `request` before, and waits for the answers until
    /// `within` is over: the question's id, and what became of it by then.
    pub(crate) async fn put(
        &self,
        client: &Who,
        k: &Known,
        request: &str,
        questions: &[Question],
        within: Duration,
        open: Option<Duration>,
    ) -> Result<(String, Asked), Status> {
        let id = name(&client.to_string(), request);
        // Before it is looked at, so that no answer falls between.
        let mut news = self.live.subscribe();
        self.close_overdue(now_ms()).await?;
        if let Some(was) = self.db.request(&id).await.map_err(internal)? {
            let same = saarthi_harness::named(&k.session.harness).is_none_or(|h| {
                serde_json::from_str::<serde_json::Value>(&was.input).is_ok_and(|was| was == h.asking(questions).1)
            });
            if was.session != k.session.id || !same {
                return Err(super::once::another(request));
            }
        } else {
            let (hub, client, k, id, questions) =
                (self.clone(), client.clone(), k.clone(), id.clone(), questions.to_vec());
            through(async move { hub.open(&client, &k, &id, &questions, open.unwrap_or(OPEN)).await }).await?;
        }
        let until = tokio::time::Instant::now() + within;
        loop {
            if let Some(closed) = self.db.request(&id).await.map_err(internal)?.and_then(|a| a.closed) {
                return match self.db.answers(&id).await.map_err(internal)? {
                    Some(answers) => Ok((id, Asked::Answered(answers))),
                    None => {
                        Err(fail("the question is closed, and nobody answered it", Why::Closed(by_launcher(closed))))
                    }
                };
            }
            // Until something is said of it or its session, its own time is over, or this call's.
            let left = self.db.stays_until(&id).await.map_err(internal)? - now_ms();
            let over = tokio::time::Instant::now() + Duration::from_millis(left.max(0) as u64);
            loop {
                let heard = match tokio::time::timeout_at(until.min(over), news.recv()).await {
                    Err(_) if over <= until => {
                        self.close_overdue(now_ms()).await?;
                        break;
                    }
                    Err(_) => return Ok((id, Asked::Open)),
                    Ok(Ok(News::Is(update))) => update.body,
                    // It may have been among what was missed.
                    Ok(Err(RecvError::Lagged(_))) => break,
                    Ok(Ok(_)) => continue,
                    Ok(Err(RecvError::Closed)) => return Err(Status::unavailable("the hub is stopping")),
                };
                match heard {
                    Some(update::Body::PendingClosed(c)) if c.closed.as_ref().is_some_and(|c| c.pending_id == id) => {
                        break;
                    }
                    Some(update::Body::Session(s)) if s.id == k.session.id && s.ended_ms.is_some() => {
                        self.close_overdue(now_ms()).await?;
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    async fn open(
        &self,
        client: &Who,
        k: &Known,
        id: &str,
        questions: &[Question],
        open: Duration,
    ) -> Result<(), Status> {
        if k.session.ended_ms.is_some() {
            let ended = Why::State(WrongState { is: State::Ended.into() });
            return Err(fail("the session has ended: nobody looks at it for a question", ended));
        }
        if questions.is_empty() || questions.iter().any(|q| q.text.trim().is_empty()) {
            return Err(Status::invalid_argument("there is no question"));
        }
        let harness = saarthi_harness::named(&k.session.harness);
        let harness = harness.ok_or_else(|| Status::failed_precondition("nobody here knows its harness"))?;
        let (tool, input) = harness.asking(questions);
        let (node, session, now) = (&k.session.node_id, &k.session.id, now_ms());
        let request = v2::Request {
            id: id.into(),
            kind: RequestKind::Question.into(),
            tool: tool.clone(),
            input_json: input.to_string(),
        };
        let _putting = PUTTING.lock().await;
        if self.db.asked_on(session, id).await.map_err(internal)? >= MOST {
            return Err(Status::resource_exhausted(format!(
                "{MOST} questions are open on the session: wait for an answer, or withdraw one"
            )));
        }
        let (asked_by, closes_ms) = (client.launcher(), now + open.as_millis() as i64);
        let by = (asked_by.as_str(), closes_ms);
        let stored = self.db.asked_by(node, session, now, request, by).await.map_err(internal)?;
        // Two calls at once: the other has put it.
        if stored.is_empty() {
            return Ok(());
        }
        for s in stored {
            tell(self, s).await.map_err(internal)?;
        }
        let p = PendingRequest {
            id: id.into(),
            session_id: session.clone(),
            kind: PendingKind::Question.into(),
            tool_name: tool,
            tool_input_json: input.to_string(),
            created_ms: now,
        };
        self.notifier.pending(&self.node_name(node).await?, node, &k.session.harness, &p, &client.to_string());
        let on = PendingOnNode { node_id: node.clone(), request: Some(p) };
        self.live.publish(saarthi_proto::control::v1::Update { body: Some(update::Body::Pending(on)) });
        Ok(())
    }

    /// Decides a question that an app put; none for any other request.
    pub(super) async fn decide_asked(
        &self,
        client: &Who,
        id: &str,
        decision: &Option<Decision>,
    ) -> Result<Option<CommandResult>, Status> {
        let Some(held) = self.db.held_here(id).await.map_err(internal)? else { return Ok(None) };
        let (how, answers) = match decision {
            Some(Decision::Answers(answers)) => {
                let harness = self.db.session(&held.node, &held.session).await.map_err(internal)?;
                let harness = harness.and_then(|s| saarthi_harness::named(&s.harness));
                let input = serde_json::from_str(&held.input).unwrap_or_default();
                let questions = harness.map(|h| h.shown(&harness_question(h), &input).questions).unwrap_or_default();
                let given =
                    answers.answers.iter().map(|(q, a)| (q.clone(), a.values.clone())).collect::<BTreeMap<_, _>>();
                saarthi_harness::checked(&questions, &given).map_err(Status::invalid_argument)?;
                ("answers", Some(answers))
            }
            Some(Decision::Deny(_)) => ("deny", None),
            _ => return Err(Status::invalid_argument("a question is answered, or turned down")),
        };
        let (hub, id, client, answers) = (self.clone(), id.to_string(), client.to_string(), answers.cloned());
        through(async move { hub.decided(&held, &id, &client, how, answers.as_ref()).await }).await?;
        Ok(Some(CommandResult { ok: true, ..Default::default() }))
    }

    /// Takes a question back, as its asker alone may.
    pub(crate) async fn withdraw(&self, client: &Who, id: &str) -> Result<(), Status> {
        let Some(held) = self.db.held_here(id).await.map_err(internal)? else {
            return Err(match self.db.request(id).await.map_err(internal)?.and_then(|r| r.closed) {
                Some(closed) => taken(closed),
                None => Status::failed_precondition("only a question that an app put is withdrawn"),
            });
        };
        if held.asked_by != client.launcher() {
            let why = Refused { action: "Ask".into(), resource: id.into(), reason: "another asked it".into() };
            return Err(fail("only who asked a question withdraws it", Why::Refused(why)));
        }
        let (hub, id, client) = (self.clone(), id.to_string(), client.to_string());
        through(async move { hub.decided(&held, &id, &client, "withdrawn", None).await }).await
    }

    /// Takes the first decision on a question, and closes it by that.
    async fn decided(
        &self,
        held: &Held,
        id: &str,
        by: &str,
        how: &str,
        answers: Option<&Answers>,
    ) -> Result<(), Status> {
        if !self.db.decide(id, by, how, answers).await.map_err(internal)? {
            let closed = self.db.request(id).await.map_err(internal)?.and_then(|r| r.closed);
            return Err(taken(closed.unwrap_or_default()));
        }
        self.close_asked(held, id, CloseReason::Resolved).await
    }

    /// Closes the questions whose time is over, and those of sessions that are.
    pub(crate) async fn close_overdue(&self, now: i64) -> Result<(), Status> {
        for (id, held, reason) in self.db.overdue(now).await.map_err(internal)? {
            self.close_asked(&held, &id, reason).await?;
        }
        Ok(())
    }

    async fn close_asked(&self, held: &Held, id: &str, reason: CloseReason) -> Result<(), Status> {
        // One may be seen in the record before anybody is told of it.
        drop(PUTTING.lock().await);
        let (node, session) = (&held.node, &held.session);
        let closed = RequestClosed { id: id.into(), reason: reason.into(), ..Default::default() };
        let said = vec![v2::Fact { body: Some(Body::Closed(closed)) }];
        for s in self.db.said(node, session, now_ms(), said).await.map_err(internal)? {
            tell(self, s).await.map_err(internal)?;
        }
        let reason = match reason {
            CloseReason::Timeout => ReleaseReason::Timeout,
            CloseReason::SessionEnded => ReleaseReason::SessionEnded,
            _ => ReleaseReason::Resolved,
        };
        let closed = Some(PendingClosed { pending_id: id.into(), reason: reason.into(), ..Default::default() });
        let on = PendingClosedOnNode { node_id: node.clone(), closed };
        self.live.publish(saarthi_proto::control::v1::Update { body: Some(update::Body::PendingClosed(on)) });
        Ok(())
    }
}

/// What a harness calls its question.
fn harness_question(h: &dyn saarthi_harness::Harness) -> String {
    h.asking(&[]).0
}

impl Db {
    /// How many questions of apps are open on a session beside this one.
    async fn asked_on(&self, session: &str, but: &str) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM requests
             WHERE session_id = ?1 AND id <> ?2 AND closed_ms IS NULL AND asked_by <> ''",
        )
        .bind(session)
        .bind(but)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn stays_until(&self, id: &str) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar("SELECT closes_ms FROM requests WHERE id = ?1").bind(id).fetch_one(&self.pool).await?)
    }

    /// Whether this is the first decision on a question, which is kept.
    async fn decide(&self, id: &str, by: &str, how: &str, answers: Option<&Answers>) -> anyhow::Result<bool> {
        let done = sqlx::query(
            "UPDATE requests SET by = ?2, decision = ?3, answers = ?4
             WHERE id = ?1 AND closed_ms IS NULL AND decision = ''",
        )
        .bind(id)
        .bind(by)
        .bind(how)
        .bind(answers.map(|a| a.encode_to_vec()))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    async fn answers(&self, id: &str) -> anyhow::Result<Option<Answers>> {
        let kept: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT answers FROM requests WHERE id = ?1").bind(id).fetch_one(&self.pool).await?;
        Ok(kept.map(|a| Answers::decode(a.as_slice())).transpose()?)
    }

    /// Who asked each open question of an app's.
    pub(crate) async fn askers(&self) -> anyhow::Result<std::collections::HashMap<String, String>> {
        let all: Vec<(String, String)> =
            sqlx::query_as("SELECT id, asked_by FROM requests WHERE closed_ms IS NULL AND asked_by <> ''")
                .fetch_all(&self.pool)
                .await?;
        Ok(all.into_iter().collect())
    }

    /// An open question that the hub holds itself.
    async fn held_here(&self, id: &str) -> anyhow::Result<Option<Held>> {
        let row = sqlx::query("SELECT * FROM requests WHERE id = ?1 AND closed_ms IS NULL AND asked_by <> ''")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(held))
    }

    /// Those that are over by now, each with why: decided by a hub that stopped before it said so, with its session,
    /// or with its time.
    async fn overdue(&self, now: i64) -> anyhow::Result<Vec<(String, Held, CloseReason)>> {
        let rows = sqlx::query(
            "SELECT r.*, s.ended_ms IS NOT NULL AS over FROM requests r JOIN sessions s ON s.id = r.session_id
             WHERE r.closed_ms IS NULL AND r.asked_by <> '' AND (r.closes_ms <= ?1 OR s.ended_ms IS NOT NULL OR r.decision <> '')",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        let why = |r: &sqlx::sqlite::SqliteRow| match (r.get::<&str, _>("decision"), r.get("over")) {
            ("", true) => CloseReason::SessionEnded,
            ("", false) => CloseReason::Timeout,
            _ => CloseReason::Resolved,
        };
        Ok(rows.iter().map(|r| (r.get("id"), held(r), why(r))).collect())
    }
}

fn held(r: &sqlx::sqlite::SqliteRow) -> Held {
    Held { node: r.get("node_id"), session: r.get("session_id"), asked_by: r.get("asked_by"), input: r.get("input") }
}
