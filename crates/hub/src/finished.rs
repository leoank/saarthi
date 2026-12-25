//! When a person is told that what they asked for is done (ADR-0104): once for each thing asked, when neither
//! Claude nor an agent of it works on it any more. A session's account of that is kept on its row and moved on
//! with each event as it is stored, in their order, so that it is the same whether they come one by one or after
//! an outage, and a hub that starts anew goes on with it. What only time changes is looked at every few seconds.

use anyhow::Result;
use saarthi_proto::event::v2::Reason;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::db::{Db, LATE_MS};

/// How long after its last agent was done a session is given to go on by itself: its notification begins a turn.
pub const GRACE_MS: i64 = 10_000;

/// What a session works on that somebody waits for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    /// When the earliest thing was asked, or began by itself, that nobody was told the end of; 0 for none.
    since_ms: i64,
    turn: Option<Turn>,
    /// How the last turn ended, while it is not settled what that came to.
    ended: Option<End>,
    /// What is to be told, oldest first: more than one only when the hub hears late.
    due: Vec<Due>,
    /// The error that fails its turns, which was told of or is to be, until something works again.
    failing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Turn {
    began_ms: i64,
    /// What began it is not read yet.
    opening: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct End {
    reason: i32,
    at_ms: i64,
    error: String,
}

/// Something asked that is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Due {
    pub over_ms: i64,
    pub took_ms: i64,
    /// It came to an end in an error, with the API's words.
    pub failed: Option<String>,
}

/// What an error is told from another by: its words, without the name of the request that failed.
fn cause(error: &str) -> String {
    error.split_whitespace().filter(|w| !w.contains("req_")).collect::<Vec<_>>().join(" ")
}

/// The most that is kept to be told of: only the last is.
const DUE_KEPT: usize = 20;

impl Work {
    pub fn read(kept: &str) -> Self {
        serde_json::from_str(kept).unwrap_or_default()
    }

    /// As it is kept; nothing when there is nothing.
    pub fn kept(&self) -> String {
        if *self == Self::default() { String::new() } else { serde_json::to_string(self).expect("plain data") }
    }

    /// Whether time alone may bring something to tell.
    pub fn waits(&self) -> bool {
        self.ended.is_some() || !self.due.is_empty()
    }

    fn asked(&mut self, at_ms: i64) {
        if self.since_ms == 0 || at_ms < self.since_ms {
            self.since_ms = at_ms.max(1);
        }
    }

    /// A turn began. What is waited for goes on in it, however long that is.
    pub fn begins(&mut self, at_ms: i64) {
        self.turn = Some(Turn { began_ms: at_ms, opening: true });
        self.ended = None;
    }

    /// The first words of the turn were read: an agent's, so that it is of what that worked on; or else a
    /// person's, another session's or none, as after a shell's end, and it is a thing of its own.
    pub fn opens(&mut self, by_agent: bool) {
        let Some(turn) = self.turn.as_mut().filter(|t| t.opening) else { return };
        turn.opening = false;
        let began_ms = turn.began_ms;
        if !by_agent {
            self.asked(began_ms);
        }
    }

    /// An agent started: in the turn, if not before it.
    pub fn starts(&mut self, at_ms: i64) {
        if self.turn.as_ref().is_some_and(|t| at_ms > t.began_ms) {
            self.opens(false);
        }
    }

    /// Somebody asked for something during a turn, which that is part of from then on.
    pub fn joins(&mut self, at_ms: i64) {
        if self.turn.is_some() && self.since_ms == 0 {
            self.asked(at_ms);
        }
    }

    /// The turn ended, with an agent still at work or not. `began_ms` is when it began, for one whose beginning is
    /// not in this account; 0 when nobody knows.
    pub fn ends(&mut self, reason: Reason, at_ms: i64, error: &str, began_ms: i64, at_work: bool) {
        if self.turn.is_none() {
            self.begins(began_ms);
        }
        self.opens(false);
        self.turn = None;
        let end = End { reason: reason.into(), at_ms, error: error.into() };
        if at_work {
            self.ended = Some(end);
        } else {
            self.settle(end, at_ms);
        }
    }

    /// Time passed, up to `now_ms`: `at_work` when an agent is heard of as it works, `left_ms` when the last of
    /// them was done or fell silent.
    pub fn passes(&mut self, now_ms: i64, at_work: bool, left_ms: i64) {
        if self.turn.is_some() || at_work || now_ms < left_ms + GRACE_MS {
            return;
        }
        if let Some(end) = self.ended.take() {
            let until_ms = left_ms.max(end.at_ms).min(now_ms);
            self.settle(end, until_ms);
        }
    }

    /// The session ended, or was killed: that is told of by itself. An error that nobody was told of by then is new
    /// when it comes again.
    pub fn is_gone(&mut self) {
        let told = self.due.iter().all(|d| d.failed.is_none());
        *self = Self { failing: self.failing.take().filter(|_| told), ..Self::default() };
    }

