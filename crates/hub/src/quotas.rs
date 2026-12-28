//! Quotas on an account (ADR-0111): who may use how much of it, what they have used, and who has room for one more
//! answer. Of an account with a quota every answer is counted, whoever's it is, as the relay passes it on; of any other
//! none is read.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use saarthi_proto::event::v2::AtQuota;
use sqlx::{Row, SqliteConnection};
use tokio::sync::Notify;

use crate::accounts::Windows;
use crate::db::Db;
use crate::live::{Live, News};
use crate::node_service::now_ms;
use crate::spent::{Heard, Reader, Usage, Window};

const FIVE_HOURS_S: i64 = 5 * 3600;
const SEVEN_DAYS_S: i64 = 7 * 24 * 3600;

/// What an answer under way may still take of a window, in points: ten times what one took on average.
const POINTS_HELD: [f64; 2] = [0.5, 0.1];

/// An answer of which nothing came for so long holds no room any more: it may never end.
const LAPSES: Duration = Duration::from_secs(120);

/// How often one that waits looks for itself, as nobody says that another's room has lapsed; and after how long it says
/// that it waits.
const LOOKS: Duration = Duration::from_secs(5);

/// How long the place of a request is kept for the same one again: claude hangs up after three minutes and asks anew at
/// once ([[EXP-20261226-7e2y5h]]).
const PLACE_KEPT: Duration = Duration::from_secs(10);

/// A request waits no longer: at ten minutes claude gives up on the second one too, and blames the network.
const WAITS_MOST: Duration = Duration::from_secs(570);

/// How often the transcripts are asked about the answers that did not say all of themselves, and how old one may be.
const SETTLES: Duration = Duration::from_secs(30);
const SETTLED_MS: i64 = 24 * 3600 * 1000;

/// In `spent.told`, of an answer that the relay heard: a window in its headers is less than it was, and is to be taken so.
const FELL: i64 = 2;

/// How long what was used is of any quota's: a month, and a day.
const KEPT_MS: i64 = 32 * 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq)]
pub enum Whom {
    /// The sessions with this label; without a value those that have none of its key.
    Label(String, Option<String>),
    /// Those that are for a person.
    Person(String),
    /// Those that a client launched, or an app, `app:<id>`, and what those started in turn.
    Client(String),
}

/// Whose a session is, for the count.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spender {
    pub labels: HashMap<String, String>,
    /// Of the labels that its own person changed, who may set none for everybody, what is there without that (ADR-0117).
    pub held: HashMap<String, Option<String>>,
    pub launched_by: String,
    /// Whom it is for.
    pub person: String,
}

impl Whom {
    pub fn counts(&self, s: &Spender) -> bool {
        match self {
            Self::Label(key, value) => s.labels.get(key) == value.as_ref(),
            Self::Person(name) => s.person == *name,
            Self::Client(name) => !name.is_empty() && crate::who::counted(&s.launched_by) == name,
        }
    }

    /// The same where it is not for the session's person to say: nobody takes themselves out of a quota of another's by a label.
    fn counts_still(&self, s: &Spender) -> bool {
        matches!(self, Self::Label(key, value) if s.held.get(key).is_some_and(|was| was == value))
    }
}

/// Over what a quota runs, and with it what it is measured in: points of a window, or fresh tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Period {
    FiveHour,
    SevenDay,
    Day,
    Week,
    Month,
}

impl Period {
    const ALL: [(Self, &'static str); 5] = [
        (Self::FiveHour, "five_hour"),
        (Self::SevenDay, "seven_day"),
        (Self::Day, "day"),
        (Self::Week, "week"),
        (Self::Month, "month"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(p, _)| *p == self).expect("all are named").1
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(p, _)| *p)
    }

    /// Which of an account's windows it is of.
    fn window(self) -> Option<usize> {
        match self {
            Self::FiveHour => Some(0),
            Self::SevenDay => Some(1),
            _ => None,
        }
    }

    /// When the day, week or month of `now_ms` began in a zone, and when the next does.
    fn around(self, now_ms: i64, zone: &TimeZone) -> Result<(i64, i64)> {
        let now = Timestamp::from_millisecond(now_ms)?.to_zoned(zone.clone());
        let (first, span) = match self {
            Self::Week => (now.date().checked_sub(i64::from(now.weekday().to_monday_zero_offset()).days())?, 1.week()),
            Self::Month => (now.date().first_of_month(), 1.month()),
            _ => (now.date(), 1.day()),
        };
        let at = |d: jiff::civil::Date| anyhow::Ok(d.to_zoned(zone.clone())?.timestamp().as_millisecond());
        Ok((at(first)?, at(first.checked_add(span)?)?))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quota {
    pub id: String,
    pub account: String,
    pub whom: Whom,
    pub period: Period,
    /// Points, or fresh tokens.
    pub most: f64,
    pub zone: String,
    /// It refuses nothing.
    pub warns: bool,
    pub set_by: String,
    pub set_ms: i64,
}

impl Quota {
    /// How much it is: `20% of its week`, `2,000,000 fresh tokens a month`.
    pub fn much(&self) -> String {
        let of = match self.period {
            Period::FiveHour => return format!("{}% of its five hours", self.most),
            Period::SevenDay => return format!("{}% of its week", self.most),
            Period::Day => "day",
            Period::Week => "week",
            Period::Month => "month",
        };
        format!("{} fresh tokens a {of}", grouped(self.most))
    }
}

/// How a quota stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Stand {
    pub quota: Quota,
    pub used: f64,
    /// When it starts anew; none while the account has said nothing of its window.
    pub until_ms: Option<i64>,
}

impl Stand {
    pub fn is_spent(&self) -> bool {
        self.used >= self.quota.most
    }

    /// Who it is of and how much, `the project demo has` and `its 30% of the account work for this week`.
    fn of(&self) -> (String, String) {
        let Quota { account, whom, period, most, .. } = &self.quota;
        let (who, its) = match whom {
            Whom::Label(key, Some(value)) => (format!("the {key} {value} has"), "its"),
            Whom::Label(key, None) => (format!("sessions without a {key} have"), "their"),
            Whom::Client(name) => (format!("{name} has"), "its"),
            Whom::Person(name) => (format!("{name} has"), "their"),
        };
        let how = match period {
            Period::FiveHour => format!("{most}% of the account {account} for these five hours"),
            Period::SevenDay => format!("{most}% of the account {account} for this week"),
            Period::Day => format!("{} fresh tokens of the account {account} for today", grouped(*most)),
            Period::Week => format!("{} fresh tokens of the account {account} for this week", grouped(*most)),
            Period::Month => format!("{} fresh tokens of the account {account} for this month", grouped(*most)),
        };
        (who, format!("{its} {how}"))
    }

    /// The same where there is little room: before the title of its terminal.
    pub fn waits_at_a_terminal(&self) -> String {
        format!("waits for its turn at a quota of {}", self.quota.account)
    }

    /// What a person reads whose turn did not come.
    pub fn never_came(&self) -> String {
        let (who, its) = self.of();
        format!(
            "saarthi: {who} nearly used {its}, and the turn of this request did not come. Send it again, or have it raised in saarthi."
        )
    }

    /// The title and the words of a push that says so.
    pub fn told(&self, is_spent: bool) -> (String, String) {
        let (whose, its) = self.of();
        let who = whose.trim_end_matches(" has").trim_end_matches(" have");
        if !is_spent {
            let Quota { account, period, most, warns, .. } = &self.quota;
            // Down, as it is not used up; and never as a part of the quota, beside percents of a window.
            let used = match period.window() {
                Some(_) => format!("{:.0}%", self.used.floor()),
                None => grouped(self.used.floor()),
            };
            let (of, most) = match period {
                Period::FiveHour => ("five hours", format!("{most}%")),
                Period::SevenDay => ("week", format!("{most}%")),
                Period::Day => ("fresh tokens today", grouped(*most)),
                Period::Week => ("fresh tokens this week", grouped(*most)),
                Period::Month => ("fresh tokens this month", grouped(*most)),
            };
            let then = match warns {
                true => "It only warns, and goes on then.",
                false => "Nothing more of it is answered then, until it is raised or starts anew.",
            };
            return (format!("{whose} used {used} of {account}'s {of}, may use {most}"), then.into());
        }
        let then = match self.quota.warns {
            true => "It only warns, and goes on",
            false => "Nothing more of it is answered until it is raised, or starts anew",
        };
        (format!("{who}: a quota is used up"), format!("All of {its}. {then}."))
    }

    /// What a session says that waits for room.
    pub fn waits(&self) -> String {
        let (who, its) = self.of();
        format!("Waits for its turn: {who} nearly used {its}, and other answers under it are being written.")
    }

    /// What a person reads when it is used up. The same for the whole of its period, as the same error is told once.
    pub fn words(&self) -> String {
        let (who, its) = self.of();
        let anew = self.until_ms.and_then(|ms| {
            let at = Timestamp::from_millisecond(ms).ok()?.to_zoned(TimeZone::get(&self.quota.zone).ok()?);
            Some(format!("; it starts anew on {}", at.strftime("%a %-d %b %H:%M")))
        });
        format!("saarthi: {who} used {its}. Its owner or an admin can raise it in saarthi{}.", anew.unwrap_or_default())
    }
}

/// `2,000,000`.
fn grouped(n: f64) -> String {
    let digits = format!("{n:.0}");
    let first = digits.len() % 3;
    let mut out = digits[..first].to_string();
    for three in digits.as_bytes()[first..].chunks(3) {
        if !out.is_empty() {
            out.push(',');
        }
        out.extend(three.iter().map(|b| *b as char));
    }
    out
}

/// Whose a window of an account was, by session, and how much of it was used while nothing of ours was.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowUse {
    pub account: String,
    pub period: Period,
    pub used: f64,
    pub until_ms: Option<i64>,
    /// A session that the hub does not know has no spender.
    pub sessions: Vec<(String, Option<Spender>, f64)>,
    pub elsewhere: f64,
}

