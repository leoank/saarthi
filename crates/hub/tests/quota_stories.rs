//! Whatever is asked for at once, given up, moved to another account or cut by a restart of the hub: a quota (ADR-0111)
//! has used what its answers said, no more and no less; what goes over it is less than one answer; and nobody waits or
//! is refused who is under none. Stories are made at random, and what each quota must have used is worked out here from
//! what truly happened. `STORIES=2000 cargo test -p saarthi-hub --test quota_stories` lives through as many, `SEED=` one
//! again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_hub::db::Db;
use saarthi_hub::quotas::{Ask, Period, Quota, Quotas, Whom};
use saarthi_proto::event::v1::Session;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % sides
    }
}

/// The most that one answer may take, its size counted as the hub does before it knows better.
const ONE: u64 = 130;

/// What truly was said by each answer that went: its account, its session, and its fresh tokens so far.
type Truth = Arc<Mutex<Vec<(String, String, u64)>>>;

const SESSIONS: [(&str, &str); 4] = [("a1", "a"), ("a2", "a"), ("b1", "b"), ("free", "")];

struct Lived {
    db: Db,
    record: sqlx::SqlitePool,
    q: Arc<Quotas>,
    truth: Truth,
    labels: HashMap<&'static str, &'static str>,
    /// The quota of each project on `work`, and whether it may be of less than was used: a label that is moved into it
    /// brings its use with it.
    limits: HashMap<&'static str, (u64, bool)>,
}

fn quota(of: &str, most: u64) -> Quota {
    Quota {
        id: format!("q_{of}"),
        account: "work".into(),
        whom: Whom::Label("project".into(), Some(of.into())),
        period: Period::Month,
        most: most as f64,
        zone: "UTC".into(),
        warns: false,
        set_by: "c".into(),
        set_ms: 1,
    }
}

/// One answer from its request to its end, or to where it is given up.
async fn answer(q: Arc<Quotas>, truth: Truth, account: &'static str, session: &'static str, seed: u64) -> &'static str {
    let mut dice = Dice(seed | 1);
    let (input, output, body) = (dice.roll(30), dice.roll(91), vec![b'x'; 30]);
    let asked = q.enter(Ask { account, session, body: &body, most: 90 }, |_| ()).await.unwrap();
    let Ok(passing) = asked else { return "refused" };
    // No quota there, so nothing is read of it.
    let Some(mut p) = passing else { return "unread" };
    let mut nap = async || tokio::time::sleep(Duration::from_micros(dice.roll(3000))).await;
    let of = |header: &str| if header == "content-type" { "text/event-stream".to_string() } else { String::new() };
    p.head(true, of, None).await;
    nap().await;
    let at = {
        let mut all = truth.lock().unwrap();
        all.push((account.into(), session.into(), 0));
        all.len() - 1
    };
    let said = |event: serde_json::Value| format!("data: {event}\n\n").into_bytes();
    let usage = serde_json::json!({"input_tokens": input, "cache_read_input_tokens": 7000, "output_tokens": 0});
    let begins = said(serde_json::json!({"type": "message_start", "message": {"model": "m", "usage": usage}}));
    // It counts from the moment that it is said, and that is within the call.
    truth.lock().unwrap()[at].2 = input;
    p.piece(&begins).await;
    nap().await;
    truth.lock().unwrap()[at].2 = input + output;
    p.piece(&said(serde_json::json!({"type": "message_delta", "usage": {"output_tokens": output}}))).await;
    "went"
}

