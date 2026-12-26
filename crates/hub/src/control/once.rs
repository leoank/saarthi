//! What is done once, however often a client asks for it (ADR-0103): a start, a resume or a prompt that it asked
//! for under an id of its own. Its hanging up stops nothing; asked again within the day, it waits on for the same
//! or is told what came of it. After a restart of the hub the node is asked again by the same command, which it
//! knows if it has done it.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use saarthi_proto::asked::command_id;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Cursor, Unsure};
use saarthi_proto::failure::{fail, pack, unpack, why};
use saarthi_proto::node::v2::CommandResult;
use saarthi_proto::prost::Message;
use sqlx::Row;
use tokio::sync::{Mutex, watch};
use tonic::Status;

use super::internal;
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// By what ids a call is carried out.
#[derive(Clone, Debug)]
pub(crate) struct Attempt {
    pub command: String,
    /// The one it makes, if it makes one and its node has not made one for it already.
    pub session: String,
    /// Its node may have been asked for it already.
    pub again: bool,
    /// Where the session stood before that, if it was asked.
    place: Option<Cursor>,
    key: Key,
    /// It may have been done, or was: only its node can say that it was not.
    done: Arc<AtomicBool>,
}

impl Attempt {
    pub fn new() -> Self {
        let command = uuid::Uuid::new_v4().simple().to_string();
        Self::by(command, crate::db::new_session_id(), Default::default())
    }

    fn by(command: String, session: String, key: Key) -> Self {
        Self { command, session, again: false, place: None, key, done: Default::default() }
    }

    /// The fork that is made instead.
    pub fn forked(&self) -> Self {
        Self { command: format!("{}-fork", self.command), ..self.clone() }
    }

    /// Takes in what its node said to it, or why that did not.
    pub fn heard(&self, answer: &Result<CommandResult, Status>) {
        let done = match answer {
            // What cannot be gone on with is forked, by a command of its own.
            Ok(r) if !r.fork_in.is_empty() => return,
            Ok(r) => r.ok || matches!(r.failure.as_ref().and_then(|f| f.why.as_ref()), Some(Why::Unsure(_))),
            Err(e) if matches!(why(e), Some(Why::Unsure(_))) => true,
            // It was not asked.
            Err(_) => return,
        };
        self.done.store(done, Ordering::Relaxed);
    }

    pub fn may_be_done(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }
}

/// Why it failed, for a call that may have been done all the same.
fn unsure(e: Status) -> Status {
    match why(&e) {
        Some(Why::Unsure(_)) => e,
        _ => fail(
            format!("it may have been done already, and cannot be asked for now: {}", e.message()),
            Why::Unsure(Unsure {}),
        ),
    }
}

/// The answer, encoded.
type Answer = Result<Vec<u8>, Status>;

/// A client and its request.
type Key = (String, String);

/// One that is under way: the session it is about, what was asked, and its answer when it comes.
type UnderWay = (String, Hash, watch::Receiver<Option<Answer>>);

/// What was asked, to tell another thing under the same id.
pub(crate) type Hash = [u8; 32];

pub(super) fn another(request: &str) -> Status {
    Status::invalid_argument(format!(
        "something else was asked for by the request id {request:?} within the last day, so nothing was done: give this one an \
         id of its own"
    ))
}

#[derive(Default)]
pub struct Once(Mutex<HashMap<Key, UnderWay>>);

/// What a call came to in its time.
pub(crate) enum Came<T> {
    To(T),
    /// The machine is still at it, for the session of this id.
    Not(String),
}

impl Hub {
    /// Where a session stood before it was asked for this: `now`, written down before its node is asked, or as it was
    /// then, when it is asked for again. By now it may be past what is waited for.
    pub(crate) async fn place(&self, by: &Attempt, now: Cursor) -> Result<Cursor, Status> {
        if let Some(place) = &by.place {
            return Ok(place.clone());
        }
        sqlx::query("UPDATE asked SET cursor = ?3 WHERE client = ?1 AND request = ?2")
            .bind(&by.key.0)
            .bind(&by.key.1)
            .bind(now.encode_to_vec())
            .execute(&self.db.pool)
            .await
            .map_err(|e| internal(e.into()))?;
        Ok(now)
    }