/// An answer under way.
struct UnderWay {
    session: String,
    /// The fresh tokens that it has said, and what may still come.
    said: f64,
    may_come: f64,
    heard: Instant,
}

/// What is known of an account that has a quota.
#[derive(Default)]
struct Counted {
    quotas: Vec<Quota>,
    /// The answers that are over: whose, when, and their fresh tokens.
    answers: Vec<(String, i64, f64)>,
    windows: [Window; 2],
    under_way: BTreeMap<u64, UnderWay>,
    /// Who waits for room, by when it came.
    waiting: BTreeMap<u64, Waiting>,
    /// When each session was last let in, by the count of all.
    let_in: HashMap<String, u64>,
    /// The places of those that hung up while they waited, for the same request again.
    left: Vec<Left>,
    freed: Arc<Notify>,
    /// No two things happen at the same time, so that they are read again in the order they had.
    clock_ms: i64,
    /// How many answers could not be read of those that are kept.
    unread: u32,
}

struct Waiting {
    session: String,
    since_ms: i64,
    /// The quotas that it needs room in, and the one that has none for it now.
    of: Vec<String>,
    at: String,
}

struct Left {
    n: u64,
    session: String,
    asked: [u8; 32],
    since_ms: i64,
    at: Instant,
}

/// For what a session waits, and since when.
#[derive(Debug, Clone, PartialEq)]
pub struct Waits {
    pub quota: String,
    pub account: String,
    pub since_ms: i64,
}

/// Whether one more answer may go.
enum Room {
    Yes,
    /// Once one of those under way is over, or one that is before it has gone: with the quota that it waits for.
    Wait(Box<Stand>),
    No(Box<Stand>),
}

impl Counted {
    fn tick(&mut self) -> i64 {
        self.clock_ms = (self.clock_ms + 1).max(now_ms());
        self.clock_ms
    }

    /// An answer to a request that was sent then says so of the windows. Comes back with what is taken for true of it, and
    /// whether one of them is less than it was.
    fn says(&mut self, mut w: Windows, sent_ms: i64) -> (Windows, bool) {
        let at_ms = self.tick();
        let mut fell = false;
        for (i, (pct, resets_s, length_s)) in [
            (w.five_hour_pct, w.five_hour_resets_s, FIVE_HOURS_S),
            (w.seven_day_pct, w.seven_day_resets_s, SEVEN_DAYS_S),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(pct) = pct else { continue };
            match self.windows[i].says(pct, resets_s, length_s, sent_ms, at_ms) {
                Heard::Is => {}
                Heard::Fell if i == 0 => (fell, w.five_hour_pct) = (true, Some(self.windows[i].pct)),
                Heard::Fell => (fell, w.seven_day_pct) = (true, Some(self.windows[i].pct)),
                Heard::No if i == 0 => (w.five_hour_pct, w.five_hour_resets_s) = (None, None),
                Heard::No => (w.seven_day_pct, w.seven_day_resets_s) = (None, None),
            }
        }
        if fell {
            // There is room again.
            self.freed.notify_waiters();
        }
        (w, fell)
    }

    /// The same of a row of the record, on which there is only what was taken for true.
    fn said(&mut self, w: &Windows, fell: bool, at_ms: i64) {
        for (i, (pct, resets_s, length_s)) in [
            (w.five_hour_pct, w.five_hour_resets_s, FIVE_HOURS_S),
            (w.seven_day_pct, w.seven_day_resets_s, SEVEN_DAYS_S),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(pct) = pct else { continue };
            if fell && pct < self.windows[i].pct {
                self.windows[i].falls_to(pct, at_ms);
            }
            // What is less and not marked, as a transcript may tell it, was overtaken.
            let sent_ms = self.windows[i].heard_ms;
            self.windows[i].says(pct, resets_s, length_s, sent_ms, at_ms);
        }
    }

    fn ended(&mut self, session: &str, usage: &Usage, at_ms: i64) {
        self.answers.push((session.into(), at_ms, usage.fresh() as f64));
        self.windows.iter_mut().for_each(|w| w.ended(session, usage.worth(), at_ms));
    }

    /// The order of those that wait: sessions take turns, first the one that was let in the longest ago, each with its
    /// oldest request first. So nobody's prompt stands behind all that the agents of another session ask for. One
    /// without a ticket is the last of its session.
    fn turn(&self, session: &str, ticket: Option<u64>) -> (usize, u64, u64) {
        let n = ticket.unwrap_or(u64::MAX);
        let before = self.waiting.range(..n).filter(|(_, w)| w.session == session).count();
        (before, self.let_in.get(session).copied().unwrap_or(0), n)
    }

    fn stand(&self, q: &Quota, all: &Spenders, at_ms: i64) -> Result<Stand> {
        self.stand_of(q, all, at_ms, |s| all.counts(q, s))
    }

    /// The same of those sessions alone that `counts` says.
    fn stand_of(&self, q: &Quota, all: &Spenders, at_ms: i64, counts: impl Fn(&Spender) -> bool) -> Result<Stand> {
        let its = |session: &str| counts(&all.of(session));
        let (used, until_ms) = match q.period.window() {
            Some(i) => {
                let w = &self.windows[i];
                match w.is_over(at_ms) {
                    true => (0.0, None),
                    false => {
                        (w.points.iter().filter(|(s, _)| its(s)).map(|(_, p)| p).sum(), w.resets_s.map(|s| s * 1000))
                    }
                }
            }
            None => {
                let (from, until) = q.period.around(at_ms, &TimeZone::get(&q.zone)?)?;
                let over = self.answers.iter().filter(|(s, at, _)| *at >= from && its(s)).map(|(_, _, n)| n);
                let now = self.under_way.values().filter(|u| its(&u.session)).map(|u| &u.said);
                (over.chain(now).sum(), Some(until))
            }
        };
        Ok(Stand { quota: q.clone(), used, until_ms })
    }

    /// Whether an answer of `session` has room that may take up to `tokens` fresh ones. `ticket` is of one that waits.
    fn room(&self, session: &str, tokens: f64, all: &Spenders, ticket: Option<u64>, at_ms: i64) -> Result<Room> {
        let (mut wait, me) = (None, &*all.of(session));
        let mine = self.turn(session, ticket);
        for q in self.quotas.iter().filter(|q| !q.warns && all.counts(q, me)) {
            let stand = self.stand(q, all, at_ms)?;
            if stand.is_spent() {
                return Ok(Room::No(Box::new(stand)));
            }
            let others: Vec<&UnderWay> = self
                .under_way
                .values()
                .filter(|u| u.heard.elapsed() < LAPSES && all.counts(q, &all.of(&u.session)))
                .collect();
            let held = match q.period.window() {
                Some(i) => (others.len() + 1) as f64 * POINTS_HELD[i],
                None => others.iter().map(|u| u.may_come).sum::<f64>() + tokens,
            };
            let before = |(n, w): (&u64, &Waiting)| {
                Some(*n) != ticket && w.of.contains(&q.id) && self.turn(&w.session, Some(*n)) < mine
            };
            if (!others.is_empty() && stand.used + held > q.most) || self.waiting.iter().any(before) {
                wait.get_or_insert(stand);
            }
        }
        Ok(wait.map_or(Room::Yes, |stand| Room::Wait(Box::new(stand))))
    }
}

/// By what a request is counted that names no session that the hub knows: `node:box`, for the owner of that machine.
pub fn of_a_machine(node: &str) -> String {
    format!("node:{node}")
}

/// Whom something is for, by its session's id and who launched it.
pub type Whose = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;

/// Whose each session is.
struct Spenders {
    all: HashMap<String, Spender>,
    whose: Whose,
}

impl Spenders {
    /// Whether a quota counts a session: by its labels as they stand, or as those who may set the quota have them.
    fn counts(&self, q: &Quota, s: &Spender) -> bool {
        // An account goes by whom it is of, as a launcher does by its.
        q.whom.counts(s) || q.whom.counts_still(s) && (self.whose)("", &format!("account:{}", q.account)) != s.person
    }

    fn of(&self, session: &str) -> Cow<'_, Spender> {
        match self.all.get(session) {
            Some(s) => Cow::Borrowed(s),
            None if session.starts_with("node:") => {
                Cow::Owned(Spender { person: (self.whose)("", session), ..Default::default() })
            }
            None => Cow::Owned(Spender::default()),
        }
    }
}

/// The accounts that have a quota, and what went through each.
pub struct Quotas {
    db: Db,
    whose: Whose,
    counted: Mutex<HashMap<String, Counted>>,
    /// Held while the quotas are changed, from what is read for it to what is in force.
    changing: tokio::sync::Mutex<()>,
    tickets: std::sync::atomic::AtomicU64,
    /// The turn of each session that last said that it waits.
    noticed: Mutex<HashMap<String, u64>>,
    /// Is told of each session that begins to wait, and that waits no more.
    live: Arc<Live>,
}

/// What the relay is about to pass on.
pub struct Ask<'a> {
    pub account: &'a str,
    pub session: &'a str,
    pub body: &'a [u8],
    /// The most tokens that it lets the answer have.
    pub most: u64,
}