    /// Nobody works on it any more. It is settled, whether there is something to tell or not.
    fn settle(&mut self, end: End, until_ms: i64) {
        let failed = match Reason::try_from(end.reason).unwrap_or_default() {
            Reason::Done => {
                self.failing = None;
                Some(None)
            }
            Reason::Error if self.since_ms > 0 && self.failing.as_deref() != Some(&*cause(&end.error)) => {
                self.failing = Some(cause(&end.error));
                Some(Some(end.error))
            }
            _ => None,
        };
        if let Some(failed) = failed.filter(|_| self.since_ms > 0) {
            self.due.push(Due { over_ms: until_ms, took_ms: until_ms - self.since_ms, failed });
            self.due.drain(..self.due.len().saturating_sub(DUE_KEPT));
        }
        (self.since_ms, self.ended) = (0, None);
    }

    /// Takes what is to be told, those that took `long_ms` or more and those that failed, which nobody expects: the
    /// last, as one word is enough for what was heard of at once.
    fn take_due(&mut self, long_ms: i64) -> Option<Due> {
        std::mem::take(&mut self.due).into_iter().rfind(|d| d.took_ms >= long_ms || d.failed.is_some())
    }
}

/// A session of which something is to be told.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub node_id: String,
    pub node: String,
    pub cwd: String,
    pub due: Due,
}

pub(crate) async fn read(c: &mut SqliteConnection, n: i64) -> Result<Work> {
    let kept: String = sqlx::query_scalar("SELECT work FROM sessions WHERE n = ?1").bind(n).fetch_one(c).await?;
    Ok(Work::read(&kept))
}

pub(crate) async fn write(c: &mut SqliteConnection, n: i64, work: &Work) -> Result<()> {
    sqlx::query("UPDATE sessions SET work = ?2, waits = ?3 WHERE n = ?1")
        .bind(n)
        .bind(work.kept())
        .bind(work.waits())
        .execute(c)
        .await?;
    Ok(())
}

impl Db {
    /// Lets the time up to `now_ms` pass for a session, and takes what is to be told of it, if that failed or took
    /// `long_ms` or more. Whoever is given it is the only one.
    pub async fn finished(&self, id: &str, now_ms: i64, long_ms: i64) -> Result<Option<Told>> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let row: Option<(i64, String, String, String, bool)> = sqlx::query_as(
            "SELECT s.n, s.node_id, d.name, s.cwd, s.ended_ms IS NOT NULL AND s.harness <> ''
             FROM sessions s JOIN nodes d ON d.id = s.node_id WHERE s.id = ?1 AND s.waits",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((n, node_id, node, cwd, over)) = row else { return Ok(None) };
        let mut work = read(&mut tx, n).await?;
        if over {
            work.is_gone();
        }
        // What the hub cannot hear of may go on. And when it hears again there is more on its way: a notification, or
        // more of what was over long ago, of which one word is enough. That is given a moment too.
        let hears_ms = self.hears_since(&node_id);
        let more = hears_ms.is_some_and(|since| now_ms < since + GRACE_MS);
        if hears_ms.is_some() && !more {
            let (at_work, left_ms) = crate::agents::kept(&mut tx, n, hears_ms).await?.left(now_ms);
            work.passes(now_ms, at_work, left_ms);
        }
        let late = work.due.iter().all(|d| now_ms - d.over_ms > LATE_MS);
        let due = if more && late { None } else { work.take_due(long_ms) };
        write(&mut tx, n, &work).await?;
        tx.commit().await?;
        Ok(due.map(|due| Told { node_id, node, cwd, due }))
    }