    /// Does `act`, or what it came to when `client` asked for it before by the same `request` of this kind of `call`,
    /// which is empty for one that is not asked for again. `what` was asked has to be the same. Waits for it for `within`.
    pub(crate) async fn once<T, F>(
        &self,
        client: &Who,
        call: &str,
        request: &str,
        what: Hash,
        within: Duration,
        act: impl FnOnce(Attempt) -> F,
    ) -> Result<Came<T>, Status>
    where
        T: Message + Default,
        F: Future<Output = Result<T, Status>> + Send + 'static,
    {
        let key = (client.to_string(), if request.is_empty() { String::new() } else { format!("{call} {request}") });
        let (session, mut answer) = {
            let mut under_way = self.once.0.lock().await;
            if let Some(it) = under_way.get(&key).filter(|_| !key.1.is_empty()) {
                let (session, asked, answer) = it.clone();
                if asked != what {
                    return Err(another(request));
                }
                (session, answer)
            } else {
                let mut before = self.db.asked(&key).await.map_err(internal)?;
                if before.is_some() && self.db.is_another(&key, &what).await.map_err(internal)? {
                    if !matches!(before, Some((_, Some(Err(_))))) {
                        return Err(another(request));
                    }
                    // Nothing came of that one.
                    self.db.forget_asked(&key).await.map_err(internal)?;
                    before = None;
                }
                let attempt = match before {
                    Some((_, Some(answer))) => {
                        // A refusal is told once: nothing was done, and asked again it may be.
                        if answer.is_err() {
                            self.db.forget_asked(&key).await.map_err(internal)?;
                        }
                        return came(&answer);
                    }
                    Some((attempt, None)) => attempt,
                    None if request.is_empty() => Attempt::new(),
                    // The same as a node makes that is asked itself.
                    None => {
                        let command = command_id(&client.launcher(), call, request);
                        Attempt::by(command, crate::db::new_session_id(), key.clone())
                    }
                };
                if !key.1.is_empty() && !attempt.again {
                    self.db.note_asked(&key, &attempt, &what).await.map_err(internal)?;
                }
                let (tx, rx) = watch::channel(None);
                let session = attempt.session.clone();
                if !key.1.is_empty() {
                    under_way.insert(key.clone(), (session.clone(), what, rx.clone()));
                }
                let (hub, by, doing) = (self.clone(), attempt.clone(), act(attempt));
                tokio::spawn(async move {
                    let answer = doing.await.map(|a| a.encode_to_vec());
                    let answer = answer.map_err(|e| if by.may_be_done() { unsure(e) } else { e });
                    if !key.1.is_empty() {
                        let mut under_way = hub.once.0.lock().await;
                        under_way.remove(&key);
                        // Whoever waits is told now.
                        let told = tx.receiver_count() > 0;
                        if let Err(e) = hub.db.keep_answer(&key, &answer, told).await {
                            tracing::warn!(error = %format!("{e:#}"), "what a call came to is not kept");
                        }
                    }
                    let _ = tx.send(Some(answer));
                });
                (session, rx)
            }
        };
        let done = tokio::time::timeout(within, answer.wait_for(Option::is_some)).await;
        match done {
            Ok(Ok(answer)) => came(answer.as_ref().expect("waited for")),
            Ok(Err(_)) => Err(Status::internal("the call was given up")),
            Err(_) => Ok(Came::Not(session)),
        }
    }
}

fn came<T: Message + Default>(answer: &Answer) -> Result<Came<T>, Status> {
    let answer = answer.as_ref().map_err(Clone::clone)?;
    T::decode(answer.as_slice()).map(Came::To).map_err(|e| internal(e.into()))
}