/// Its place among those that wait, given up when it goes.
struct Ticket<'a> {
    of: &'a Quotas,
    account: &'a str,
    session: &'a str,
    asked: [u8; 32],
    n: u64,
    served: bool,
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        if let Some(c) = self.of.counted.lock().expect("not poisoned").get_mut(self.account) {
            let was = c.waiting.remove(&self.n);
            c.left.retain(|l| l.at.elapsed() < PLACE_KEPT);
            if let Some(Waiting { since_ms, .. }) = was.filter(|_| !self.served) {
                let (session, asked) = (self.session.to_string(), self.asked);
                c.left.push(Left { n: self.n, session, asked, since_ms, at: Instant::now() });
            }
            c.freed.notify_waiters();
        }
        self.of.tell(self.session);
    }
}

impl Quotas {
    /// Those of the record, with all that was used.
    pub async fn load(db: Db, live: Arc<Live>, whose: Whose) -> Result<Arc<Self>> {
        let this = Self {
            db,
            whose,
            counted: Default::default(),
            changing: Default::default(),
            tickets: Default::default(),
            noticed: Default::default(),
            live,
        };
        let mut accounts: Vec<String> = this.db.quotas().await?.into_iter().map(|q| q.account).collect();
        accounts.sort();
        accounts.dedup();
        for account in accounts {
            this.read_again(&account).await?;
        }
        let this = Arc::new(this);
        let settling = Arc::downgrade(&this);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SETTLES).await;
                let Some(this) = settling.upgrade() else { return };
                if let Err(e) = this.settle().await {
                    tracing::warn!(error = %format!("{e:#}"), "the transcripts could not be asked what answers used");
                }
            }
        });
        Ok(this)
    }

    /// Counts what an answer used that did not come to say it, as its transcript tells of it now: one that hung or was
    /// broken off, or that the hub could not read. Each once.
    async fn settle(&self) -> Result<()> {
        for (id, account, session, more) in self.db.told_since(now_ms() - SETTLED_MS).await? {
            // First on the record: of a hub that is killed in between, the next reads it there.
            let was_unread = self.db.settle_spent(id, &more).await?;
            if let Some(c) = self.counted.lock().expect("not poisoned").get_mut(&account) {
                let at = c.tick();
                c.ended(&session, &more, at);
                c.unread = c.unread.saturating_sub(u32::from(was_unread));
                c.freed.notify_waiters();
            }
        }
        Ok(())
    }

    /// Puts in force what the record has of an account. What is under way there stays so.
    async fn read_again(&self, account: &str) -> Result<()> {
        let quotas: Vec<Quota> = self.db.quotas().await?.into_iter().filter(|q| q.account == account).collect();
        let was = self.counted.lock().expect("not poisoned").contains_key(account);
        let fresh = match was || quotas.is_empty() {
            true => None,
            false => Some(self.db.counted(account, now_ms() - KEPT_MS).await?),
        };
        let mut all = self.counted.lock().expect("not poisoned");
        if quotas.is_empty() {
            all.remove(account);
            return Ok(());
        }
        if let Some(fresh) = fresh {
            all.insert(account.into(), fresh);
        }
        let c = all.get_mut(account).expect("there, or just made");
        c.quotas = quotas;
        c.freed.notify_waiters();
        Ok(())
    }

    /// Sets a quota, in the place of one of its id. The first of an account begins from what the transcripts have told
    /// of the time before.
    pub async fn set(&self, q: &Quota) -> Result<()> {
        let _changing = self.changing.lock().await;
        if !self.counts(&q.account) {
            self.db.take_from_transcripts(&q.account, now_ms() - KEPT_MS, now_ms()).await?;
        }
        let before = self.db.quotas().await?.into_iter().find(|b| b.id == q.id).map(|b| b.account);
        self.db.set_quota(q).await?;
        self.read_again(&q.account).await?;
        match before.filter(|b| *b != q.account) {
            Some(before) => self.read_again(&before).await,
            None => Ok(()),
        }
    }

    /// Whether there was one.
    pub async fn remove(&self, id: &str) -> Result<bool> {
        let _changing = self.changing.lock().await;
        let Some(q) = self.db.quotas().await?.into_iter().find(|q| q.id == id) else { return Ok(false) };
        self.db.remove_quota(id).await?;
        self.read_again(&q.account).await?;
        Ok(true)
    }

    pub async fn get(&self, id: &str) -> Result<Option<Quota>> {
        Ok(self.db.quotas().await?.into_iter().find(|q| q.id == id))
    }

    /// The session waits now, or does no more.
    fn tell(&self, session: &str) {
        if !session.is_empty() {
            self.live.tell(News::Waits(session.into()));
        }
    }

    /// For what a session waits now, by the earliest of its requests.
    pub fn waits(&self, session: &str) -> Option<Waits> {
        let all = self.counted.lock().expect("not poisoned");
        let its = all.iter().flat_map(|(account, c)| c.waiting.values().map(move |w| (account, w)));
        let (account, w) = its.filter(|(_, w)| w.session == session).min_by_key(|(_, w)| w.since_ms)?;
        Some(Waits { quota: w.at.clone(), account: account.clone(), since_ms: w.since_ms })
    }

    /// Whether a session has not said yet of this turn that it waits.
    pub fn first_wait_of(&self, session: &str, turn: u64) -> bool {
        self.noticed.lock().expect("not poisoned").insert(session.into(), turn) != Some(turn)
    }

    /// The accounts with answers that could not be read, and how many.
    pub fn unread(&self) -> Vec<(String, u32)> {
        let all = self.counted.lock().expect("not poisoned");
        let mut out: Vec<_> = all.iter().filter(|(_, c)| c.unread > 0).map(|(a, c)| (a.clone(), c.unread)).collect();
        out.sort();
        out
    }

    /// The labels, by their keys, that some quota goes by.
    pub fn labels(&self) -> std::collections::BTreeSet<String> {
        let all = self.counted.lock().expect("not poisoned");
        let of = |q: &Quota| if let Whom::Label(key, _) = &q.whom { Some(key.clone()) } else { None };
        all.values().flat_map(|c| &c.quotas).filter_map(of).collect()
    }

    /// Whether the answers of an account are counted.
    pub fn counts(&self, account: &str) -> bool {
        self.counted.lock().expect("not poisoned").contains_key(account)
    }

    async fn spenders(&self) -> Result<Spenders> {
        let mut all = self.db.spenders().await?;
        let mut held = self.db.held_labels().await?;
        for (id, s) in &mut all {
            s.person = (self.whose)(id, &s.launched_by);
            s.held = held.remove(id).unwrap_or_default();
        }
        Ok(Spenders { all, whose: self.whose.clone() })
    }

    /// How every quota stands, how much of it was used by the sessions that are `mine`, and whether it holds any of them.
    pub async fn stand_for(&self, at_ms: i64, mine: impl Fn(&Spender) -> bool) -> Result<Vec<(Stand, f64, bool)>> {
        let all = self.spenders().await?;
        let counted = self.counted.lock().expect("not poisoned");
        let mut out = Vec::new();
        for c in counted.values() {
            for q in &c.quotas {
                let yours = c.stand_of(q, &all, at_ms, |s| all.counts(q, s) && mine(s))?.used;
                out.push((c.stand(q, &all, at_ms)?, yours, all.all.values().any(|s| all.counts(q, s) && mine(s))));
            }
        }
        out.sort_by(|(a, ..), (b, ..)| (&a.quota.account, &a.quota.id).cmp(&(&b.quota.account, &b.quota.id)));
        Ok(out)
    }

    /// The people whom each quota of an account holds, and the apps, `app:<id>`, by its id. One that only warns holds nobody
    /// but the person whose it is.
    pub async fn held(&self, account: &str) -> Result<HashMap<String, Vec<String>>> {
        let all = self.spenders().await?;
        let counted = self.counted.lock().expect("not poisoned");
        let quotas = counted.get(account).map(|c| c.quotas.as_slice()).unwrap_or_default();
        let held = |q: &Quota| {
            let apps = |s: &Spender| Some(s.launched_by.clone()).filter(|by| by.starts_with("app:"));
            let its = all.all.values().filter(|s| !q.warns && all.counts(q, s));
            let mut people: Vec<_> = its.flat_map(|s| [Some(s.person.clone()), apps(s)]).flatten().collect();
            // Its first request may have named no session.
            people.extend(if let Whom::Person(name) = &q.whom { Some(name.clone()) } else { None });
            let people = people.into_iter();
            people.collect::<std::collections::BTreeSet<_>>().into_iter().collect()
        };
        Ok(quotas.iter().map(|q| (q.id.clone(), held(q))).collect())
    }

    /// How every quota stands.
    pub async fn stand(&self, at_ms: i64) -> Result<Vec<Stand>> {
        let all = self.spenders().await?;
        let counted = self.counted.lock().expect("not poisoned");
        let mut out = Vec::new();
        for c in counted.values() {
            for q in &c.quotas {
                out.push(c.stand(q, &all, at_ms)?);
            }
        }
        out.sort_by(|a, b| (&a.quota.account, &a.quota.id).cmp(&(&b.quota.account, &b.quota.id)));
        Ok(out)
    }

    /// An account's windows as its last reading has them, with what is counted in place of each window that is: a reading
    /// that a node hands on may be of an answer that was overtaken by another.
    pub fn as_counted(&self, account: &str, read: Option<Windows>, at_ms: i64) -> Option<Windows> {
        let all = self.counted.lock().expect("not poisoned");
        let Some(c) = all.get(account) else { return read };
        let told = |i: usize| Some(&c.windows[i]).filter(|w| w.resets_s.is_some() && !w.is_over(at_ms));
        let (five, seven) = (told(0), told(1));
        if five.is_none() && seven.is_none() {
            return read;
        }
        let mut now = read.unwrap_or(Windows { time_ms: c.clock_ms, ..Default::default() });
        if let Some(w) = five {
            (now.five_hour_pct, now.five_hour_resets_s) = (Some(w.pct), w.resets_s);
        }
        if let Some(w) = seven {
            (now.seven_day_pct, now.seven_day_resets_s) = (Some(w.pct), w.resets_s);
        }
        Some(now)
    }

    /// Whose the windows of the accounts with a quota were, of those that are not over and that the account has spoken of.
    pub async fn windows(&self, at_ms: i64) -> Result<Vec<WindowUse>> {
        let all = self.spenders().await?;
        let counted = self.counted.lock().expect("not poisoned");
        let mut out = Vec::new();
        for (account, c) in counted.iter() {
            for (w, period) in c.windows.iter().zip([Period::FiveHour, Period::SevenDay]) {
                if w.is_over(at_ms) || w.pct <= 0.0 {
                    continue;
                }
                out.push(WindowUse {
                    account: account.clone(),
                    period,
                    used: w.pct,
                    until_ms: w.resets_s.map(|s| s * 1000),
                    sessions: w.points.iter().map(|(s, p)| (s.clone(), all.all.get(s).cloned(), *p)).collect(),
                    elsewhere: w.elsewhere,
                });
            }
        }
        out.sort_by(|a, b| (&a.account, a.period.name()).cmp(&(&b.account, b.period.name())));
        Ok(out)
    }

    /// The quota that is used up for a session that would be this one's, if one is.
    pub async fn spent_for(&self, account: &str, whose: &Spender) -> Result<Option<Stand>> {
        if !self.counts(account) {
            return Ok(None);
        }
        let mut all = self.stand(now_ms()).await?;
        let by = Spenders { all: HashMap::new(), whose: self.whose.clone() };
        all.retain(|s| s.quota.account == account && !s.quota.warns && s.is_spent() && by.counts(&s.quota, whose));
        Ok(all.into_iter().next())
    }

    /// Lets an answer go once it has room, or says which quota is used up. None for an account that has no quota. `waits`
    /// is told, once, when it has waited for a while.
    pub async fn enter(
        self: &Arc<Self>,
        ask: Ask<'_>,
        waits: impl FnOnce(Stand),
    ) -> Result<Result<Option<Passing>, Box<Stand>>> {
        // A token is seldom less than three bytes.
        let tokens = (ask.body.len() / 3) as f64 + ask.most as f64;
        let mut ticket: Option<Ticket> = None;
        let mut waits = Some(waits);
        let came = Instant::now();
        loop {
            let Some(freed) = self.counted.lock().expect("not poisoned").get(ask.account).map(|c| c.freed.clone())
            else {
                return Ok(Ok(None));
            };
            let told = freed.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            let all = self.spenders().await?;
            let waited_for = {
                let mut counted = self.counted.lock().expect("not poisoned");
                let Some(c) = counted.get_mut(ask.account) else { return Ok(Ok(None)) };
                match c.room(ask.session, tokens, &all, ticket.as_ref().map(|t| t.n), now_ms())? {
                    Room::No(stand) => return Ok(Err(stand)),
                    Room::Yes => {
                        let id = self.tickets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let session = ask.session.to_string();
                        let way = UnderWay { session, said: 0.0, may_come: tokens, heard: Instant::now() };
                        c.under_way.insert(id, way);
                        c.let_in.insert(ask.session.into(), id + 1);
                        let sent_ms = c.tick();
                        drop(counted);
                        if let Some(ticket) = &mut ticket {
                            ticket.served = true;
                        }
                        return Ok(Ok(Some(Passing {
                            quotas: self.clone(),
                            account: ask.account.into(),
                            session: ask.session.into(),
                            id,
                            most: ask.most,
                            sent_ms,
                            row: Spent { id: (uuid::Uuid::new_v4().as_u128() >> 65) as i64, ..Default::default() },
                            reader: None,
                            costs: false,
                            at_least: None,
                            over: false,
                        })));
                    }
                    Room::Wait(stand) => {
                        if ticket.is_none() {
                            use sha2::Digest;
                            let asked: [u8; 32] = sha2::Sha256::digest(ask.body).into();
                            let me = all.of(ask.session);
                            let of = c.quotas.iter().filter(|q| !q.warns && all.counts(q, &me)).map(|q| q.id.clone());
                            let of = of.collect();
                            c.left.retain(|l| l.at.elapsed() < PLACE_KEPT);
                            let again = c.left.iter().position(|l| l.session == ask.session && l.asked == asked);
                            let (n, since_ms) = match again.map(|i| c.left.remove(i)) {
                                Some(l) => (l.n, l.since_ms),
                                None => (self.tickets.fetch_add(1, std::sync::atomic::Ordering::Relaxed), now_ms()),
                            };
                            let waiting = Waiting { session: ask.session.into(), since_ms, of, at: String::new() };
                            c.waiting.insert(n, waiting);
                            let (account, session) = (ask.account, ask.session);
                            ticket = Some(Ticket { of: self, account, session, asked, n, served: false });
                        }
                        let waiting = ticket.as_ref().and_then(|t| c.waiting.get_mut(&t.n));
                        if let Some(w) = waiting.filter(|w| w.at != stand.quota.id) {
                            w.at.clone_from(&stand.quota.id);
                            self.tell(ask.session);
                        }
                        stand
                    }
                }
            };
            if came.elapsed() >= WAITS_MOST {
                return Ok(Err(waited_for));
            }
            // From when it came, however much goes on in the line.
            let until = if waits.is_some() { LOOKS.saturating_sub(came.elapsed()) } else { LOOKS };
            let _ = tokio::time::timeout(until, told).await;
            if came.elapsed() >= LOOKS
                && let Some(waits) = waits.take()
            {
                waits(*waited_for);
            }
        }
    }
}

