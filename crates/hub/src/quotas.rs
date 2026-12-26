//! Quotas on an account (ADR-0111): who may use how much of it, what they have used, and who has room for one more
//! answer. Of an account with a quota every answer is counted, whoever's it is, as the relay passes it on; of any other
//! none is read.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use sqlx::Row;
use tokio::sync::Notify;

use crate::accounts::Windows;
use crate::db::Db;
use crate::node_service::now_ms;
use crate::spent::{Reader, Usage, Window};

const FIVE_HOURS_S: i64 = 5 * 3600;
const SEVEN_DAYS_S: i64 = 7 * 24 * 3600;

/// What an answer under way may still take of a window, in points: ten times what one took on average.
const POINTS_HELD: [f64; 2] = [0.5, 0.1];

/// An answer of which nothing came for so long holds no room any more: it may never end.
const LAPSES: Duration = Duration::from_secs(120);

/// How often one that waits looks for itself, as nobody says that another's room has lapsed.
const LOOKS: Duration = Duration::from_secs(5);

/// How long what was used is of any quota's: a month, and a day.
const KEPT_MS: i64 = 32 * 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq)]
pub enum Whom {
    /// The sessions with this label; without a value those that have none of its key.
    Label(String, Option<String>),
    /// Those that a client launched.
    Client(String),
}

/// Whose a session is, for the count.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spender {
    pub labels: HashMap<String, String>,
    pub launched_by: String,
}

