//! Whatever happens in a session and whenever the hub hears of it, a person is told of each thing they asked for
//! once: when nothing works on it any more, if it took a minute or failed. Stories are made at random and lived through
//! second by second; what is to be told is worked out here from what truly happened, by the rules as ADR-0104 says
//! them, and what the hub tells is read off its notifications. A few are the same each time, and a few are new.
//! `STORIES=5000 cargo test -p saarthi-hub --test told_once` lives through as many new ones, `SEED=` one again.

use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::fact::SILENT_MS;
use saarthi_hub::db::Db;
use saarthi_hub::notify::Notifier;
use saarthi_hub::record::Arrival;
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{
    Agent, AgentState, AtWork, Ended, Event, Fact, From, Item, Message, Reason, Role, State, Turn, fact::Body,
};

const SECOND: i64 = 1_000;
const MINUTE: i64 = 60 * SECOND;
/// How often the hub looks, and how long it gives a session to go on by itself.
const LOOK: i64 = 10 * SECOND;
const GRACE: i64 = 10 * SECOND;

/// What an error says; the same comes again more often than not.
const ERRORS: [&str; 4] = ["limit", "limit", "limit", "overloaded"];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % sides
    }
    fn between(&mut self, from: i64, to: i64) -> i64 {
        from + self.roll(((to - from) / SECOND) as u64) as i64 * SECOND
    }
}

/// What truly goes on in the session.
#[derive(Default)]
struct Truth {
    /// Until when its turn runs and how that ends.
    turn: Option<(i64, Reason)>,
    /// Each agent at work, until when, and what its end is: a report, nothing that begins a turn, or lost.
    agents: Vec<(String, i64, End)>,
    reports: Vec<(String, AgentState)>,
    /// When the earliest thing was asked that is not over.
    asked: Option<i64>,
    /// The error that failed the last turns, since something worked; and whether it is sure that the hub has it so.
    failing: Option<(&'static str, bool)>,
    /// What an error of the turn that runs, or of the last, says.
    error: &'static str,
    /// How the last turn ended, and when the last agent was done since, if one was.
    last: Option<Reason>,
    left: Option<i64>,
    /// The agents that fell silent since the hub looked: it calls none silent before it did.
    fell: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    Report,
    Limit,
    Stopped,
    Lost,
}

/// What a person is to be told: from when on, by when at the latest, and whether it failed. `apart` when the hub
/// heard all of it as it happened, so that it is not told with something else.
#[derive(Debug, Clone, PartialEq)]
struct Owed {
    from: i64,
    by: i64,
    failed: bool,
    apart: bool,
    /// The session was killed before the hub had heard of all of it: it may be told or not.
    may: bool,
}

struct Lived {
    db: Db,
    node: String,
    notifier: Arc<Notifier>,
    held: saarthi_hub::notify::Held,
    told: Vec<(i64, bool)>,
}

impl Lived {
    fn notifier(db: &Db) -> Arc<Notifier> {
        Arc::new(Notifier::new(None, db.clone(), Vec::new()).quiet(Duration::ZERO, Duration::from_secs(60)))
    }

    async fn new(db: &Db, node: &str, id: &str) -> Self {
        let notifier = Self::notifier(db);
        let this = Self { db: db.clone(), node: node.into(), held: notifier.hold("c"), notifier, told: Vec::new() };
        this.session(id, None).await;
        this
    }

    async fn session(&self, id: &str, ended_ms: Option<i64>) {
        let s = Session { id: id.into(), harness: "h".into(), started_ms: 1, ended_ms, ..Default::default() };
        self.db.store_session(&self.node, &s).await.unwrap();
    }

    fn read(&mut self, now: i64) {
        while let Ok(m) = self.held.messages.try_recv() {
            self.told.push((now, m.body.contains("turn failed")));
        }
    }