    /// The sessions of which time alone may bring something to tell.
    pub async fn waiting(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM sessions WHERE waits").fetch_all(&self.pool).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    /// What is told of a story, after it and ten minutes more: how long each took, in minutes, and how it ended.
    fn told(story: impl FnOnce(&mut Work)) -> Vec<(i64, bool)> {
        let mut w = Work::default();
        story(&mut w);
        w.due
            .iter()
            .filter(|d| d.took_ms >= MINUTE || d.failed.is_some())
            .map(|d| (d.took_ms / MINUTE, d.failed.is_some()))
            .collect()
    }

    fn turn(w: &mut Work, from: i64, to: i64, by_agent: bool, reason: Reason, at_work: bool) {
        w.begins(from * MINUTE);
        w.opens(by_agent);
        w.ends(reason, to * MINUTE, "limit", 0, at_work);
    }

    /// The table of ADR-0104, row by row.
    #[test]
    fn what_was_asked_is_told_of_once_when_nothing_works_on_it() {
        use Reason::*;
        assert_eq!(told(|w| turn(w, 0, 5, false, Done, false)), [(4, false)], "done"); // from 1 ms on
        assert_eq!(told(|w| w.begins(1)), [], "a turn runs");
        assert_eq!(
            told(|w| {
                turn(w, 1, 5, false, Done, true);
                w.is_gone();
                w.passes(60 * MINUTE, false, 0);
            }),
            [],
            "the session ended or was killed"
        );
        for reason in [Interrupted, Killed, Ended] {
            assert_eq!(told(|w| turn(w, 1, 5, false, reason, false)), [], "{reason:?}");
        }
        assert_eq!(told(|w| turn(w, 1, 5, false, Error, false)), [(4, true)], "it failed by itself");
        assert_eq!(told(|w| turn(w, 1, 1, false, Error, false)), [(0, true)], "and at once");
        assert_eq!(told(|w| turn(w, 1, 1, true, Error, false)), [], "it was of what was told of");
        let agents = |end: Reason| {
            told(|w| {
                turn(w, 1, 2, false, Done, true);
                w.passes(20 * MINUTE, true, 0);
                turn(w, 30, 31, true, end, false);
                w.passes(60 * MINUTE, false, 0);
            })
        };
        assert_eq!(agents(Done), [(30, false)], "an agent works, reports, and the turn of that ends");
        assert_eq!(agents(Error), [(30, true)], "it failed after its agents");
        assert_eq!(agents(Interrupted), [], "a person stopped it after its agents");
        assert_eq!(
            told(|w| {
                turn(w, 1, 5, false, Done, false);
                turn(w, 5, 6, true, Done, false);
            }),
            [(4, false)],
            "an agent's report comes when it was told of"
        );
        assert_eq!(
            told(|w| {
                turn(w, 1, 5, false, Done, false);
                turn(w, 20, 25, false, Done, false);
                turn(w, 30, 30, false, Done, false);
                turn(w, 40, 45, false, Done, false);
            }),
            [(4, false), (5, false), (5, false)],
            "each prompt, each shell's end; a short one is settled"
        );
        assert_eq!(
            told(|w| {
                turn(w, 1, 2, false, Done, true);
                turn(w, 30, 30, false, Done, true);
                turn(w, 31, 31, true, Done, false);
            }),
            [(30, false)],
            "a word shortly before the end: from the earliest that is not settled"
        );
        assert_eq!(
            told(|w| {
                turn(w, 1, 5, false, Done, false);
                w.begins(6 * MINUTE);
                w.opens(true);
                w.joins(7 * MINUTE);
                w.ends(Done, 12 * MINUTE, "", 0, false);
            }),
            [(4, false), (5, false)],
            "a prompt joins a turn of what was told of"
        );
        assert_eq!(
            told(|w| {
                turn(w, 1, 2, false, Done, true);
                w.passes(9 * MINUTE + GRACE_MS - 1, false, 9 * MINUTE);
                assert_eq!(w.due, [], "the last agent is only just done");
                w.passes(9 * MINUTE + GRACE_MS, false, 9 * MINUTE);
                w.passes(20 * MINUTE, false, 9 * MINUTE);
            }),
            [(8, false)],
            "the last agent was done and no turn came"
        );
        assert_eq!(told(|w| w.ends(Done, 9 * MINUTE, "", 0, false)), [(8, false)], "nobody heard it begin");
        assert_eq!(told(|w| w.joins(5)), [], "a line of before, with no turn");
    }

    #[test]
    fn one_error_is_told_of_once_until_something_works_again() {
        use Reason::*;
        let ends = |w: &mut Work, at: i64, reason, error: &str| {
            w.begins(at * MINUTE);
            w.opens(false);
            w.ends(reason, at * MINUTE + 1_000, error, 0, false);
            w.take_due(MINUTE).and_then(|d| d.failed)
        };
        let mut w = Work::default();
        assert_eq!(ends(&mut w, 1, Error, "limit").as_deref(), Some("limit"));
        assert_eq!(ends(&mut w, 2, Error, "limit"), None);
        assert_eq!(ends(&mut w, 3, Interrupted, ""), None, "a person's own");
        assert_eq!(ends(&mut w, 4, Error, "limit"), None);
        w.is_gone();
        assert_eq!(ends(&mut w, 5, Error, "limit"), None, "gone on with, it is the same");
        assert!(ends(&mut w, 6, Error, "overloaded (req_1)").is_some(), "another");
        assert_eq!(ends(&mut w, 7, Error, "overloaded (req_2)"), None);
        assert_eq!(ends(&mut w, 8, Done, ""), None, "a short one, and it worked");
        assert!(ends(&mut w, 9, Error, "overloaded (req_3)").is_some());
        // It ended before anybody was told.
        w = Work::default();
        turn(&mut w, 1, 1, false, Error, false);
        w.is_gone();
        assert_eq!(ends(&mut w, 2, Error, "limit").as_deref(), Some("limit"));
    }

    #[test]
    fn what_was_heard_of_at_once_is_told_in_one_word_and_the_account_is_kept_as_it_is() {
        let mut w = Work::default();
        turn(&mut w, 1, 5, false, Reason::Done, false);
        turn(&mut w, 6, 9, false, Reason::Done, false);
        turn(&mut w, 10, 10, false, Reason::Done, false);
        turn(&mut w, 11, 12, false, Reason::Done, true);
        assert!(w.waits());
        assert_eq!(Work::read(&w.kept()), w);
        assert_eq!(w.take_due(MINUTE), Some(Due { over_ms: 9 * MINUTE, took_ms: 3 * MINUTE, failed: None }));
        assert_eq!(w.take_due(MINUTE), None);
        assert!(w.waits(), "for its agents");
        w.is_gone();
        assert_eq!((w.kept().as_str(), Work::read("")), ("", w));
    }
}