/// A row of `spent`.
#[derive(Debug, Clone, Default)]
struct Spent {
    /// Its own from the start: a write that is cut off is made all the same, with nobody told.
    id: i64,
    /// Some of it may be on the record; and all that is known of it is.
    begun: bool,
    written: bool,
    began_ms: i64,
    ended_ms: Option<i64>,
    windows: Option<Windows>,
    /// One of them is less than it was.
    fell: bool,
    usage: Usage,
    unread: bool,
    whole: bool,
    request_id: String,
}

/// An answer on its way through the relay. Dropped before its end it was broken off, and counts what it had said.
pub struct Passing {
    quotas: Arc<Quotas>,
    account: String,
    session: String,
    id: u64,
    most: u64,
    sent_ms: i64,
    row: Spent,
    reader: Option<Reader>,
    /// The API took the request, so it costs something.
    costs: bool,
    /// What it took at the least, of one that may never come to say it.
    at_least: Option<Usage>,
    over: bool,
}

impl Passing {
    fn with<T>(&self, f: impl FnOnce(&mut Counted) -> T) -> Option<T> {
        self.quotas.counted.lock().expect("not poisoned").get_mut(&self.account).map(f)
    }

    /// The request is on its way to one that begins at once: this much it takes, should nothing be heard of it.
    pub fn goes(&mut self, at_least: Usage) {
        (self.costs, self.at_least, self.row.began_ms) = (true, Some(at_least), now_ms());
    }

    /// Nobody was there to take it.
    pub fn never_went(&mut self) {
        (self.costs, self.at_least) = (false, None);
    }

    /// Its headers came.
    pub async fn head(&mut self, took: bool, of: impl Fn(&str) -> String, windows: Option<Windows>) {
        let (kind, encoding) = (of("content-type"), of("content-encoding"));
        self.row.request_id = of("request-id");
        (self.costs, self.reader) = (took, Some(Reader::new(&kind, &encoding)));
        self.at_least.take_if(|_| !took);
        let has_windows = windows.is_some();
        let (id, sent_ms) = (self.id, self.sent_ms);
        let heard = self.with(|c| {
            let said = windows.map(|w| c.says(w, sent_ms));
            if let Some(u) = c.under_way.get_mut(&id) {
                u.heard = Instant::now();
            }
            (said, c.tick())
        });
        if let Some((said, at_ms)) = heard {
            self.row.began_ms = at_ms;
            (self.row.windows, self.row.fell) = said.map_or((None, false), |(w, fell)| (Some(w), fell));
        } else {
            self.row.began_ms = now_ms();
        }
        if self.row.fell {
            tracing::info!(account = %self.account, "the provider gave some of the account's window back");
        }
        if has_windows {
            self.write().await;
        }
    }

    /// The next piece of it. What it says of its usage is written down before this returns.
    pub async fn piece(&mut self, piece: &[u8]) {
        let Some(reader) = &mut self.reader else { return };
        let news = reader.take(piece);
        let (usage, whole) = (reader.usage.clone(), reader.whole);
        let (id, most) = (self.id, self.most as f64);
        self.with(|c| {
            let Some(u) = c.under_way.get_mut(&id) else { return };
            u.heard = Instant::now();
            if let (true, Some(usage)) = (news, &usage) {
                (u.said, u.may_come) = (usage.fresh() as f64, if whole { 0.0 } else { most });
                c.freed.notify_waiters();
            }
        });
        if news {
            self.row.usage = usage.unwrap_or_default();
            match whole {
                true => self.end().await,
                false => self.write().await,
            }
        }
    }

