//! When a person is told that what they asked for is done (ADR-0104): once for each prompt, when neither
//! Claude nor an agent of it works on it any more. What a turn's end means is weighed from the record as it
//! stands, at that end, when an agent's state changes and as time passes, so nothing is lost with the hub's
//! memory and the order of the events does not matter.

use anyhow::Result;
use saarthi_proto::event::v2::{AgentState, Ended, Event, Reason, Turn, fact::Body};
use saarthi_proto::prost::Message;
use sqlx::Row;

use crate::agents::{at_work, is_waited_for, kept};
use crate::db::Db;

/// How long after its last agent was done a session is given to go on by itself: its notification begins a turn.
const GRACE_MS: i64 = 10_000;
/// Within what time a prompt's line and the word that its turn began come, whichever is first.
const TOGETHER_MS: i64 = 5_000;

/// Where a session stands with what was last asked of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Story {
    pub node_id: String,
    pub node: String,
    pub cwd: String,
    /// It ended after its last turn, or was killed and is there again.
    gone: bool,
    /// How its last turn ended, unless it runs.
    end: Option<(Reason, i64)>,
    pub error: String,
    /// What the turn is of: when it was asked for, by a person or by another session. One that an agent began is of
    /// what its session was asked before; one that began by itself is of itself.
    pub cause_ms: i64,
    /// One of its agents began it.
    by_agent: bool,
    /// Up to which cause somebody was told.
    told_ms: i64,
    /// An agent of it works, as far as was heard lately.
    at_work: bool,
    /// When the last of its agents was done, or fell silent, if that was after the turn; else 0.
    left_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing is to be told, until something else happens.
    Nothing,
    /// Not yet: to be weighed again as time passes.
    Later,
    Finished,
    /// It came to an end in an error, which nobody sees who was waiting for its agents.
    Failed,
}

impl Story {
    /// The rules, the first that fits; the table in ADR-0104 has them in the same order.
    pub fn verdict(&self, now_ms: i64, long_ms: i64) -> Verdict {
        let Some((reason, ended_ms)) = self.end.filter(|_| !self.gone) else { return Verdict::Nothing };
        if !matches!(reason, Reason::Done | Reason::Error) {
            return Verdict::Nothing;
        }
        if self.at_work {
            return Verdict::Later;
        }
        if self.cause_ms <= self.told_ms {
            return Verdict::Nothing;
        }
        if now_ms < self.left_ms + GRACE_MS {
            return Verdict::Later;
        }
        let until = if self.left_ms > 0 { now_ms } else { ended_ms };
        if until - self.cause_ms < long_ms {
            return Verdict::Nothing;
        }
        match reason {
            Reason::Done => Verdict::Finished,
            // As for any turn that fails at once, whoever asked is there, unless agents were waited for.
            _ if self.by_agent || self.left_ms > 0 => Verdict::Failed,
            _ => Verdict::Nothing,
        }
    }
}