impl Whom {
    pub fn counts(&self, s: &Spender) -> bool {
        match self {
            Self::Label(key, value) => s.labels.get(key) == value.as_ref(),
            Self::Client(name) => s.launched_by.strip_prefix("client:") == Some(name),
        }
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

    /// What a person reads when it is used up. The same for the whole of its period, as the same error is told once.
    pub fn words(&self) -> String {
        let Quota { account, whom, period, most, zone, .. } = &self.quota;
        let who = match whom {
            Whom::Label(key, Some(value)) => format!("the {key} {value}"),
            Whom::Label(key, None) => format!("sessions without a {key}"),
            Whom::Client(name) => format!("what {name} started"),
        };
        let how = match period {
            Period::FiveHour => format!("{most}% of the account {account} for these five hours"),
            Period::SevenDay => format!("{most}% of the account {account} for this week"),
            p => {
                let tokens = grouped(*most);
                let this = match p {
                    Period::Day => "today",
                    Period::Week => "this week",
                    _ => "this month",
                };
                format!("{tokens} fresh tokens of the account {account} for {this}")
            }
        };
        let anew = self.until_ms.and_then(|ms| {
            let at = Timestamp::from_millisecond(ms).ok()?.to_zoned(TimeZone::get(zone).ok()?);
            Some(format!("; it starts anew on {}", at.strftime("%a %-d %b %H:%M")))
        });
        let has = if matches!(whom, Whom::Label(_, None)) { "have used their" } else { "has used its" };
        format!("saarthi: {who} {has} {how}. An admin can raise it in saarthi{}.", anew.unwrap_or_default())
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
    /// Who waits for room, first come first served, each with the quotas it needs it in.
    waiting: BTreeMap<u64, Vec<String>>,
    freed: Arc<Notify>,
    /// No two things happen at the same time, so that they are read again in the order they had.
    clock_ms: i64,
    /// How many answers could not be read since the hub began.
    unread: u32,
}

/// Whether one more answer may go.
enum Room {
    Yes,
    /// Once one of those under way is over, or one that came before has gone.
    Wait,
    No(Box<Stand>),
}

impl Counted {
    fn tick(&mut self) -> i64 {
        self.clock_ms = (self.clock_ms + 1).max(now_ms());
        self.clock_ms
    }

    fn says(&mut self, w: &Windows) {
        for (i, (pct, resets_s, length_s)) in [
            (w.five_hour_pct, w.five_hour_resets_s, FIVE_HOURS_S),
            (w.seven_day_pct, w.seven_day_resets_s, SEVEN_DAYS_S),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(pct) = pct {
                self.windows[i].says(pct, resets_s, length_s);
            }
        }
    }

    fn ended(&mut self, session: &str, usage: &Usage, at_ms: i64) {
        self.answers.push((session.into(), at_ms, usage.fresh() as f64));
        self.windows.iter_mut().for_each(|w| w.ended(session, usage.worth(), at_ms));
    }

    fn stand(&self, q: &Quota, all: &HashMap<String, Spender>, at_ms: i64) -> Result<Stand> {
        let nobody = Spender::default();
        let its = |session: &str| q.whom.counts(all.get(session).unwrap_or(&nobody));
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
    fn room(
        &self,
        session: &str,
        tokens: f64,
        all: &HashMap<String, Spender>,
        ticket: Option<u64>,
        at_ms: i64,
    ) -> Result<Room> {
        let nobody = Spender::default();
        let (mut wait, me) = (false, all.get(session).unwrap_or(&nobody));
        for q in self.quotas.iter().filter(|q| !q.warns && q.whom.counts(me)) {
            let stand = self.stand(q, all, at_ms)?;
            if stand.is_spent() {
                return Ok(Room::No(Box::new(stand)));
            }
            let others: Vec<&UnderWay> = self
                .under_way
                .values()
                .filter(|u| u.heard.elapsed() < LAPSES && q.whom.counts(all.get(&u.session).unwrap_or(&nobody)))
                .collect();
            let held = match q.period.window() {
                Some(i) => (others.len() + 1) as f64 * POINTS_HELD[i],
                None => others.iter().map(|u| u.may_come).sum::<f64>() + tokens,
            };
            let before = |(n, of): (&u64, &Vec<String>)| ticket.is_none_or(|t| *n < t) && of.contains(&q.id);
            wait |= (!others.is_empty() && stand.used + held > q.most) || self.waiting.iter().any(before);
        }
        Ok(if wait { Room::Wait } else { Room::Yes })
    }
}

/// The accounts that have a quota, and what went through each.
pub struct Quotas {
    db: Db,
    counted: Mutex<HashMap<String, Counted>>,
    /// Held while the quotas are changed, from what is read for it to what is in force.
    changing: tokio::sync::Mutex<()>,
    tickets: std::sync::atomic::AtomicU64,
}

/// What the relay is about to pass on.
pub struct Ask<'a> {
    pub account: &'a str,
    pub session: &'a str,
    /// The bytes of the request, and the most tokens that it lets the answer have.
    pub bytes: usize,
    pub most: u64,
}

/// Its place among those that wait, given up when it goes.
struct Ticket<'a>(&'a Quotas, &'a str, u64);

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        if let Some(c) = self.0.counted.lock().expect("not poisoned").get_mut(self.1) {
            c.waiting.remove(&self.2);
            c.freed.notify_waiters();
        }
    }
}