    /// No more of it comes.
    pub async fn end(&mut self) {
        self.close();
        if !self.row.written {
            self.write().await;
        }
    }

    /// Gives its room back and counts it.
    fn close(&mut self) {
        if std::mem::replace(&mut self.over, true) {
            return;
        }
        let mut usage = self.reader.as_mut().and_then(|r| r.end().cloned());
        if let Some(mut least) = self.at_least.take()
            && !self.reader.as_ref().is_some_and(|r| r.told)
        {
            let written = self.reader.as_ref().map_or(0, Reader::uncounted);
            least.tokens[1] = usage.map_or(written, |u| u.tokens[1]);
            usage = Some(least);
        }
        self.row.unread = self.costs && usage.is_none();
        self.row.whole = !self.costs || self.reader.as_ref().is_some_and(|r| r.whole);
        self.row.usage = usage.unwrap_or_default();
        let (id, session, usage, unread) = (self.id, &self.session, &self.row.usage, self.row.unread);
        self.row.ended_ms = self.with(|c| {
            let at = c.tick();
            c.under_way.remove(&id);
            if usage.fresh() > 0 || usage.worth() > 0.0 {
                c.ended(session, usage, at);
            }
            c.unread += u32::from(unread);
            c.freed.notify_waiters();
            at
        });
        if self.row.unread {
            tracing::error!(account = %self.account, session = %self.session, "an answer under a quota could not be read, and is not counted");
        }
        // Of one that used nothing there is nothing to say.
        self.row.written = !(self.row.begun || self.row.unread || self.row.usage != Usage::default());
    }

    async fn write(&mut self) {
        (self.row.begun, self.row.written) = (true, false);
        // Cut off here it is written by whoever drops it.
        let done = self.quotas.db.write_spent(&self.account, &self.session, &self.row).await;
        self.row.written = true;
        if let Err(e) = done {
            tracing::error!(error = %format!("{e:#}"), "what an answer used is not written down: a restart of the hub would forget it");
        }
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        self.close();
        if !self.row.written {
            let (db, account, session, row) =
                (self.quotas.db.clone(), self.account.clone(), self.session.clone(), self.row.clone());
            tokio::spawn(async move {
                if let Err(e) = db.write_spent(&account, &session, &row).await {
                    tracing::error!(error = %format!("{e:#}"), "what an answer used is not written down: a restart of the hub would forget it");
                }
            });
        }
    }
}

/// The quota that the hub refused a session something at, by the words that an error of its has.
pub(crate) async fn refused_at(c: &mut SqliteConnection, session: &str, error: &str) -> Result<Option<AtQuota>> {
    if error.is_empty() {
        return Ok(None);
    }
    let row: Option<(String, String, i64)> =
        sqlx::query_as("SELECT quota, account, until_ms FROM refused WHERE session_id = ?1 AND instr(?2, words) > 0")
            .bind(session)
            .bind(error)
            .fetch_optional(c)
            .await?;
    Ok(row.map(|(quota, account, until_ms)| AtQuota { quota, account, until_ms }))
}