impl Lived {
    async fn new(dir: &std::path::Path, dice: &mut Dice) -> Self {
        let db = Db::open(&dir.join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0", 1).await.unwrap();
        for (id, of) in SESSIONS {
            let labels = if of.is_empty() { Default::default() } else { [("project".into(), of.into())].into() };
            db.record_launch(&node, id, "client:c", &labels, &Default::default(), &Default::default()).await.unwrap();
            let s = Session { id: id.into(), harness: "h".into(), started_ms: 1, ..Default::default() };
            db.store_session(&node, &s).await.unwrap();
        }
        let q =
            Quotas::load(db.clone(), saarthi_hub::live::Live::new(), Arc::new(|_, _| "owner".into())).await.unwrap();
        let record = sqlx::SqlitePool::connect(&dir.join("hub.db").to_string_lossy()).await.unwrap();
        let mut this =
            Self { record, db, q, truth: Default::default(), labels: SESSIONS.into(), limits: Default::default() };
        this.set("a", 200 + dice.roll(800)).await;
        this
    }

    async fn set(&mut self, of: &'static str, most: u64) {
        self.q.set(&quota(of, most)).await.unwrap();
        // One may be set of less than was used by then.
        let moved = self.limits.get(of).is_some_and(|l| l.1) || self.truly(of) >= most;
        self.limits.insert(of, (most, moved));
    }

    /// What was given up is written down beside what goes on, and soon.
    async fn is_written(&self) {
        let work =
            |all: &[(String, String, u64)]| all.iter().filter(|(a, ..)| a == "work").map(|(.., n)| n).sum::<u64>();
        let truly = work(&self.truth.lock().unwrap());
        let mut written = 0;
        for _ in 0..500 {
            written = sqlx::query_scalar::<_, i64>("SELECT coalesce(sum(input + output + cache_write), 0) FROM spent")
                .fetch_one(&self.record)
                .await
                .unwrap() as u64;
            if written == truly {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{written} written of {truly}");
    }

    /// What the answers of a project on `work` truly said.
    fn truly(&self, of: &str) -> u64 {
        let all = self.truth.lock().unwrap();
        all.iter().filter(|(account, s, _)| account == "work" && self.labels[s.as_str()] == of).map(|(.., n)| n).sum()
    }

    /// Every quota has used what its answers truly said.
    async fn holds(&self, story: &str) {
        let stands = self.q.stand(saarthi_hub::node_service::now_ms()).await.unwrap();
        assert_eq!(stands.len(), self.limits.len(), "{story}");
        for s in stands {
            let of = s.quota.id.strip_prefix("q_").unwrap();
            let truly = self.truly(of);
            assert_eq!(s.used, truly as f64, "what {of} used; {story}");
            let (most, moved) = self.limits[of];
            assert!(moved || truly < most + ONE, "{of} used {truly} of {most}; {story}");
        }
    }
}

async fn story(seed: u64) -> (u32, u32) {
    let (dir, mut dice) = (tempfile::tempdir().unwrap(), Dice(seed));
    let mut lived = Lived::new(dir.path(), &mut dice).await;
    let (mut went, mut refused) = (0, 0);
    for round in 0..6 {
        let mut crowd = tokio::task::JoinSet::new();
        for _ in 0..1 + dice.roll(14) {
            let session = SESSIONS[dice.roll(4) as usize].0;
            // A session is now on this account and now on the other.
            let account = if dice.roll(5) == 0 { "home" } else { "work" };
            let (q, truth, own) = (lived.q.clone(), lived.truth.clone(), dice.roll(u64::MAX >> 21));
            let limited = account == "work" && lived.limits.contains_key(lived.labels[session]);
            crowd.spawn(async move {
                let came = answer(q, truth, account, session, own);
                match limited {
                    true => came.await,
                    // Nobody holds it up, whatever the others do.
                    false => {
                        let how =
                            tokio::time::timeout(Duration::from_secs(20), came).await.expect("it is under no quota");
                        assert_ne!(how, "refused", "it is under no quota");
                        "free"
                    }
                }
            });
        }
        let ends = dice.roll(4);
        if ends == 0 {
            // The hub is stopped in the middle, and all that it was at with it.
            tokio::time::sleep(Duration::from_micros(dice.roll(8000))).await;
            crowd.shutdown().await;
        }
        while let Some(how) = crowd.join_next().await {
            match how.unwrap() {
                "went" => went += 1,
                "refused" => refused += 1,
                _ => {}
            }
        }
        lived.is_written().await;
        let at = format!("SEED={seed}, round {round}");
        lived.holds(&at).await;
        if ends < 2 {
            lived.q = Quotas::load(lived.db.clone(), saarthi_hub::live::Live::new(), Arc::new(|_, _| "owner".into()))
                .await
                .unwrap();
            lived.holds(&format!("{at}, by the next hub")).await;
        }
        match dice.roll(8) {
            0 => {
                let more = lived.limits["a"].0 + dice.roll(400);
                lived.set("a", more).await;
            }
            1 if !lived.limits.contains_key("b") => lived.set("b", 100 + dice.roll(500)).await,
            2 => {
                let to = if lived.labels["a2"] == "a" { "b" } else { "a" };
                lived
                    .db
                    .set_labels(&["a2"], &[("project".into(), to.into())].into(), &[], &Default::default(), true)
                    .await
                    .unwrap();
                lived.labels.insert("a2", to);
                if let Some(limit) = lived.limits.get_mut(to) {
                    limit.1 = true;
                }
            }
            _ => {}
        }
        // On an account with a quota all is counted, so one that is set later finds it.
        lived.holds(&format!("{at}, after a change")).await;
    }
    (went, refused)
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_gets_past_a_quota_and_nobody_without_one_is_held_up() {
    if let Ok(seed) = std::env::var("SEED") {
        println!("{:?}", story(seed.parse().unwrap()).await);
        return;
    }
    let stories: u64 = std::env::var("STORIES").map_or(40, |n| n.parse().unwrap());
    let new = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let (mut all, mut went, mut refused) = (tokio::task::JoinSet::new(), 0, 0);
    // Half of them are the same each time.
    for n in 0..stories {
        if all.len() == 8 {
            let (w, r) = all.join_next().await.unwrap().unwrap();
            (went, refused) = (went + w, refused + r);
        }
        all.spawn(story(if n % 2 == 0 { 0x5eed_0000 + n } else { new + n }));
    }
    for (w, r) in all.join_all().await {
        (went, refused) = (went + w, refused + r);
    }
    println!("{went} answers went, {refused} were refused");
    assert!(went > stories as u32 && refused > stories as u32 / 2, "the stories come to the end of their quotas");
}