impl Quotas {
    /// Those of the record, with all that was used.
    pub async fn load(db: Db) -> Result<Arc<Self>> {
        let this = Self { db, counted: Default::default(), changing: Default::default(), tickets: Default::default() };
        let mut accounts: Vec<String> = this.db.quotas().await?.into_iter().map(|q| q.account).collect();
        accounts.sort();
        accounts.dedup();
        for account in accounts {
            this.read_again(&account).await?;
        }
        Ok(Arc::new(this))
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

    /// Whether the answers of an account are counted.
    pub fn counts(&self, account: &str) -> bool {
        self.counted.lock().expect("not poisoned").contains_key(account)
    }

    /// How every quota stands.
    pub async fn stand(&self, at_ms: i64) -> Result<Vec<Stand>> {
        let all = self.db.spenders().await?;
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

    /// The quota that is used up for a session that would be this one's, if one is.
    pub async fn spent_for(&self, account: &str, whose: &Spender) -> Result<Option<Stand>> {
        if !self.counts(account) {
            return Ok(None);
        }
        let mut all = self.stand(now_ms()).await?;
        all.retain(|s| s.quota.account == account && !s.quota.warns && s.is_spent() && s.quota.whom.counts(whose));
        Ok(all.into_iter().next())
    }

    /// Lets an answer go once it has room, or says which quota is used up. None for an account that has no quota.
    pub async fn enter(self: &Arc<Self>, ask: Ask<'_>) -> Result<Result<Option<Passing>, Box<Stand>>> {
        // A token is seldom less than three bytes.
        let tokens = (ask.bytes / 3) as f64 + ask.most as f64;
        let mut ticket: Option<Ticket> = None;
        loop {
            let Some(freed) = self.counted.lock().expect("not poisoned").get(ask.account).map(|c| c.freed.clone())
            else {
                return Ok(Ok(None));
            };
            let told = freed.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            let all = self.db.spenders().await?;
            {
                let mut counted = self.counted.lock().expect("not poisoned");
                let Some(c) = counted.get_mut(ask.account) else { return Ok(Ok(None)) };
                match c.room(ask.session, tokens, &all, ticket.as_ref().map(|t| t.2), now_ms())? {
                    Room::No(stand) => return Ok(Err(stand)),
                    Room::Yes => {
                        let id = self.tickets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let session = ask.session.to_string();
                        let way = UnderWay { session, said: 0.0, may_come: tokens, heard: Instant::now() };
                        c.under_way.insert(id, way);
                        drop(counted);
                        return Ok(Ok(Some(Passing {
                            quotas: self.clone(),
                            account: ask.account.into(),
                            session: ask.session.into(),
                            id,
                            most: ask.most,
                            row: Default::default(),
                            reader: None,
                            costs: false,
                            over: false,
                        })));
                    }
                    Room::Wait if ticket.is_none() => {
                        let me = all.get(ask.session).cloned().unwrap_or_default();
                        let of = c.quotas.iter().filter(|q| !q.warns && q.whom.counts(&me)).map(|q| q.id.clone());
                        let n = self.tickets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        c.waiting.insert(n, of.collect());
                        ticket = Some(Ticket(self, ask.account, n));
                    }
                    Room::Wait => {}
                }
            }
            let _ = tokio::time::timeout(LOOKS, told).await;
        }
    }
}

/// A row of `spent`.
#[derive(Debug, Clone, Default)]
struct Spent {
    id: Option<i64>,
    began_ms: i64,
    ended_ms: Option<i64>,
    windows: Option<Windows>,
    usage: Usage,
    unread: bool,
}

/// An answer on its way through the relay. Dropped before its end it was broken off, and counts what it had said.
pub struct Passing {
    quotas: Arc<Quotas>,
    account: String,
    session: String,
    id: u64,
    most: u64,
    row: Spent,
    reader: Option<Reader>,
    /// The API took the request, so it costs something.
    costs: bool,
    over: bool,
}

impl Passing {
    fn with<T>(&self, f: impl FnOnce(&mut Counted) -> T) -> Option<T> {
        self.quotas.counted.lock().expect("not poisoned").get_mut(&self.account).map(f)
    }

    /// Its headers came.
    pub async fn head(&mut self, took: bool, kind: &str, encoding: &str, windows: Option<Windows>) {
        (self.costs, self.reader) = (took, Some(Reader::new(kind, encoding)));
        self.row.windows = windows.clone();
        self.row.began_ms = self
            .with(|c| {
                if let Some(w) = &windows {
                    c.says(w);
                }
                if let Some(u) = c.under_way.get_mut(&self.id) {
                    u.heard = Instant::now();
                }
                c.tick()
            })
            .unwrap_or_else(now_ms);
        if windows.is_some() {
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
        if self.close() {
            self.write().await;
        }
    }

    /// Gives its room back and counts it; whether there is something to write down.
    fn close(&mut self) -> bool {
        if std::mem::replace(&mut self.over, true) {
            return false;
        }
        let usage = self.reader.as_mut().and_then(|r| r.end().cloned());
        self.row.unread = self.costs && usage.is_none();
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
        self.row.id.is_some() || self.row.unread || self.row.usage != Usage::default()
    }

    async fn write(&mut self) {
        match self.quotas.db.write_spent(&self.account, &self.session, &self.row).await {
            Ok(id) => self.row.id = Some(id),
            Err(e) => {
                tracing::error!(error = %format!("{e:#}"), "what an answer used is not written down: a restart of the hub would forget it")
            }
        }
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        if self.close() {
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

impl Db {
    pub async fn quotas(&self) -> Result<Vec<Quota>> {
        let rows = sqlx::query("SELECT * FROM quotas ORDER BY account, id").fetch_all(&self.pool).await?;
        rows.iter()
            .map(|r| {
                let (label, period): (String, String) = (r.get("label"), r.get("period"));
                Ok(Quota {
                    id: r.get("id"),
                    account: r.get("account"),
                    whom: match label.is_empty() {
                        true => Whom::Client(r.get("client")),
                        false => Whom::Label(label, r.get("value")),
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
            Whom::Label(key, value) => (key.as_str(), value.as_deref(), ""),
            Whom::Client(name) => ("", None, name.as_str()),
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

    /// Whose each session is, with those that a start is on its way to and those that were deleted.
    async fn spenders(&self) -> Result<HashMap<String, Spender>> {
        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT session_id, labels, launched_by FROM spenders
             UNION ALL SELECT session_id, labels, launched_by FROM launches
             UNION ALL SELECT id, labels, launched_by FROM sessions",
        )
        .fetch_all(&self.pool)
        .await?;
        let of = |(id, labels, launched_by): (String, String, String)| {
            (id, Spender { labels: serde_json::from_str(&labels).unwrap_or_default(), launched_by })
        };
        Ok(rows.into_iter().map(of).collect())
    }

    async fn write_spent(&self, account: &str, session: &str, s: &Spent) -> Result<i64> {
        let [input, output, read, written, hour] = s.usage.tokens.map(|n| n as i64);
        let w = s.windows.clone().unwrap_or_default();
        Ok(sqlx::query_scalar(
            "INSERT INTO spent (id, account, session_id, model, began_ms, ended_ms, input, output, cache_read, cache_write,
                 cache_write_1h, unread, five_hour_pct, five_hour_resets_s, seven_day_pct, seven_day_resets_s)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT (id) DO UPDATE SET model = excluded.model, ended_ms = excluded.ended_ms, input = excluded.input,
                 output = excluded.output, cache_read = excluded.cache_read, cache_write = excluded.cache_write,
                 cache_write_1h = excluded.cache_write_1h, unread = excluded.unread
             RETURNING id",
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
        .bind(w.five_hour_pct)
        .bind(w.five_hour_resets_s)
        .bind(w.seven_day_pct)
        .bind(w.seven_day_resets_s)
        .fetch_one(&self.pool)
        .await?)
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
                c.says(&Windows {
                    time_ms: at,
                    five_hour_pct: r.get("five_hour_pct"),
                    five_hour_resets_s: r.get("five_hour_resets_s"),
                    seven_day_pct: r.get("seven_day_pct"),
                    seven_day_resets_s: r.get("seven_day_resets_s"),
                });
                continue;
            }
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
                "INSERT INTO spent (account, session_id, told, model, began_ms, ended_ms, input, output, cache_read,
                     cache_write, cache_write_1h)
                 VALUES (?1, ?2, 1, ?3, ?4, ?4, ?5, ?6, ?7, ?8, ?9)",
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
            "INSERT INTO spent (account, session_id, told, began_ms, ended_ms, five_hour_pct, five_hour_resets_s,
                 seven_day_pct, seven_day_resets_s)
             SELECT account, '', 1, time_ms, time_ms, iif(window = 'five_hour', pct, NULL),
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
        let s = Session { id: id.into(), harness: "h".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        node
    }

    /// An answer that may take up to a hundred tokens.
    async fn enter(q: &Arc<Quotas>, session: &str) -> Result<Passing, Box<Stand>> {
        let ask = Ask { account: "work", session, bytes: 30, most: 90 };
        q.enter(ask).await.unwrap().map(|p| p.expect("the account has a quota"))
    }

    fn begins(input: u64) -> String {
        let usage = serde_json::json!({"input_tokens": input, "output_tokens": 0});
        let message = serde_json::json!({"model": "claude-opus-5-6", "usage": usage});
        format!("data: {}\n\n", serde_json::json!({"type": "message_start", "message": message}))
    }

    fn ends(output: u64) -> String {
        format!("data: {}\n\n", serde_json::json!({"type": "message_delta", "usage": {"output_tokens": output}}))
    }

    async fn answer(mut p: Passing, input: u64, output: u64, windows: Option<Windows>) {
        p.head(true, "text/event-stream", "", windows).await;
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
        let s = Spender { labels: [("project".into(), "a".into())].into(), launched_by: "client:phone".into() };
        assert!(project("a").counts(&s) && !project("b").counts(&s));
        let without = Whom::Label("project".into(), None);
        assert!(!without.counts(&s) && without.counts(&Spender::default()));
        assert!(Whom::Client("phone".into()).counts(&s) && !Whom::Client("ctl".into()).counts(&s));
        let node = Spender { launched_by: "node:phone".into(), ..Default::default() };
        assert!(!Whom::Client("phone".into()).counts(&node), "a machine of that name is no client");
    }

    /// However many ask at once, what goes over is less than one answer; and all is counted, by the next hub too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_crowd_does_not_get_past_a_quota() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        for (id, of) in [("a1", "a"), ("a2", "a"), ("b1", "b")] {
            session(&db, id, of).await;
        }
        let q = Quotas::load(db.clone()).await.unwrap();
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
        assert_eq!(used(&Quotas::load(db).await.unwrap(), "a").await, now);
    }

    #[tokio::test]
    async fn near_the_end_they_take_turns_and_one_that_hangs_holds_nobody_up_for_long() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        session(&db, "b1", "b").await;
        let q = Quotas::load(db).await.unwrap();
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

    /// Raised or taken away it lets those go that it held.
    #[tokio::test]
    async fn a_quota_that_is_raised_lets_go_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        let q = Quotas::load(db.clone()).await.unwrap();
        assert!(q.enter(Ask { account: "work", session: "a1", bytes: 1, most: 1 }).await.unwrap().unwrap().is_none());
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
        let q = Quotas::load(db.clone()).await.unwrap();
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
        assert_eq!(all(&Quotas::load(db.clone()).await.unwrap()).await, is);
        let over =
            Session { id: "a1".into(), harness: "h".into(), started_ms: 1, ended_ms: Some(2), ..Default::default() };
        db.store_session(&node, &over).await.unwrap();
        db.delete_session(&node, "a1", 5).await.unwrap();
        assert!(db.session(&node, "a1").await.unwrap().is_none());
        assert_eq!(all(&q).await, is);
        assert_eq!(all(&Quotas::load(db).await.unwrap()).await, is);
    }

    /// What a hub that is killed had begun to pass on counts as far as it had said.
    #[tokio::test]
    async fn a_killed_hub_has_counted_what_claude_was_told() {
        let dir = tempfile::tempdir().unwrap();
        let db = db(&dir).await;
        session(&db, "a1", "a").await;
        let q = Quotas::load(db.clone()).await.unwrap();
        q.set(&quota("a", project("a"), Period::Day, 1000.0)).await.unwrap();
        let mut p = enter(&q, "a1").await.unwrap();
        p.head(true, "text/event-stream", "", None).await;
        p.piece(begins(70).as_bytes()).await;
        assert_eq!(used(&q, "a").await, 70.0, "it is known while it is under way");
        // Nobody says that it is over.
        std::mem::forget(p);
        assert_eq!(used(&Quotas::load(db).await.unwrap(), "a").await, 70.0);
    }
}