impl Db {
    /// Keeps that a session is refused something with these words: at a quota, or at none, as the account may not be used.
    pub(crate) async fn note_refused(
        &self,
        session: &str,
        words: &str,
        quota: &str,
        account: &str,
        until_ms: i64,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO refused (session_id, words, quota, account, until_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(session)
        .bind(words)
        .bind(quota)
        .bind(account)
        .bind(until_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn quotas(&self) -> Result<Vec<Quota>> {
        let rows = sqlx::query("SELECT * FROM quotas ORDER BY account, id").fetch_all(&self.pool).await?;
        rows.iter()
            .map(|r| {
                let (label, period): (String, String) = (r.get("label"), r.get("period"));
                Ok(Quota {
                    id: r.get("id"),
                    account: r.get("account"),
                    whom: match (label.is_empty(), r.get::<&str, _>("client")) {
                        (false, _) => Whom::Label(label, r.get("value")),
                        (true, client) => match client.strip_prefix("person:") {
                            Some(person) => Whom::Person(person.into()),
                            None => Whom::Client(client.into()),
                        },
                    },
                    period: Period::parse(&period).ok_or_else(|| anyhow::anyhow!("a quota's period is {period:?}"))?,
                    most: r.get("most"),
                    zone: r.get("zone"),
                    warns: r.get("warns"),
                    set_by: r.get("set_by"),
                    set_ms: r.get("set_ms"),
                })
            })
            .collect()
    }

    async fn set_quota(&self, q: &Quota) -> Result<()> {
        let (label, value, client) = match &q.whom {
            Whom::Label(key, value) => (key.as_str(), value.as_deref(), String::new()),
            Whom::Client(name) => ("", None, name.clone()),
            Whom::Person(name) => ("", None, format!("person:{name}")),
        };
        sqlx::query(
            "INSERT OR REPLACE INTO quotas (id, account, label, value, client, period, most, zone, warns, set_by, set_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .bind(&q.id)
        .bind(&q.account)
        .bind(label)
        .bind(value)
        .bind(client)
        .bind(q.period.name())
        .bind(q.most)
        .bind(&q.zone)
        .bind(q.warns)
        .bind(&q.set_by)
        .bind(q.set_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn remove_quota(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM quotas WHERE id = ?1").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Notes for whom a session of a machine's is that the hub has not heard of: for its owner, until it is known.
    pub(crate) async fn note_unknown(&self, session: &str, node: &str) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO spenders (session_id, labels, launched_by) VALUES (?1, '{}', ?2)")
            .bind(session)
            .bind(of_a_machine(node))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Whose each session is, with those that a start is on its way to and those that were deleted.
    async fn spenders(&self) -> Result<HashMap<String, Spender>> {
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT session_id, labels, coalesce((SELECT launcher FROM begun WHERE session = session_id), launched_by) FROM (
               SELECT session_id, labels, launched_by FROM spenders
               UNION ALL SELECT session_id, labels, launched_by FROM launches
               UNION ALL SELECT id, labels, launched_by FROM sessions)",
        )
        .fetch_all(&self.pool)
        .await?;
        let of = |(id, labels, launched_by): (String, String, String)| {
            (
                id,
                Spender {
                    labels: serde_json::from_str(&labels).unwrap_or_default(),
                    launched_by,
                    ..Default::default()
                },
            )
        };
        Ok(rows.into_iter().map(of).collect())
    }

    /// Writes an answer down as it is now, whatever was written of it before. The word of its end is the last.
    async fn write_spent(&self, account: &str, session: &str, s: &Spent) -> Result<()> {
        let [input, output, read, written, hour] = s.usage.tokens.map(|n| n as i64);
        let w = s.windows.clone().unwrap_or_default();
        sqlx::query(
            "INSERT INTO spent (id, account, session_id, model, began_ms, ended_ms, input, output, cache_read, cache_write,
                 cache_write_1h, unread, whole, request_id, five_hour_pct, five_hour_resets_s, seven_day_pct, seven_day_resets_s, told)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
             ON CONFLICT (id) DO UPDATE SET model = excluded.model, ended_ms = excluded.ended_ms, input = excluded.input,
                 output = excluded.output, cache_read = excluded.cache_read, cache_write = excluded.cache_write,
                 cache_write_1h = excluded.cache_write_1h, unread = excluded.unread, whole = excluded.whole
             WHERE excluded.ended_ms IS NOT NULL OR spent.ended_ms IS NULL",
        )
        .bind(s.id)
        .bind(account)
        .bind(session)
        .bind(&s.usage.model)
        .bind(s.began_ms)
        .bind(s.ended_ms)
        .bind(input)
        .bind(output)
        .bind(read)
        .bind(written)
        .bind(hour)
        .bind(s.unread)
        .bind(s.whole)
        .bind(&s.request_id)
        .bind(w.five_hour_pct)
        .bind(w.five_hour_resets_s)
        .bind(w.seven_day_pct)
        .bind(w.seven_day_resets_s)
        // Of the relay's own rows the column has no other use: there a window fell.
        .bind(if s.fell { FELL } else { 0 })
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// What the transcripts tell of answers that did not say all of themselves: the row, the account, the session, and
    /// how much more it was than is counted.
    async fn told_since(&self, since_ms: i64) -> Result<Vec<(i64, String, String, Usage)>> {
        let rows = sqlx::query(
            "SELECT s.id, s.account, s.session_id, u.model, max(u.input - s.input, 0) AS input,
                 max(u.output - s.output, 0) AS output, max(u.cache_read - s.cache_read, 0) AS read,
                 max(u.cache_write - s.cache_write, 0) AS written, max(u.cache_write_1h - s.cache_write_1h, 0) AS hour
             FROM spent s JOIN usage_messages u ON u.request_id = s.request_id AND u.copy = 0
             WHERE NOT s.whole AND s.request_id <> '' AND s.began_ms >= ?1 AND s.ended_ms IS NOT NULL",
        )
        .bind(since_ms)
        .fetch_all(&self.pool)
        .await?;
        let of = |r: &sqlx::sqlite::SqliteRow| {
            let tokens = ["input", "output", "read", "written", "hour"].map(|c| r.get::<i64, _>(c) as u64);
            (r.get("id"), r.get("account"), r.get("session_id"), Usage { model: r.get("model"), tokens })
        };
        Ok(rows.iter().map(of).collect())
    }

    /// Adds it to its row, which is whole then; whether it had not been read.
    async fn settle_spent(&self, id: i64, more: &Usage) -> Result<bool> {
        let [input, output, read, written, hour] = more.tokens.map(|n| n as i64);
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let unread = sqlx::query_scalar("SELECT unread FROM spent WHERE id = ?1").bind(id).fetch_one(&mut *tx).await?;
        sqlx::query(
            "UPDATE spent SET whole = 1, unread = 0, model = ?2, input = input + ?3, output = output + ?4,
                 cache_read = cache_read + ?5, cache_write = cache_write + ?6, cache_write_1h = cache_write_1h + ?7
             WHERE id = ?1 AND NOT whole",
        )
        .bind(id)
        .bind(&more.model)
        .bind(input)
        .bind(output)
        .bind(read)
        .bind(written)
        .bind(hour)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(unread)
    }

    /// What went through an account since then, in the order in which it happened.
    async fn counted(&self, account: &str, since_ms: i64) -> Result<Counted> {
        let rows = sqlx::query("SELECT * FROM spent WHERE account = ?1 AND began_ms >= ?2 ORDER BY began_ms, id")
            .bind(account)
            .bind(since_ms)
            .fetch_all(&self.pool)
            .await?;
        let mut then: Vec<(i64, usize, bool)> = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            let began: i64 = r.get("began_ms");
            then.push((began, i, false));
            then.push((r.get::<Option<i64>, _>("ended_ms").unwrap_or(began), i, true));
        }
        then.sort_by_key(|(at, ..)| *at);
        let mut c = Counted::default();
        for (at, i, ended) in then {
            let r = &rows[i];
            c.clock_ms = at;
            if !ended {
                let w = Windows {
                    time_ms: at,
                    five_hour_pct: r.get("five_hour_pct"),
                    five_hour_resets_s: r.get("five_hour_resets_s"),
                    seven_day_pct: r.get("seven_day_pct"),
                    seven_day_resets_s: r.get("seven_day_resets_s"),
                };
                c.said(&w, r.get::<i64, _>("told") == FELL, at);
                continue;
            }
            c.unread += r.get::<u32, _>("unread");
            let n = |c: &str| r.get::<i64, _>(c).max(0) as u64;
            let tokens = [n("input"), n("output"), n("cache_read"), n("cache_write"), n("cache_write_1h")];
            let usage = Usage { model: r.get("model"), tokens };
            if usage.fresh() > 0 || usage.worth() > 0.0 {
                c.ended(r.get("session_id"), &usage, at);
            }
        }
        Ok(c)
    }

    /// Takes over what the transcripts and the readings of an account tell of the time that nobody counted it in.
    async fn take_from_transcripts(&self, account: &str, since_ms: i64, until_ms: i64) -> Result<()> {
        let last: Option<i64> =
            sqlx::query_scalar("SELECT max(coalesce(ended_ms, began_ms)) FROM spent WHERE account = ?1")
                .bind(account)
                .fetch_one(&self.pool)
                .await?;
        let since_ms = last.map_or(since_ms, |last| since_ms.max(last + 1));
        let scope = crate::stats::Scope { since_ms, until_ms, ..Default::default() };
        let answers = self.stats_rows(&scope).await?.answers_of(account);
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for (session, m) in answers {
            let [input, output, read, written, hour] = m.tokens.map(|n| n as i64);
            sqlx::query(
                "INSERT INTO spent (account, session_id, told, whole, model, began_ms, ended_ms, input, output,
                     cache_read, cache_write, cache_write_1h)
                 VALUES (?1, ?2, 1, 1, ?3, ?4, ?4, ?5, ?6, ?7, ?8, ?9)",
            )
            .bind(account)
            .bind(session)
            .bind(m.model)
            .bind(m.time_ms)
            .bind(input)
            .bind(output)
            .bind(read)
            .bind(written)
            .bind(hour)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO spent (account, session_id, told, whole, began_ms, ended_ms, five_hour_pct, five_hour_resets_s,
                 seven_day_pct, seven_day_resets_s)
             SELECT account, '', 1, 1, time_ms, time_ms, iif(window = 'five_hour', pct, NULL),
                 iif(window = 'five_hour', resets_s, NULL), iif(window = 'seven_day', pct, NULL),
                 iif(window = 'seven_day', resets_s, NULL)
             FROM readings WHERE account = ?1 AND time_ms >= ?2 AND time_ms < ?3",
        )
        .bind(account)
        .bind(since_ms)
        .bind(until_ms)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v1::Session;

    async fn load(db: Db) -> Result<Arc<Quotas>> {
        Quotas::load(db, Live::new(), Arc::new(|_, _| "owner".into())).await
    }

    async fn db(dir: &tempfile::TempDir) -> Db {
        Db::open(&dir.path().join("hub.db")).await.unwrap()
    }

    fn quota(id: &str, whom: Whom, period: Period, most: f64) -> Quota {
        Quota {
            id: id.into(),
            account: "work".into(),
            whom,
            period,
            most,
            zone: "Asia/Kolkata".into(),
            warns: false,
            set_by: "ctl".into(),
            set_ms: 1,
        }
    }

    fn project(value: &str) -> Whom {
        Whom::Label("project".into(), Some(value.into()))
    }

    /// A session of a project, launched by the phone.
    async fn session(db: &Db, id: &str, of: &str) -> String {
        let (node, _) = db.register_node("mac", "0", 1).await.unwrap();
        let labels = [("project".to_string(), of.to_string())].into();
        db.record_launch(&node, id, "client:phone", &labels, &Default::default(), &Default::default()).await.unwrap();
        let s = Session { id: id.into(), harness: "h".into(), cwd: "/w".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        node
    }

    /// An answer that may take up to a hundred tokens.
    async fn enter(q: &Arc<Quotas>, session: &str) -> Result<Passing, Box<Stand>> {
        let ask = Ask { account: "work", session, body: &[b'x'; 30], most: 90 };
        q.enter(ask, |_| ()).await.unwrap().map(|p| p.expect("the account has a quota"))
    }

    fn begins(input: u64) -> String {
        let usage = serde_json::json!({"input_tokens": input, "output_tokens": 0});
        let message = serde_json::json!({"model": "claude-opus-5-6", "usage": usage});
        format!("data: {}\n\n", serde_json::json!({"type": "message_start", "message": message}))
    }

    fn ends(output: u64) -> String {
        format!("data: {}\n\n", serde_json::json!({"type": "message_delta", "usage": {"output_tokens": output}}))
    }

    fn stream(header: &str) -> String {
        if header == "content-type" { "text/event-stream".into() } else { String::new() }
    }

    async fn answer(mut p: Passing, input: u64, output: u64, windows: Option<Windows>) {
        p.head(true, stream, windows).await;
        p.piece(begins(input).as_bytes()).await;
        tokio::task::yield_now().await;
        p.piece(ends(output).as_bytes()).await;
    }

    async fn used(q: &Quotas, id: &str) -> f64 {
        q.stand(now_ms()).await.unwrap().into_iter().find(|s| s.quota.id == id).unwrap().used
    }

    async fn still_waits<F: Future + Unpin>(f: &mut F) -> bool {
        tokio::time::timeout(Duration::from_millis(200), f).await.is_err()
    }

    #[test]
    fn a_day_a_week_and_a_month_begin_where_the_quota_says() {
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        let at = |s: &str| s.parse::<Timestamp>().unwrap().as_millisecond();
        // A Wednesday just after midnight there, and still Tuesday in London.
        let now = at("2026-12-29T18:31:00Z");
        for (period, from, until) in [
            (Period::Day, "2026-12-29T18:30:00Z", "2026-12-30T18:30:00Z"),
            (Period::Week, "2026-12-27T18:30:00Z", "2027-01-03T18:30:00Z"),
            (Period::Month, "2026-11-30T18:30:00Z", "2026-12-31T18:30:00Z"),
        ] {
            assert_eq!(period.around(now, &zone).unwrap(), (at(from), at(until)), "{period:?}");
        }
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let (from, until) = Period::Day.around(at("2027-03-28T12:00:00Z"), &berlin).unwrap();
        assert_eq!(until - from, 23 * 3_600_000, "the day that has an hour less");
    }

    #[test]
    fn who_is_counted() {
        let s = Spender {
            labels: [("project".into(), "a".into())].into(),
            launched_by: "client:phone".into(),
            person: "ana".into(),
            ..Default::default()
        };
        assert!(project("a").counts(&s) && !project("b").counts(&s));
        let without = Whom::Label("project".into(), None);
        assert!(!without.counts(&s) && without.counts(&Spender::default()));
        assert!(Whom::Client("phone".into()).counts(&s) && !Whom::Client("ctl".into()).counts(&s));
        let node = Spender { launched_by: "node:phone".into(), ..Default::default() };
        assert!(!Whom::Client("phone".into()).counts(&node), "a machine of that name is no client");
        // What those who decide have it as counts too, whatever its person calls it.
        let counted = |of: &Whom, s: &Spender| of.counts(s) || of.counts_still(s);
        let held = |was: Option<&str>| Spender { held: [("project".into(), was.map(Into::into))].into(), ..s.clone() };
        let of = |s: &Spender| [counted(&project("a"), s), counted(&project("b"), s), counted(&without, s)];
        assert_eq!(of(&held(Some("b"))), [true, true, false]);
        assert_eq!(of(&held(None)), [true, false, true]);
    }

    /// However many ask at once, what goes over is less than one answer; and all is counted, by the next hub too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_crowd_does_not_get_past_a_quota() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        for (id, of) in [("a1", "a"), ("a2", "a"), ("b1", "b")] {
            session(&db, id, of).await;
        }
        let q = load(db.clone()).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 1000.0)).await.unwrap();
        let mut all = tokio::task::JoinSet::new();
        for n in 0..200u64 {
            let q = q.clone();
            all.spawn(async move {
                let id = ["a1", "a2", "b1"][n as usize % 3];
                match enter(&q, id).await {
                    Ok(p) => {
                        answer(p, 1 + n % 10, n % 91, None).await;
                        (id, true)
                    }
                    Err(stand) => {
                        assert!(stand.used >= 1000.0);
                        (id, false)
                    }
                }
            });
        }
        let done = all.join_all().await;
        assert!(done.iter().filter(|(id, _)| *id == "b1").all(|(_, went)| *went), "the other project has no quota");
        assert!(done.iter().any(|(_, went)| !went), "it was used up");
        let now = used(&q, "a").await;
        assert!((1000.0..1100.0).contains(&now), "{now}");
        assert_eq!(used(&load(db).await.unwrap(), "a").await, now);
    }

    #[tokio::test]
    async fn near_the_end_they_take_turns_and_one_that_hangs_holds_nobody_up_for_long() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        session(&db, "b1", "b").await;
        let q = load(db).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 150.0)).await.unwrap();
        let first = enter(&q, "a1").await.unwrap();
        let (mut second, mut third) = (Box::pin(enter(&q, "a1")), Box::pin(enter(&q, "a1")));
        assert!(still_waits(&mut second).await && still_waits(&mut third).await);
        drop(tokio::time::timeout(Duration::from_secs(1), enter(&q, "b1")).await.expect("no quota holds it"));
        answer(first, 10, 10, None).await;
        assert!(still_waits(&mut third).await, "the second came before it");
        let hangs = second.await.unwrap();
        assert!(still_waits(&mut third).await);
        // Nothing is heard of the second for as long as that may be, and it is not over.
        let long_ago = Instant::now().checked_sub(LAPSES).unwrap();
        for u in q.counted.lock().unwrap().get_mut("work").unwrap().under_way.values_mut() {
            u.heard = long_ago;
        }
        let third =
            tokio::time::timeout(LOOKS + Duration::from_secs(2), third).await.expect("it goes by itself").unwrap();
        // One that gave up leaves no place behind it.
        let mut gone = Box::pin(enter(&q, "a1"));
        assert!(still_waits(&mut gone).await);
        drop(gone);
        drop((third, hangs));
        tokio::time::timeout(Duration::from_secs(1), enter(&q, "a1")).await.expect("nobody is before it").unwrap();
    }

    /// Whoever may set no rule for everybody files their sessions as they like, and leaves no quota of another's by it.
    #[tokio::test]
    async fn a_label_takes_a_session_out_of_no_quota_but_by_somebody_who_decides() {
        use crate::labels::{People, Rule, Setter};
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        // Everything is ana's but the account `work`, which the owner has.
        let whose: Whose = Arc::new(|_, of| if of == "account:work" { "owner" } else { "ana" }.into());
        db.knows(People { whose: whose.clone(), decides: Arc::new(|person| person == "owner") });
        for id in ["a1", "a2"] {
            session(&db, id, "a").await;
        }
        let q = Quotas::load(db.clone(), Live::new(), whose).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 20.0)).await.unwrap();
        q.set(&quota("b", project("b"), Period::Day, 1000.0)).await.unwrap();
        q.set(&quota("none", Whom::Label("project".into(), None), Period::Day, 1000.0)).await.unwrap();
        let on_her_own = Quota { account: "anas".into(), ..quota("own", project("a"), Period::Day, 1.0) };
        q.set(&on_her_own).await.unwrap();
        answer(enter(&q, "a1").await.unwrap(), 10, 10, None).await;

        let (ana, owner) = (Setter::launcher("client:anas"), Setter::launcher("client:phone"));
        let named = |v: &str| HashMap::from([("project".to_string(), v.to_string())]);
        db.set_labels(&["a1"], &named("b"), &[], &ana, false).await.unwrap();
        assert_eq!([used(&q, "a").await, used(&q, "b").await, used(&q, "none").await], [20.0, 20.0, 0.0], "in both");
        assert!(enter(&q, "a1").await.is_err_and(|s| s.quota.id == "a"), "and held by the first");
        db.set_labels(&["a1"], &HashMap::new(), &["project".into()], &ana, false).await.unwrap();
        assert_eq!([used(&q, "a").await, used(&q, "none").await], [20.0, 20.0]);
        let rule = Rule {
            id: "mine".into(),
            person: "ana".into(),
            cwd: "/w".into(),
            labels: named("b").into_iter().collect(),
            ..Default::default()
        };
        db.set_rule(&rule, false).await.unwrap();
        assert!(enter(&q, "a1").await.is_err() && enter(&q, "a2").await.is_err());
        // On her account she may set the quota itself.
        let ask = |session| Ask { account: "anas", session, body: &[b'x'; 30], most: 90 };
        db.set_labels(&["a1"], &named("b"), &[], &ana, false).await.unwrap();
        assert!(q.enter(ask("a1"), |_| ()).await.unwrap().is_ok());
        // Who decides takes it out of one, also when the hub starts anew.
        db.set_labels(&["a1"], &named("b"), &[], &owner, true).await.unwrap();
        assert_eq!([used(&q, "a").await, used(&q, "b").await], [0.0, 20.0]);
        drop(enter(&q, "a1").await.unwrap());
        // One that is deleted is counted as it was.
        db.set_labels(&["a1"], &named("a"), &[], &owner, true).await.unwrap();
        db.set_labels(&["a1"], &named("b"), &[], &ana, false).await.unwrap();
        let node = db.register_node("mac", "0", 1).await.unwrap().0;
        db.delete_session(&node, "a1", 9).await.unwrap();
        assert_eq!([used(&q, "a").await, used(&q, "b").await], [20.0, 20.0]);
    }

    /// Raised or taken away it lets those go that it held.
    #[tokio::test]
    async fn a_quota_that_is_raised_lets_go_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        let q = load(db.clone()).await.unwrap();
        assert!(
            q.enter(Ask { account: "work", session: "a1", body: b"", most: 1 }, |_| ())
                .await
                .unwrap()
                .unwrap()
                .is_none()
        );
        q.set(&quota("a", project("a"), Period::Day, 20.0)).await.unwrap();
        answer(enter(&q, "a1").await.unwrap(), 10, 10, None).await;
        assert!(enter(&q, "a1").await.is_err_and(|s| s.used == 20.0 && s.until_ms.is_some()));
        let mut only_warns = quota("a", project("a"), Period::Day, 20.0);
        only_warns.warns = true;
        q.set(&only_warns).await.unwrap();
        drop(enter(&q, "a1").await.unwrap());
        q.set(&quota("a", project("a"), Period::Day, 125.0)).await.unwrap();
        let first = enter(&q, "a1").await.unwrap();
        let mut second = Box::pin(enter(&q, "a1"));
        assert!(still_waits(&mut second).await);
        q.set(&quota("a", project("a"), Period::Day, 1000.0)).await.unwrap();
        drop(tokio::time::timeout(Duration::from_secs(1), second).await.expect("there is room").unwrap());
        drop(first);
        assert!(q.remove("a").await.unwrap() && !q.remove("a").await.unwrap() && !q.counts("work"));
    }

    /// The points of the window by whom they were used, before and after a restart, and what the session is by then.
    #[tokio::test]
    async fn the_points_are_the_same_after_a_restart_and_a_deleted_session_keeps_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        let node = session(&db, "a1", "a").await;
        session(&db, "b1", "b").await;
        let q = load(db.clone()).await.unwrap();
        for (id, whom) in [("a", project("a")), ("b", project("b")), ("none", Whom::Label("project".into(), None))] {
            q.set(&quota(id, whom, Period::SevenDay, 50.0)).await.unwrap();
        }
        let says = |pct: f64| {
            let resets = now_ms() / 1000 + 3600;
            Some(Windows {
                time_ms: 0,
                seven_day_pct: Some(pct),
                seven_day_resets_s: Some(resets),
                ..Default::default()
            })
        };
        // Four points of others, then three parts of one session's worth to one of the other's, and a rise after both.
        answer(enter(&q, "a1").await.unwrap(), 0, 30, says(4.0)).await;
        answer(enter(&q, "b1").await.unwrap(), 0, 10, says(4.0)).await;
        answer(enter(&q, "").await.unwrap(), 0, 10, says(12.0)).await;
        answer(enter(&q, "a1").await.unwrap(), 0, 10, says(13.0)).await;
        let all = async |q: &Quotas| [used(q, "a").await, used(q, "b").await, used(q, "none").await];
        let is = all(&q).await;
        for (is, wanted) in is.iter().zip([6.0, 2.0, 1.0]) {
            assert!((is - wanted).abs() < 1e-9, "{is} for {wanted}");
        }
        let q = load(db.clone()).await.unwrap();
        assert_eq!(all(&q).await, is);
        // Two rows that say less and are not marked are no fall.
        for i in 0..2 {
            let row = Spent { id: 900 + i, began_ms: now_ms() + i, windows: says(1.0), ..Default::default() };
            db.write_spent("work", "", &row).await.unwrap();
        }
        assert_eq!(all(&load(db.clone()).await.unwrap()).await, is);
        // The provider gives back two thirds. One answer is not believed; the second is, by who asks after it too.
        answer(enter(&q, "").await.unwrap(), 0, 0, says(3.0)).await;
        assert_eq!(all(&q).await, is);
        let late = enter(&q, "").await.unwrap();
        answer(enter(&q, "").await.unwrap(), 0, 0, says(3.25)).await;
        let is = all(&q).await;
        for (is, wanted) in is.iter().zip([1.5, 0.5, 0.25]) {
            assert!((is - wanted).abs() < 1e-9, "{is} for {wanted}");
        }
        // What was sent before the fall says nothing of now, also when it is read off the record.
        answer(late, 0, 0, says(13.0)).await;
        assert_eq!(all(&q).await, is);
        let q = load(db.clone()).await.unwrap();
        assert_eq!(all(&q).await, is);
        let [week] = &q.windows(now_ms()).await.unwrap()[..] else { panic!() };
        let parts = week.sessions.iter().map(|(_, _, p)| p).sum::<f64>() + week.elsewhere;
        assert!((week.used - 3.25).abs() < 1e-9 && (parts - week.used).abs() < 1e-9, "{week:?}");
        let over =
            Session { id: "a1".into(), harness: "h".into(), started_ms: 1, ended_ms: Some(2), ..Default::default() };
        db.store_session(&node, &over).await.unwrap();
        db.delete_session(&node, "a1", 5).await.unwrap();
        assert!(db.session(&node, "a1").await.unwrap().is_none());
        assert_eq!(all(&q).await, is);
        assert_eq!(all(&load(db).await.unwrap()).await, is);
    }

    /// What a hub that is killed had begun to pass on counts as far as it had said.
    #[tokio::test]
    async fn a_killed_hub_has_counted_what_claude_was_told() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        let q = load(db.clone()).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 1000.0)).await.unwrap();
        let mut p = enter(&q, "a1").await.unwrap();
        p.head(true, stream, None).await;
        p.piece(begins(70).as_bytes()).await;
        assert_eq!(used(&q, "a").await, 70.0, "it is known while it is under way");
        // Nobody says that it is over.
        std::mem::forget(p);
        assert_eq!(used(&load(db).await.unwrap(), "a").await, 70.0);
    }

    #[test]
    fn a_push_says_what_was_used_of_the_window_and_no_part_of_the_quota() {
        let says = |whom, period, used, most, warns| {
            let quota = Quota { warns, ..quota("q", whom, period, most) };
            Stand { quota, used, until_ms: None }.told(false)
        };
        let week = says(project("demo"), Period::SevenDay, 24.6, 30.0, false);
        assert_eq!(week.0, "the project demo has used 24% of work's week, may use 30%");
        let none = says(Whom::Label("project".into(), None), Period::Day, 1_700_000.4, 2_000_000.0, true);
        assert_eq!(
            none.0,
            "sessions without a project have used 1,700,000 of work's fresh tokens today, may use 2,000,000"
        );
        assert_eq!(none.1, "It only warns, and goes on then.");
    }

    /// Ten that the agents of one session ask for do not go before the one of another; and each session's go in the
    /// order in which they came.
    #[tokio::test]
    async fn sessions_take_turns() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "agents", "a").await;
        session(&db, "mine", "a").await;
        let q = load(db).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 150.0)).await.unwrap();
        let first = enter(&q, "agents").await.unwrap();
        let (gone, mut went) = tokio::sync::mpsc::unbounded_channel();
        let mut all = tokio::task::JoinSet::new();
        for name in ["agents 1", "agents 2", "agents 3", "mine 1", "mine 2"] {
            let (all_of, gone) = (q.clone(), gone.clone());
            all.spawn(async move {
                let p = enter(&all_of, name.split(' ').next().unwrap()).await.unwrap();
                gone.send(name).unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
                answer(p, 1, 0, None).await;
            });
            // Each is in the line before the next one comes.
            while q.counted.lock().unwrap()["work"].waiting.len() < all.len() {
                tokio::task::yield_now().await;
            }
        }
        answer(first, 1, 0, None).await;
        all.join_all().await;
        drop(gone);
        let mut order = Vec::new();
        while let Some(name) = went.recv().await {
            order.push(name);
        }
        // The agents' session was let in last, before anybody waited.
        assert_eq!(order, ["mine 1", "agents 1", "mine 2", "agents 2", "agents 3"]);
    }

    /// Claude hangs up after three minutes and asks for the same again: it has its place in the line, and one place.
    #[tokio::test]
    async fn a_request_that_is_made_again_has_its_place_still() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        let q = load(db).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 150.0)).await.unwrap();
        let ask = |body: &'static [u8]| {
            let q = q.clone();
            Box::pin(async move {
                q.enter(Ask { account: "work", session: "a1", body, most: 100 }, |_| ())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap()
            })
        };
        let places = || q.counted.lock().unwrap()["work"].waiting.keys().copied().collect::<Vec<_>>();
        // Until that many stand in the line: the record is read first, which takes its time on a busy machine.
        let in_line = async |f: &mut std::pin::Pin<Box<_>>, n: usize| {
            for _ in 0..150 {
                assert!(still_waits(f).await);
                if places().len() == n {
                    return;
                }
            }
            panic!("it never came into the line: {:?}", places());
        };
        let first = ask(b"first").await;
        let (mut second, mut third) = (ask(b"second"), ask(b"third"));
        in_line(&mut second, 1).await;
        in_line(&mut third, 2).await;
        let before = places();
        drop(second);
        assert_eq!(places(), before[1..], "it is gone from the line at once");
        let (mut other, mut second) = (ask(b"another"), ask(b"second"));
        in_line(&mut other, 2).await;
        in_line(&mut second, 3).await;
        assert_eq!(places()[..2], before[..], "and back in its place");
        answer(first, 1, 0, None).await;
        answer(second.await, 1, 0, None).await;
        answer(third.await, 1, 0, None).await;
        other.await;
    }

    /// One that hung, and one that could not be read, count what their transcript tells of them: once, for the hub that
    /// runs and for the next.
    #[tokio::test]
    async fn what_an_answer_did_not_say_its_transcript_does_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        let node = session(&db, "a1", "a").await;
        let q = load(db.clone()).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 100_000.0)).await.unwrap();
        for (id, encoding) in [("req_hung", ""), ("req_strange", "br"), ("req_whole", "")] {
            let mut p = enter(&q, "a1").await.unwrap();
            let of = move |h: &str| match h {
                "request-id" => id.to_string(),
                "content-encoding" => encoding.to_string(),
                h => stream(h),
            };
            p.head(true, of, None).await;
            p.piece(begins(100).as_bytes()).await;
            if id == "req_whole" {
                p.piece(ends(7).as_bytes()).await;
            }
            p.end().await;
        }
        assert_eq!((used(&q, "a").await, q.unread()), (207.0, vec![("work".to_string(), 1)]));
        q.settle().await.unwrap();
        assert_eq!(used(&q, "a").await, 207.0, "nobody has told of them yet");
        for (id, output) in [("req_hung", 40), ("req_strange", 50), ("req_whole", 7)] {
            sqlx::query(
                "INSERT INTO usage_messages (node_id, session_id, message_id, seq, time_ms, model, effort, agent, input, output,
                     cache_read, cache_write, tool_uses, request_id)
                 VALUES (?1, 'a1', ?2, 1, ?3, 'claude-opus-5-6', '', '', 100, ?4, 0, 0, 0, ?2)",
            )
            .bind(&node)
            .bind(id)
            .bind(now_ms())
            .bind(output)
            .execute(&db.pool)
            .await
            .unwrap();
        }
        for _ in 0..2 {
            q.settle().await.unwrap();
            assert_eq!((used(&q, "a").await, q.unread()), (397.0, Vec::new()));
        }
        let next = load(db).await.unwrap();
        next.settle().await.unwrap();
        assert_eq!((used(&next, "a").await, next.unread()), (397.0, Vec::new()));
    }

    /// The first quota of an account begins from the transcripts, and one that comes after a while without takes the gap.
    #[tokio::test]
    async fn a_new_quota_begins_from_what_was_told_and_counts_nothing_twice() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        let node = session(&db, "a1", "a").await;
        let told = async |id: &str, ago_ms: i64, account: &str| {
            sqlx::query(
                "INSERT INTO usage_messages (node_id, session_id, message_id, seq, time_ms, model, effort, agent, input, output,
                     cache_read, cache_write, tool_uses, request_id, account)
                 VALUES (?1, 'a1', ?2, 1, ?3, 'claude-opus-5-6', '', '', 10, 0, 9999, 0, 0, ?2, ?4)",
            )
            .bind(&node)
            .bind(id)
            .bind(now_ms() - ago_ms)
            .bind(account)
            .execute(&db.pool)
            .await
            .unwrap();
        };
        told("m1", 5000, "work").await;
        told("m2", 4000, "home").await;
        told("m3", 40 * 24 * 3_600_000, "work").await;
        let q = load(db.clone()).await.unwrap();
        let a = quota("a", project("a"), Period::Month, 100_000.0);
        // Not in the first seconds of a month, when what was told is of the one before.
        q.set(&a).await.unwrap();
        assert_eq!(used(&q, "a").await, 10.0);
        answer(enter(&q, "a1").await.unwrap(), 5, 0, None).await;
        q.remove("a").await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        told("m4", 0, "work").await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        q.set(&a).await.unwrap();
        assert_eq!(used(&q, "a").await, 25.0);
        q.set(&quota("b", project("b"), Period::Month, 1.0)).await.unwrap();
        assert_eq!(used(&q, "a").await, 25.0);
    }
}