impl crate::db::Db {
    /// What was asked for by this, and what came of it if that is known.
    async fn asked(&self, (client, request): &Key) -> anyhow::Result<Option<(Attempt, Option<Answer>)>> {
        let row = sqlx::query("SELECT * FROM asked WHERE client = ?1 AND request = ?2")
            .bind(client)
            .bind(request)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| {
            let answer =
                r.get::<Option<Vec<u8>>, _>("answer").map(|a| if r.get("failed") { Err(unpack(&a)) } else { Ok(a) });
            let place = r.get::<Option<Vec<u8>>, _>("cursor").and_then(|c| Cursor::decode(c.as_slice()).ok());
            let first = Attempt::by(r.get("command"), r.get("session_id"), (client.clone(), request.clone()));
            (Attempt { again: true, place, done: Arc::new(AtomicBool::new(true)), ..first }, answer)
        }))
    }

    /// Whether something else was asked for by this; not known of what 0.30 wrote down.
    async fn is_another(&self, (client, request): &Key, what: &Hash) -> anyhow::Result<bool> {
        let was: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT hash FROM asked_hash JOIN asked USING (client, request, asked_ms) WHERE client = ?1 AND request = ?2",
        )
        .bind(client)
        .bind(request)
        .fetch_optional(&self.pool)
        .await?;
        Ok(was.is_some_and(|was| was != what))
    }

    async fn note_asked(&self, (client, request): &Key, a: &Attempt, what: &Hash) -> anyhow::Result<()> {
        let (mut tx, now) = (self.pool.begin().await?, now_ms());
        sqlx::query("INSERT INTO asked (client, request, command, session_id, asked_ms) VALUES (?1, ?2, ?3, ?4, ?5)")
            .bind(client)
            .bind(request)
            .bind(&a.command)
            .bind(&a.session)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT OR REPLACE INTO asked_hash (client, request, asked_ms, hash) VALUES (?1, ?2, ?3, ?4)")
            .bind(client)
            .bind(request)
            .bind(now)
            .bind(&what[..])
            .execute(&mut *tx)
            .await?;
        Ok(tx.commit().await?)
    }

    async fn forget_asked(&self, (client, request): &Key) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in [
            "DELETE FROM asked WHERE client = ?1 AND request = ?2",
            "DELETE FROM asked_hash WHERE client = ?1 AND request = ?2",
        ] {
            sqlx::query(sql).bind(client).bind(request).execute(&mut *tx).await?;
        }
        Ok(tx.commit().await?)
    }

    /// Keeps what a call came to. One that was not done is forgotten, once its client is `told` why, and one that
    /// may have been done stays to be asked for as the same.
    async fn keep_answer(&self, key: &Key, answer: &Answer, told: bool) -> anyhow::Result<()> {
        let (failed, answer) = match answer {
            Ok(answer) => (false, answer.clone()),
            Err(e) => match why(e) {
                Some(Why::Unsure(_)) => return Ok(()),
                Some(Why::Away(_)) => return self.forget_asked(key).await,
                _ if told => return self.forget_asked(key).await,
                _ => (true, pack(e)),
            },
        };
        let (client, request) = key;
        sqlx::query("UPDATE asked SET failed = ?3, answer = ?4 WHERE client = ?1 AND request = ?2")
            .bind(client)
            .bind(request)
            .bind(failed)
            .bind(answer)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use saarthi_proto::control::v2::{Away, Started, Unsure};
    use saarthi_proto::failure::fail;

    use super::*;
    use crate::config::Config;
    use crate::tokens::Tokens;

    async fn hub(dir: &std::path::Path) -> Hub {
        let none = || Tokens::parse("").unwrap();
        Hub::build(Config::new(dir.join("hub.db"), none(), none())).await.unwrap()
    }

    async fn ask(hub: &Hub, id: &str, within: u64, takes: u64, answer: Result<&str, Status>) -> Result<String, Status> {
        ask_for(hub, id, 0, within, takes, answer).await
    }

    async fn ask_for(
        hub: &Hub,
        id: &str,
        what: u8,
        within: u64,
        takes: u64,
        answer: Result<&str, Status>,
    ) -> Result<String, Status> {
        let answer = answer.map(str::to_string);
        let act = |by: Attempt| async move {
            tokio::time::sleep(Duration::from_millis(takes)).await;
            answer.map(|note| Started {
                session: by.session,
                note: format!("{note} {}", by.again),
                ..Default::default()
            })
        };
        match hub
            .once(&Who::client("phone", "owner"), "Start", id, [what; 32], Duration::from_millis(within), act)
            .await?
        {
            Came::To(s) => Ok(s.note),
            Came::Not(session) => Ok(session),
        }
    }

    /// Else it would be told of as done, and nothing was.
    #[tokio::test]
    async fn another_thing_under_the_same_id_is_refused_and_not_answered_as_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let hub_ = hub(dir.path()).await;
        let refused = |r: Result<String, Status>| {
            let e = r.unwrap_err();
            assert_eq!(e.code(), tonic::Code::InvalidArgument);
            assert!(e.message().contains("something else was asked for by the request id"), "{e:?}");
        };
        // While the first is under way, once it is done, and by a hub that was started since.
        assert!(ask_for(&hub_, "a", 1, 10, 300, Ok("made")).await.unwrap().starts_with("s_"));
        refused(ask_for(&hub_, "a", 2, 9000, 0, Ok("another")).await);
        assert_eq!(ask_for(&hub_, "a", 1, 9000, 0, Ok("another")).await.unwrap(), "made false");
        refused(ask_for(&hub_, "a", 2, 9000, 0, Ok("another")).await);
        let new = hub(dir.path()).await;
        refused(ask_for(&new, "a", 2, 9000, 0, Ok("another")).await);
        // One that may have been done is not taken for another either.
        assert!(ask_for(&new, "u", 1, 9000, 0, Err(fail("no answer", Why::Unsure(Unsure {})))).await.is_err());
        refused(ask_for(&new, "u", 2, 9000, 0, Ok("another")).await);
        // Nothing came of the first, though its client was not there to be told: the id is free.
        assert!(ask_for(&new, "r", 1, 10, 100, Err(Status::not_found("no such directory"))).await.is_ok());
        while !new.once.0.lock().await.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(ask_for(&new, "r", 2, 9000, 0, Ok("made")).await.unwrap(), "made false");
        // What 0.30 wrote down has no hash, or an old one that it did not know to delete.
        sqlx::query("UPDATE asked_hash SET asked_ms = asked_ms - 1 WHERE request = 'Start a'")
            .execute(&new.db.pool)
            .await
            .unwrap();
        assert_eq!(ask_for(&new, "a", 2, 9000, 0, Ok("another")).await.unwrap(), "made false");
        new.db.sweep(now_ms() + 25 * 3_600_000).await.unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM asked_hash").fetch_one(&new.db.pool).await.unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn a_slow_start_is_waited_for_again_and_its_refusal_told_once() {
        let dir = tempfile::tempdir().unwrap();
        let hub_ = hub(dir.path()).await;
        let session = ask(&hub_, "a", 10, 300, Ok("made")).await.unwrap();
        assert!(session.starts_with("s_"));
        assert_eq!(ask(&hub_, "a", 9000, 0, Ok("another")).await.unwrap(), "made false");
        assert_eq!(ask(&hub_, "a", 9000, 0, Ok("another")).await.unwrap(), "made false");
        assert!(ask(&hub_, "b", 10, 100, Err(Status::not_found("no such directory"))).await.is_ok());
        assert_eq!(ask(&hub_, "b", 9000, 0, Ok("made")).await.unwrap_err().message(), "no such directory");
        // Once it was told, it is asked for anew: nothing was done.
        assert_eq!(ask(&hub_, "b", 9000, 0, Ok("made")).await.unwrap(), "made false");
        assert!(ask(&hub_, "f", 9000, 0, Err(Status::failed_precondition("at a dialog"))).await.is_err());
        assert_eq!(ask(&hub_, "f", 9000, 0, Ok("made")).await.unwrap(), "made false");
        // Not done for want of its machine, it is done when that is back; what may have been done is asked for as
        // the same.
        let away = fail("away", Why::Away(Away::default()));
        assert!(ask(&hub_, "c", 9000, 0, Err(away)).await.is_err());
        assert_eq!(ask(&hub_, "c", 9000, 0, Ok("made")).await.unwrap(), "made false");
        assert!(ask(&hub_, "d", 9000, 0, Err(fail("no answer", Why::Unsure(Unsure {})))).await.is_err());
        assert_eq!(ask(&hub_, "d", 9000, 0, Ok("made")).await.unwrap(), "made true");
        // One without an id is another each time.
        assert_eq!(ask(&hub_, "", 9000, 0, Ok("made")).await.unwrap(), "made false");
        assert_eq!(ask(&hub_, "", 9000, 0, Ok("again")).await.unwrap(), "again false");
        // By a hub that was started since.
        assert!(ask(&hub_, "e", 10, 60_000, Ok("late")).await.unwrap().starts_with("s_"));
        let new = hub(dir.path()).await;
        assert_eq!(ask(&new, "a", 9000, 0, Ok("another")).await.unwrap(), "made false");
        // Its machine away, or its session over since, that may have been done; not asked for anew.
        for refused in [fail("away", Why::Away(Away::default())), Status::not_found("no such session")] {
            let told = ask(&new, "e", 9000, 0, Err(refused)).await.unwrap_err();
            assert!(matches!(why(&told), Some(Why::Unsure(_))), "{told:?}");
        }
        assert_eq!(ask(&new, "e", 9000, 0, Ok("made")).await.unwrap(), "made true");
        new.db.sweep(now_ms() + 25 * 3_600_000).await.unwrap();
        assert_eq!(ask(&new, "a", 9000, 0, Ok("another")).await.unwrap(), "another false");
    }
}