    async fn hear(&mut self, id: &str, said: Vec<(i64, Body)>, now: i64) {
        let arrival = |(time_ms, body)| {
            let facts = vec![Fact { body: Some(body) }];
            Arrival { event: Event { session: id.into(), time_ms, facts, ..Default::default() }, ..Default::default() }
        };
        for s in self.db.ingest(&self.node, said.into_iter().map(arrival).collect()).await.unwrap() {
            if s.turn_began_ms.is_some() {
                self.notifier.finished(id, now).await.unwrap();
            }
        }
        self.read(now);
    }

    async fn look(&mut self, now: i64) {
        self.db.fall_silent(now).await.unwrap();
        self.notifier.look(now).await.unwrap();
        self.read(now);
    }
}

fn says(id: String, from: Option<From>, joined: bool, parent: &str) -> Body {
    let message = from.map(|from| Message { from: from.into(), agent: "a".into(), report: from == From::Agent });
    let role = if message.is_some() { Role::Message } else { Role::User }.into();
    Body::Item(Item { id, role, text: "x".into(), message, joined, parent: parent.into(), ..Default::default() })
}

/// Lives through one story, and gives what was told and what was to be.
async fn live(db: &Db, node: &str, id: &str, dice: &mut Dice) -> (Vec<(i64, bool)>, Vec<Owed>, Vec<String>) {
    let mut hub = Lived::new(db, node, id).await;
    // From now on, so that nothing is late by the hub's own clock but what it is not told of in time.
    let start = saarthi_node::outbox::now_ms() / LOOK * LOOK;
    let end = start + 2 * 3_600_000;
    let (mut truth, mut owed, mut did) = (Truth::default(), Vec::new(), Vec::new());
    // What was said and not heard yet; since when the hub hears, unless it does not.
    let (mut unheard, mut away_until) = (Vec::<(i64, Body)>::new(), None::<i64>);
    db.hears(node, Some(start));
    let (mut turns, mut agents, mut words) = (0, 0, 0);
    let mut next = start + SECOND;
    let (mut now, mut stop) = (start, end + 15 * MINUTE + SILENT_MS);
    while now < stop {
        now += SECOND;
        let mut said: Vec<(i64, Body)> = Vec::new();
        let at = |s: i64| (s - start) / SECOND;
        let begin = |said: &mut Vec<(i64, Body)>,
                     turns: &mut i32,
                     words: &mut i32,
                     from: Option<From>,
                     by: Option<(String, AgentState)>| {
            (*turns, *words) = (*turns + 1, *words + 1);
            said.push((now, Body::Turn(Turn { id: format!("t{turns}"), ended: None })));
            let word = format!("w{words}");
            match by {
                Some((agent, state)) => {
                    said.push((
                        now,
                        Body::Agent(Agent { id: agent, state: state.into(), since_ms: now, ..Default::default() }),
                    ));
                    if state == AgentState::Done {
                        said.push((now, says(word, Some(From::Agent), false, "")));
                    }
                }
                // A shell's end is a notice.
                None if from == Some(From::Unspecified) => said.push((
                    now,
                    Body::Item(Item { id: word, role: Role::Notice.into(), text: "x".into(), ..Default::default() }),
                )),
                None => said.push((now, says(word, from, false, ""))),
            }
        };

        // Nobody works on it any more: whatever was asked is over, at once with a turn, and a moment after an agent,
        // whose end may begin a turn. One whose end was lost is waited for until it has been silent for long.
        // `unlisted`, when the last report is on its way and the hook at the turn's end did not list its agent.
        let settle = |truth: &mut Truth, owed: &mut Vec<Owed>, did: &mut Vec<String>, unlisted: bool| {
            let idle = truth.turn.is_none() && truth.agents.is_empty() && (truth.reports.is_empty() || unlisted);
            if !idle || truth.left.is_some_and(|at| now < at + GRACE) {
                return;
            }
            let Some(last) = truth.last.take() else { return };
            let until = truth.left.unwrap_or(now);
            // One error is told of once, until something works again.
            let (failed, asked, may) = match (last, truth.asked) {
                (Reason::Done, asked) => {
                    truth.failing = None;
                    (false, asked.filter(|asked| until - asked >= MINUTE), false)
                }
                (Reason::Error, Some(asked)) => {
                    let had = truth.failing.replace((truth.error, true)).filter(|f| f.0 == truth.error);
                    (true, (had != Some((truth.error, true))).then_some(asked), had.is_some())
                }
                _ => (false, None, false),
            };
            if let Some(asked) = asked {
                let (heard, apart) = (away_until.unwrap_or(now), away_until.is_none());
                owed.push(Owed { from: now, by: heard + GRACE + LOOK, failed, apart, may });
                did.push(format!("{} asked at {} is over: to be told, failed {failed}", at(now), at(asked)));
            }
            (truth.asked, truth.left) = (None, None);
        };

        // What was at work comes to its end.
        let over: Vec<_> = truth.agents.iter().filter(|a| a.1 <= now).cloned().collect();
        truth.agents.retain(|a| a.1 > now);
        for (agent, _, how) in over {
            did.push(format!("{} {agent} ends: {how:?}", at(now)));
            match how {
                End::Report => truth.reports.push((agent, AgentState::Done)),
                End::Limit => truth.reports.push((agent, AgentState::Failed)),
                End::Stopped => said.push((
                    now,
                    Body::Agent(Agent {
                        id: agent,
                        state: AgentState::Stopped.into(),
                        since_ms: now,
                        ..Default::default()
                    }),
                )),
                // Nobody hears of it, so it counts as at work for as long as one can be silent: see below.
                End::Lost => truth.fell.push(agent),
            }
            truth.left = Some(now);
        }
        if let Some((_, reason)) = truth.turn.filter(|t| t.0 <= now) {
            truth.turn = None;
            let unlisted = !truth.reports.is_empty() && dice.roll(2) == 0;
            let on_its_way = truth.reports.iter().filter(|_| !unlisted).map(|r| r.0.clone());
            let ids: Vec<String> = truth.agents.iter().map(|a| a.0.clone()).chain(on_its_way).collect();
            said.push((now, Body::AtWork(AtWork { agents: ids })));
            // That was a word of each.
            for a in truth.agents.iter_mut().filter(|a| a.2 == End::Lost) {
                a.1 = a.1.max(now + SILENT_MS);
            }
            let ended = Ended { reason: reason.into(), error: truth.error.into(), ..Default::default() };
            said.push((now, Body::Turn(Turn { id: format!("t{turns}"), ended: Some(ended) })));
            did.push(format!("{} turn {turns} ends: {reason:?}", at(now)));
            (truth.last, truth.left) = (Some(reason), None);
            truth.fell.clear();
            settle(&mut truth, &mut owed, &mut did, unlisted);
        }
        // An agent's report begins a turn as soon as none runs, and is of what was asked before.
        if truth.turn.is_none() && !truth.reports.is_empty() {
            let by = truth.reports.remove(0);
            let (reason, mut long) = match by.1 {
                AgentState::Failed => (Reason::Error, SECOND),
                _ => (Reason::Done, dice.between(SECOND, 3 * MINUTE)),
            };
            // Of what was told of, so that only what somebody asks meanwhile is new.
            if truth.asked.is_none() && reason == Reason::Done && dice.roll(2) == 0 {
                long += 2 * MINUTE;
                next = next.min(now + 5 * SECOND);
            }
            truth.turn = Some((now + long, reason));
            truth.error = ERRORS[dice.roll(4) as usize];
            did.push(format!("{} {} begins turn {}", at(now), by.0, turns + 1));
            begin(&mut said, &mut turns, &mut words, None, Some(by));
        }

        settle(&mut truth, &mut owed, &mut did, false);

        // Something new happens.
        if now >= next && now < end {
            next = now
                + if dice.roll(3) == 0 { dice.between(SECOND, 20 * SECOND) } else { dice.between(SECOND, 15 * MINUTE) };
            let reason = [Reason::Done, Reason::Done, Reason::Done, Reason::Done, Reason::Error, Reason::Interrupted]
                [dice.roll(6) as usize];
            match dice.roll(12) {
                0..=4 if truth.turn.is_none() => {
                    let from = [None, None, Some(From::Session), Some(From::Unspecified)][dice.roll(4) as usize];
                    let long = if dice.roll(2) == 0 {
                        dice.between(SECOND, 50 * SECOND)
                    } else {
                        dice.between(MINUTE, 9 * MINUTE)
                    };
                    begin(&mut said, &mut turns, &mut words, from, None);
                    did.push(format!("{} turn {turns} begins for {long} ms: {from:?}", at(now)));
                    truth.turn = Some((now + long, reason));
                    truth.error = ERRORS[dice.roll(4) as usize];
                    truth.asked.get_or_insert(now);
                }
                0..=3 => {
                    words += 1;
                    let from = (dice.roll(3) == 0).then_some(From::Session);
                    said.push((now, says(format!("w{words}"), from, true, "")));
                    did.push(format!("{} something joins turn {turns}", at(now)));
                    truth.asked.get_or_insert(now);
                }
                5..=8 if truth.turn.is_some() => {
                    agents += 1;
                    let agent = format!("a{agents}");
                    let how = [End::Report, End::Report, End::Report, End::Limit, End::Stopped, End::Lost]
                        [dice.roll(6) as usize];
                    let mut until = now + dice.between(5 * SECOND, 15 * MINUTE);
                    if how == End::Lost {
                        // Heard of once more, and then never.
                        until = (now + SECOND).max(away_until.unwrap_or(0)) + SILENT_MS;
                    }
                    did.push(format!("{} {agent} begins until {}: {how:?}", at(now), at(until)));
                    said.push((
                        now,
                        Body::Agent(Agent {
                            id: agent.clone(),
                            state: AgentState::Working.into(),
                            since_ms: now,
                            ..Default::default()
                        }),
                    ));
                    said.push((now + SECOND, says(format!("{agent}-1"), Some(From::Parent), false, &agent)));
                    truth.agents.push((agent, until, how));
                }
                9 if dice.roll(3) == 0 => {
                    did.push(format!("{} the session is killed, and taken up again", at(now)));
                    if truth.turn.take().is_some() {
                        let killed = Ended { reason: Reason::Killed.into(), ..Default::default() };
                        said.push((now, Body::Turn(Turn { id: format!("t{turns}"), ended: Some(killed) })));
                    }
                    said.push((now, Body::State(State { ended_ms: Some(now), ..Default::default() })));
                    // What was not told by then is not any more, that it ended says enough; but the hub may hear of
                    // the one before the other.
                    let told = |o: &Owed| hub.told.iter().any(|t| t.0 >= o.from);
                    // An error that nobody was told of is new when it comes again.
                    let failing = match owed.iter().any(|o| o.failed && !told(o)) {
                        false => truth.failing,
                        true => truth.failing.filter(|_| away_until.is_some()).map(|(error, _)| (error, false)),
                    };
                    truth = Truth { failing, ..Truth::default() };
                    if away_until.is_none() {
                        owed.retain(told);
                    }
                    owed.iter_mut().filter(|o| !told(o)).for_each(|o| o.may = true);
                }
                10..=11 if away_until.is_none() => {
                    let long = dice.between(2 * SECOND, 40 * MINUTE);
                    let restarts = dice.roll(2) == 0;
                    did.push(format!("{} the hub hears nothing for {} s, restarts {restarts}", at(now), long / SECOND));
                    away_until = Some(now + long);
                    stop = stop.max(now + long + 5 * MINUTE + SILENT_MS);
                    db.hears(node, None);
                    // Silence is counted anew from when the hub hears again; and what it had not told of yet is
                    // told of then.
                    truth.agents.extend(truth.fell.drain(..).map(|agent| (agent, now, End::Lost)));
                    truth.agents.iter_mut().filter(|a| a.2 == End::Lost).for_each(|a| a.1 = now + long + SILENT_MS);
                    for o in owed.iter_mut().filter(|o| o.by >= now && !hub.told.iter().any(|t| t.0 >= o.from)) {
                        (o.by, o.apart) = (now + long + GRACE + LOOK, false);
                    }
                    if restarts {
                        // Where it was, the messages of before are read; what it knew is what its file has.
                        hub.read(now);
                        hub.notifier = Lived::notifier(db);
                        hub.held = hub.notifier.hold("c");
                    }
                }
                _ => {}
            }
        }

        unheard.extend(said);
        match away_until {
            Some(until) if now < until => {
                // It looks all the same, when it is only the node that is away.
                if now % LOOK == 0 {
                    hub.look(now).await;
                }
                continue;
            }
            Some(_) => {
                away_until = None;
                db.hears(node, Some(now));
                // The backlog comes in batches.
                while unheard.len() > 1 {
                    let some = unheard.drain(..1 + dice.roll(unheard.len() as u64) as usize).collect();
                    hub.hear(id, some, now).await;
                }
                did.push(format!("{} the hub hears again", at(now)));
            }
            None => {}
        }
        if !unheard.is_empty() {
            hub.hear(id, std::mem::take(&mut unheard), now).await;
        }
        if now % LOOK == 0 {
            hub.look(now).await;
            truth.fell.clear();
        }
    }
    // Its agents that nobody hears of are looked at no more, or each story would be slower than the one before.
    hub.session(id, Some(now)).await;
    (hub.told, owed, did.into_iter().chain([format!("start {start}")]).collect())
}

/// What is wrong with what was told. Each word is of one thing that was over by then, in their order; and each
/// thing has one in time, its own or, when the hub heard of it late, that of a later one.
fn wrong(told: &[(i64, bool)], owed: &[Owed]) -> Option<String> {
    let mut words = vec![None; owed.len()];
    let mut before = owed.len();
    for (now, failed) in told.iter().rev() {
        let of = |o: &Owed| o.from <= *now && (*now <= o.by || o.may) && o.failed == *failed;
        let Some(k) = (0..before).rev().find(|k| of(&owed[*k])) else {
            return Some(format!("told at {now}, failed {failed}, of nothing that was over"));
        };
        (words[k], before) = (Some(*now), k);
    }
    let later = |k: usize| words[k..].iter().flatten().next().filter(|now| **now <= owed[k].by);
    let unsaid = (0..owed.len()).find(|k| {
        let o = &owed[*k];
        words[*k].is_none() && !o.may && (o.apart || later(*k).is_none())
    });
    unsaid.map(|k| format!("not told of in time: {:?}", owed[k]))
}

/// Stories that found a fault: an outage right before, or after, the hub first calls an agent silent.
const FAILED_ONCE: [u64; 2] = [1798205596663, 1798205605197];

#[tokio::test(flavor = "multi_thread")]
async fn each_thing_asked_is_told_of_once_when_it_is_over_whatever_happens_and_whenever_it_is_heard() {
    let from_env = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let new = |many: u64| {
        let first = saarthi_node::outbox::now_ms() as u64;
        first..first + many
    };
    let seeds: Vec<u64> = match (from_env("SEED"), from_env("STORIES")) {
        (Some(seed), _) => vec![seed],
        (_, Some(many)) => new(many).collect(),
        _ => FAILED_ONCE.into_iter().chain(1..=30).chain(new(20)).collect(),
    };
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let mut all = 0;
    // A slow disk has fewer of them, unless they were asked for.
    let (began, asked) = (std::time::Instant::now(), from_env("STORIES").is_some());
    for seed in seeds {
        if !asked && began.elapsed() > Duration::from_secs(8) {
            break;
        }
        // A node of its own for each, as what the hub hears is by the node.
        let (node, _) = db.register_node(&format!("n{seed}"), "0", 1).await.unwrap();
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let (told, owed, did) = live(&db, &node, &format!("s{seed}"), &mut dice).await;
        all += owed.len();
        if let Some(wrong) = wrong(&told, &owed) {
            panic!("SEED={seed}: {wrong}\n{}\ntold {told:?}", did.join("\n"));
        }
    }
    println!("told of {all}");
}