impl Db {
    /// Where a session stands at `now_ms`; `None` when it had no turn.
    pub async fn story(&self, id: &str, now_ms: i64) -> Result<Option<Story>> {
        let mut c = self.pool.acquire().await?;
        // One with no harness is there only for the events that came before it.
        let Some(s) = sqlx::query(
            "SELECT s.n, s.node_id, d.name, s.cwd, s.told_ms, s.agents_gone_ms,
                    s.ended_ms IS NOT NULL AND s.harness <> '' AS over
             FROM sessions s JOIN nodes d ON d.id = s.node_id WHERE s.id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?
        else {
            return Ok(None);
        };
        let n: i64 = s.get("n");
        let last: Option<(String, i64, i64, Option<i64>)> = sqlx::query_as(
            "SELECT id, started, started_ms, ended FROM turns WHERE session = ?1 ORDER BY started DESC LIMIT 1",
        )
        .bind(n)
        .fetch_optional(&mut *c)
        .await?;
        let Some((turn, started, started_ms, ended)) = last else { return Ok(None) };
        let mut story = Story {
            node_id: s.get("node_id"),
            node: s.get("name"),
            cwd: s.get("cwd"),
            told_ms: s.get("told_ms"),
            ..Default::default()
        };
        let Some(ended) = ended else { return Ok(Some(story)) };
        // Where it began is not known of one that was heard of at its end.
        let began_ms = if started == ended { 0 } else { started_ms };
        let (ended_ms, body): (i64, Vec<u8>) = sqlx::query_as("SELECT time_ms, body FROM events WHERE id = ?1")
            .bind(n << 32 | ended)
            .fetch_one(&mut *c)
            .await?;
        let said = Event::decode(body.as_slice())?.facts.into_iter().find_map(|f| match f.body {
            Some(Body::Turn(Turn { id, ended: Some(e) })) if id == turn => Some(e),
            _ => None,
        });
        let Ended { error, .. } = said.clone().unwrap_or_default();
        story.end = Some((said.map_or(Reason::Ended, |e| e.reason()), ended_ms));
        story.error = error;
        story.gone = s.get::<bool, _>("over") || s.get::<i64, _>("agents_gone_ms") >= ended_ms;

        let before_ms: i64 = sqlx::query_scalar(
            "SELECT coalesce(max(e.time_ms), 0) FROM turns t JOIN events e ON e.id = ?1 << 32 | t.ended
             WHERE t.session = ?1 AND t.started < ?2",
        )
        .bind(n)
        .bind(started)
        .fetch_one(&mut *c)
        .await?;
        let (asked_ms, told_by_agent_ms): (i64, i64) = sqlx::query_as(
            "SELECT coalesce(max(iif(peer < 2, time_ms, 0)), 0), coalesce(max(iif(peer = 2, time_ms, 0)), 0)
             FROM session_prompts WHERE session_id = ?1 AND time_ms <= ?2",
        )
        .bind(id)
        .bind(ended_ms)
        .fetch_one(&mut *c)
        .await?;
        let agents = kept(&mut c, n).await?.whole(&mut c, n, None, now_ms).await?;
        // What an agent came to by itself: one that its session took with it began nothing.
        let ends = || agents.iter().filter(|a| !at_work(a) && a.state() != AgentState::Lost).map(|a| a.since_ms);
        let since_ms = before_ms - TOGETHER_MS;
        let asked = asked_ms > 0 && (asked_ms >= before_ms || asked_ms >= began_ms - TOGETHER_MS);
        story.by_agent = !asked
            && asked_ms > 0
            && (told_by_agent_ms >= since_ms || ends().any(|at| (since_ms..=ended_ms).contains(&at)));
        story.cause_ms = if asked || story.by_agent { asked_ms } else { began_ms.max(1) };
        story.at_work = agents.iter().any(|a| is_waited_for(a));
        let silent = agents.iter().filter(|a| at_work(a) && !is_waited_for(a)).map(|a| a.silent_ms);
        story.left_ms = ends().chain(silent).filter(|at| *at > ended_ms).max().unwrap_or(0);
        Ok(Some(story))
    }

    /// Takes it on to tell of what was asked at `cause_ms`; whether nobody did before.
    pub async fn claim_told(&self, id: &str, cause_ms: i64) -> Result<bool> {
        let done = sqlx::query("UPDATE sessions SET told_ms = ?2 WHERE id = ?1 AND told_ms < ?2")
            .bind(id)
            .bind(cause_ms)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// The sessions that run and have agents at work, each with its node.
    pub async fn with_agents_at_work(&self) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT DISTINCT s.node_id, s.id FROM sessions s JOIN agents a ON a.session = s.n
             WHERE s.ended_ms IS NULL AND a.end_ms < max(a.active_ms, a.waiting_ms)",
        )
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    /// A turn of ten minutes, asked for at its start, over a while ago with nobody at work.
    fn done() -> Story {
        Story { end: Some((Reason::Done, 11 * MINUTE)), cause_ms: MINUTE, ..Default::default() }
    }

    /// The table of ADR-0104, row by row.
    #[test]
    fn a_person_is_told_once_when_nothing_works_on_what_they_asked() {
        use Verdict::*;
        let now = 20 * MINUTE;
        let error = Some((Reason::Error, 11 * MINUTE));
        let rows = [
            ("a turn runs", Story { end: None, ..done() }, Nothing),
            ("the session ended or was killed since", Story { gone: true, at_work: true, ..done() }, Nothing),
            ("a person stopped it", Story { end: Some((Reason::Interrupted, 11 * MINUTE)), ..done() }, Nothing),
            ("it was killed", Story { end: Some((Reason::Killed, 11 * MINUTE)), ..done() }, Nothing),
            ("an agent works", Story { at_work: true, ..done() }, Later),
            ("an agent works, and the turn failed", Story { end: error, at_work: true, ..done() }, Later),
            ("told of it already", Story { told_ms: MINUTE, ..done() }, Nothing),
            ("told of what was asked before", Story { told_ms: MINUTE - 1, ..done() }, Finished),
            ("the last agent is only just done", Story { left_ms: now - 5_000, ..done() }, Later),
            ("the last agent was done and no turn came", Story { left_ms: now - GRACE_MS, ..done() }, Finished),
            ("it was short", Story { cause_ms: 11 * MINUTE - 59_000, ..done() }, Nothing),
            (
                "it was short, and its agent worked for long",
                Story { cause_ms: 11 * MINUTE - 1, left_ms: 15 * MINUTE, ..done() },
                Finished,
            ),
            ("done", done(), Finished),
            ("it failed", Story { end: error, ..done() }, Nothing),
            ("it failed after its agents", Story { end: error, by_agent: true, ..done() }, Failed),
            ("it failed, and its agents were done later", Story { end: error, left_ms: 15 * MINUTE, ..done() }, Failed),
        ];
        for (what, story, wanted) in rows {
            assert_eq!(story.verdict(now, MINUTE), wanted, "{what}");
        }
    }
}
