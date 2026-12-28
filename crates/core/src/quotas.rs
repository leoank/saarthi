//! The quotas on the hub's accounts (ADR-0111), as every client says them: which of them counts a session, how much of
//! it is left, and to what it can be raised.

use std::collections::HashMap;

use saarthi_client::v2::{self, quota};

use crate::asked::visible;
use crate::format::{amount, lasted};
use crate::types::{ClaudeTokenInfo, SessionInfo};

/// Over what a quota runs: the first two are the account's own windows, measured in their percent, the others in fresh
/// tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, uniffi::Enum)]
pub enum QuotaPeriod {
    FiveHours,
    #[default]
    SevenDays,
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct QuotaInfo {
    pub id: String,
    pub account: String,
    /// The label whose sessions it counts, with its value; without one those that have none of the key. An empty key
    /// for a client's.
    pub label: String,
    pub value: Option<String>,
    /// The client whose sessions it counts; empty for any other's.
    pub client: String,
    /// The person whose sessions it counts; empty for any other's.
    pub person: String,
    /// That person is this client's own.
    pub mine: bool,
    /// Of what is used, the part of this client's person.
    pub yours: f64,
    pub period: QuotaPeriod,
    /// Percent of the account's window, or tokens.
    pub most: f64,
    pub used: f64,
    /// When it starts anew; 0 while the account has said nothing of its window.
    pub until_ms: i64,
    pub only_warns: bool,
    /// Whether this client may change it.
    pub can_set: bool,
    /// The hub's own sentence of it.
    pub words: String,
}

/// How a quota stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum QuotaState {
    Quiet,
    /// From four fifths on.
    Nearly,
    /// Nothing more is answered under it.
    Spent,
    /// It goes on: it only warns.
    SpentWarns,
}

/// What a quota says in a line: who, to be strong, and the rest.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QuotaLine {
    pub who: String,
    pub says: String,
}

/// That a request of a session waits for its turn at a quota. It goes on by itself.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnWait {
    pub quota: String,
    pub account: String,
    pub since_ms: i64,
}

/// That a session's model does not answer: nothing comes of a request, or it fails and is tried again.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Unanswered {
    pub since_ms: i64,
    /// What the last try came to, in the words of whoever answered; empty for nothing at all.
    pub why: String,
}

/// For how long it does not. That comes from two clocks, so it is no more than a day and no less than one minute.
#[uniffi::export]
pub fn unanswered_for(u: &Unanswered, now_ms: i64) -> String {
    lasted((now_ms - u.since_ms).clamp(60_000, 24 * 3_600_000))
}

/// The line of such a session, beside that it works.
#[uniffi::export]
pub fn unanswered_says(u: &Unanswered, now_ms: i64) -> String {
    let quiet = unanswered_for(u, now_ms);
    let why = visible(&u.why.split_whitespace().collect::<Vec<_>>().join(" ")).0;
    match why.as_str() {
        "" => format!("no answer from the model for {quiet}"),
        why => format!("no answer from the model for {quiet}, it is asked again: {why}"),
    }
}

/// That a session's last turn was refused at a quota, or the account itself.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RefusedTurn {
    /// The quota's id; it may be another since, or be gone. Empty where the account may not be used any more.
    pub quota: String,
    pub account: String,
    pub ended_ms: i64,
}

impl RefusedTurn {
    /// By what id its prompt is sent again, however often a client asks for that: the hub takes it once.
    pub(crate) fn request_id(&self, session: &str) -> String {
        format!("again-{session}-{}", self.ended_ms)
    }
}

/// `me` is whom this client is of.
pub(crate) fn info(q: v2::Quota, me: &str) -> QuotaInfo {
    use quota::Period;
    let period = match q.period() {
        Period::FiveHours => QuotaPeriod::FiveHours,
        Period::SevenDays | Period::Unspecified => QuotaPeriod::SevenDays,
        Period::Day => QuotaPeriod::Day,
        Period::Week => QuotaPeriod::Week,
        Period::Month => QuotaPeriod::Month,
    };
    let none = String::new;
    let (label, value, client, person) = match q.whom {
        Some(quota::Whom::Label(l)) => (l.key, l.value, none(), none()),
        Some(quota::Whom::Client(name)) => (none(), None, name, none()),
        Some(quota::Whom::Person(name)) => (none(), None, none(), name),
        None => Default::default(),
    };
    QuotaInfo {
        id: q.id,
        account: q.account,
        label,
        value,
        client,
        mine: !person.is_empty() && person == me,
        person,
        yours: q.yours,
        period,
        most: q.most,
        used: q.used,
        until_ms: q.until_ms,
        only_warns: q.only_warns,
        can_set: q.can_set,
        words: q.words,
    }
}

impl QuotaInfo {
    /// `person` is whom the session is for; none is this client's own.
    fn counts(&self, labels: &HashMap<String, String>, launched_by: &str, person: Option<&str>) -> bool {
        match self.label.is_empty() {
            true if !self.person.is_empty() => person.map_or(self.mine, |p| p == self.person),
            true => launched_by.strip_prefix("client:") == Some(&self.client),
            false => labels.get(&self.label) == self.value.as_ref(),
        }
    }

    /// It counts the sessions that have no such label.
    fn of_the_rest(&self) -> bool {
        self.value.is_none() && !self.label.is_empty()
    }

    /// `has` and `its`, as whom it counts is one, several, or whoever reads it.
    fn has_its(&self) -> (&'static str, &'static str) {
        match () {
            _ if self.mine => ("have", "your"),
            _ if self.of_the_rest() => ("have", "their"),
            _ if !self.person.is_empty() => ("has", "their"),
            _ => ("has", "its"),
        }
    }

    fn of_a_window(&self) -> bool {
        matches!(self.period, QuotaPeriod::FiveHours | QuotaPeriod::SevenDays)
    }

    /// So much of what it measures, a part of a percent left out.
    fn said(&self, n: f64) -> String {
        if self.of_a_window() { format!("{}%", n.max(0.0).floor()) } else { amount(n.max(0.0) as u64) }
    }

    fn during(&self) -> &'static str {
        match self.period {
            QuotaPeriod::FiveHours => "in these 5 hours",
            QuotaPeriod::SevenDays | QuotaPeriod::Week => "this week",
            QuotaPeriod::Day => "today",
            QuotaPeriod::Month => "this month",
        }
    }
}

/// Whom it counts, in a word or two: `demo`, `no project`, `reports-bot`.
#[uniffi::export]
pub fn quota_who(q: &QuotaInfo) -> String {
    match &q.value {
        _ if q.mine => "you".into(),
        _ if !q.person.is_empty() => q.person.clone(),
        _ if q.label.is_empty() => q.client.clone(),
        None => format!("no {}", q.label),
        Some(value) => value.clone(),
    }
}

/// The same in a sentence, where *no project used 8%* would say that none did: `sessions without a project`.
#[uniffi::export]
pub fn quota_subject(q: &QuotaInfo) -> String {
    if q.of_the_rest() { format!("sessions without a {}", q.label) } else { quota_who(q) }
}

#[uniffi::export]
pub fn quota_state(q: &QuotaInfo) -> QuotaState {
    match q.used / q.most {
        part if part >= 1.0 && q.only_warns => QuotaState::SpentWarns,
        part if part >= 1.0 => QuotaState::Spent,
        part if part >= 0.8 => QuotaState::Nearly,
        _ => QuotaState::Quiet,
    }
}

/// The quota that a session of this client's person is nearest to the end of: one with these labels under that account, begun by `launched_by`.
/// What refuses goes before what only warns.
#[uniffi::export]
pub fn tightest_quota(
    quotas: &[QuotaInfo],
    account: &str,
    labels: &HashMap<String, String>,
    launched_by: &str,
) -> Option<QuotaInfo> {
    tightest_for(quotas, account, labels, launched_by, None)
}

fn tightest_for(
    quotas: &[QuotaInfo],
    account: &str,
    labels: &HashMap<String, String>,
    launched_by: &str,
    person: Option<&str>,
) -> Option<QuotaInfo> {
    let near = |q: &QuotaInfo| (quota_state(q) == QuotaState::Spent, q.used / q.most);
    let its = quotas.iter().filter(|q| q.account == account && q.counts(labels, launched_by, person));
    its.max_by(|a, b| near(a).partial_cmp(&near(b)).unwrap_or(std::cmp::Ordering::Equal)).cloned()
}

/// For a session's head: `demo` `has used 26% of work, may use 30%`. Never how much of the quota is used, as that would be a
/// percent of percents.
#[uniffi::export]
pub fn quota_line(q: &QuotaInfo) -> QuotaLine {
    let (account, (has, its)) = (&q.account, q.has_its());
    let (most, used) = (q.said(q.most), q.said(q.used));
    let tokens = if q.of_a_window() { "" } else { " tokens" };
    let says = match quota_state(q) {
        QuotaState::Spent => format!("{has} used {its} {most}{tokens} of {account}"),
        _ => format!("{has} used {used}{tokens} of {account}, may use {most}"),
    };
    QuotaLine { who: quota_subject(q), says }
}

/// `26%, may use 30%`.
#[uniffi::export]
pub fn quota_numbers(q: &QuotaInfo) -> String {
    format!("{}, may use {}", q.said(q.used), q.said(q.most))
}

/// The same where there is little room: `demo` `29%, may use 30%`.
#[uniffi::export]
pub fn quota_short(q: &QuotaInfo) -> QuotaLine {
    let says = match quota_state(q) {
        QuotaState::Spent => "used up".into(),
        _ => quota_numbers(q),
    };
    QuotaLine { who: quota_who(q), says }
}

/// Before a session is begun: `demo may use 18% more this week`. Empty when it is used up.
#[uniffi::export]
pub fn quota_left(q: &QuotaInfo) -> String {
    let left = q.most - q.used;
    let more = match q.of_a_window() {
        true if left > 0.0 && left < 1.0 => "less than 1% more".into(),
        true => format!("{} more", q.said(left)),
        false => format!("{} more tokens", q.said(left)),
    };
    let (who, (has, its)) = (quota_subject(q), q.has_its());
    match left > 0.0 {
        true => format!("{who} may use {more} {}", q.during()),
        false if quota_state(q) == QuotaState::SpentWarns => {
            format!("{who} {has} used up {its} {} {}, which only warns", q.said(q.most), q.during())
        }
        false => String::new(),
    }
}

/// To what it is offered to be raised, the least first: of a window by 5, 10 and 20 points and to all of it; of tokens by a
/// quarter, a half and as many again. Each leaves room beside what is used: two points at least, as readings are whole.
#[uniffi::export]
pub fn quota_raises(q: &QuotaInfo) -> Vec<f64> {
    if q.of_a_window() {
        let from = ((q.most.max(q.used) + 2.0) / 5.0).floor() * 5.0;
        let steps = [5.0, 10.0, 20.0].map(|n| from + n);
        return steps.into_iter().filter(|n| *n < 100.0).chain([100.0]).filter(|n| *n > q.most).collect();
    }
    let from = q.most.max(q.used);
    // Two digits are said, so two are meant.
    let round = |n: f64| {
        let unit = 10f64.powf(n.log10().floor() - 1.0);
        (n / unit).round() * unit
    };
    [1.25, 1.5, 2.0].map(|by| round(from * by)).to_vec()
}

/// So much as a quota of this kind says it: `40%`, `2.5M`; all of a window is `all`.
#[uniffi::export]
pub fn quota_amount(q: &QuotaInfo, n: f64) -> String {
    if q.of_a_window() && n >= 100.0 { "all".into() } else { q.said(n) }
}

/// Another of the hub's accounts for a session that has no room under its own: the one with the most of its week left, of
/// those where no quota refuses it.
#[uniffi::export]
pub fn other_account(
    accounts: &[ClaudeTokenInfo],
    quotas: &[QuotaInfo],
    account: &str,
    labels: &HashMap<String, String>,
    launched_by: &str,
) -> Option<ClaudeTokenInfo> {
    let left = |a: &ClaudeTokenInfo| 100.0 - a.seven_day_pct.unwrap_or(0.0).max(a.five_hour_pct.unwrap_or(0.0));
    let has_room = |a: &&ClaudeTokenInfo| {
        let at = tightest_quota(quotas, &a.name, labels, launched_by);
        left(a) > 0.0 && at.is_none_or(|q| quota_state(&q) != QuotaState::Spent)
    };
    // A session goes on with the models that it has.
    let at = accounts.iter().find(|a| a.name == account).map(|a| a.provider.as_str());
    let alike = |a: &&ClaudeTokenInfo| at.is_none_or(|p| p == a.provider);
    let others = accounts.iter().filter(|a| a.name != account).filter(alike).filter(has_room);
    others.max_by(|a, b| left(a).total_cmp(&left(b))).cloned()
}

/// What an account has left of the week, when it has said: `82% left`.
#[uniffi::export]
pub fn account_left(a: &ClaudeTokenInfo) -> String {
    a.seven_day_pct.map(|used| format!("{}% left", (100.0 - used).max(0.0).floor())).unwrap_or_default()
}

/// The quota that a session is to be shown with, from four fifths on.
#[uniffi::export]
pub fn quota_of_session(quotas: &[QuotaInfo], s: &SessionInfo) -> Option<QuotaInfo> {
    let person = Some(s.person.as_str()).filter(|p| !p.is_empty());
    tightest_for(quotas, &s.claude_token, &s.labels, &s.launched_by, person)
        .filter(|q| quota_state(q) != QuotaState::Quiet)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(value: &str, used: f64, most: f64) -> QuotaInfo {
        QuotaInfo {
            id: value.into(),
            account: "work".into(),
            label: "project".into(),
            value: (!value.is_empty()).then(|| value.into()),
            used,
            most,
            ..Default::default()
        }
    }

    fn labels(of: &[(&str, &str)]) -> HashMap<String, String> {
        of.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_model_that_does_not_answer_is_told_by_minutes_whatever_the_clocks_say() {
        let says = |since_ms, why: &str| unanswered_says(&Unanswered { since_ms, why: why.into() }, 10 * 60_000);
        assert_eq!(says(7 * 60_000, ""), "no answer from the model for 3 min");
        assert_eq!(
            says(8 * 60_000, "429: rate\nlimit \u{202e}x"),
            "no answer from the model for 2 min, it is asked again: 429: rate limit \\u{202e}x"
        );
        assert_eq!(says(99 * 60_000, ""), "no answer from the model for 1 min", "a clock that is ahead");
        assert_eq!(says(-400 * 24 * 3_600_000, ""), "no answer from the model for 24 h 0 min");
    }

    #[test]
    fn a_quota_says_what_was_used_and_what_may_be_and_no_percent_of_percents() {
        let line = |q: &QuotaInfo| {
            let QuotaLine { who, says } = quota_line(q);
            format!("{who} {says}")
        };
        let demo = of("demo", 26.9, 30.0);
        assert_eq!(line(&demo), "demo has used 26% of work, may use 30%");
        assert_eq!(quota_short(&demo).says, "26%, may use 30%");
        assert_eq!(quota_left(&demo), "demo may use 3% more this week");
        assert_eq!(quota_left(&of("demo", 29.5, 30.0)), "demo may use less than 1% more this week");
        let spent = of("demo", 30.4, 30.0);
        assert_eq!((line(&spent).as_str(), quota_left(&spent).as_str()), ("demo has used its 30% of work", ""));
        let warns = QuotaInfo { only_warns: true, ..of("", 11.0, 8.0) };
        assert_eq!(line(&warns), "sessions without a project have used 11% of work, may use 8%");
        assert_eq!(quota_left(&warns), "sessions without a project have used up their 8% this week, which only warns");
        assert_eq!(line(&of("", 8.0, 8.0)), "sessions without a project have used their 8% of work");
        let bot = QuotaInfo {
            client: "reports-bot".into(),
            label: String::new(),
            value: None,
            period: QuotaPeriod::Month,
            ..of("", 1_700_000.0, 2_000_000.0)
        };
        assert_eq!(line(&bot), "reports-bot has used 1.7M tokens of work, may use 2.0M");
        assert_eq!(quota_left(&bot), "reports-bot may use 300k more tokens this month");
    }

    #[test]
    fn a_session_is_shown_the_quota_it_is_nearest_to_the_end_of() {
        let bot = QuotaInfo {
            client: "bot".into(),
            label: String::new(),
            value: None,
            id: "bot".into(),
            ..of("", 8.5, 10.0)
        };
        let warns = QuotaInfo { only_warns: true, id: "warns".into(), ..of("demo", 50.0, 10.0) };
        let all = [
            of("demo", 27.0, 30.0),
            of("", 8.0, 8.0),
            bot,
            QuotaInfo { account: "family".into(), ..of("demo", 9.0, 9.0) },
        ];
        let at = |all: &[QuotaInfo], account: &str, l: &[(&str, &str)], by: &str| {
            tightest_quota(all, account, &labels(l), by).map(|q| q.id)
        };
        assert_eq!(at(&all, "work", &[("project", "demo")], "client:bot").as_deref(), Some("demo"));
        assert_eq!(at(&all, "work", &[("job", "1")], "client:bot").as_deref(), Some(""));
        assert_eq!(at(&all, "work", &[("project", "other")], "client:desk"), None);
        assert_eq!(at(&all, "home", &[("project", "demo")], ""), None);
        // What refuses stands before what is over and only warns.
        let both = [warns.clone(), of("demo", 30.0, 30.0)];
        assert_eq!(at(&both, "work", &[("project", "demo")], "").as_deref(), Some("demo"));
        assert_eq!(at(&[warns, of("demo", 3.0, 30.0)], "work", &[("project", "demo")], "").as_deref(), Some("warns"));
        let s =
            SessionInfo { claude_token: "work".into(), labels: labels(&[("project", "demo")]), ..Default::default() };
        assert!(quota_of_session(&[of("demo", 23.9, 30.0)], &s).is_none(), "under four fifths nothing");
        assert!(quota_of_session(&[of("demo", 24.0, 30.0)], &s).is_some());
    }

    #[test]
    fn a_quota_is_raised_to_more_than_it_is_and_than_was_used() {
        assert_eq!(quota_raises(&of("demo", 30.2, 30.0)), [35.0, 40.0, 50.0, 100.0]);
        assert_eq!(quota_raises(&of("demo", 37.0, 30.0)), [40.0, 45.0, 55.0, 100.0]);
        assert_eq!(quota_raises(&of("demo", 19.9, 15.0)), [25.0, 30.0, 40.0, 100.0], "20 would be used up at once");
        assert_eq!(quota_raises(&of("demo", 90.0, 90.0)), [95.0, 100.0]);
        assert_eq!(quota_raises(&of("demo", 2.0, 2.0)), [5.0, 10.0, 20.0, 100.0]);
        let tokens = QuotaInfo { period: QuotaPeriod::Month, ..of("demo", 2_100_000.0, 2_000_000.0) };
        assert_eq!(quota_raises(&tokens), [2_600_000.0, 3_200_000.0, 4_200_000.0]);
        assert_eq!(quota_amount(&tokens, 2_600_000.0), "2.6M");
        assert_eq!(
            (quota_amount(&of("demo", 1.0, 1.0), 40.0), quota_amount(&of("demo", 1.0, 1.0), 100.0)),
            ("40%".into(), "all".into())
        );
    }

    /// Whom a quota of a person's counts: to them it says *you*, from before they used any of it; an admin reads it on that
    /// person's sessions, and not on their own.
    #[test]
    fn a_persons_quota_is_theirs_by_whom_a_session_is_for() {
        let ines = QuotaInfo { person: "ines".into(), label: String::new(), value: None, ..of("", 17.0, 20.0) };
        let mine = QuotaInfo { mine: true, used: 0.0, ..ines.clone() };
        let none = labels(&[]);
        assert_eq!(
            quota_left(&tightest_quota(std::slice::from_ref(&mine), "work", &none, "").unwrap()),
            "you may use 20% more this week"
        );
        assert!(tightest_quota(std::slice::from_ref(&ines), "work", &none, "").is_none());
        let spent = quota_line(&QuotaInfo { used: 20.0, ..mine.clone() });
        assert_eq!((&*spent.who, &*spent.says), ("you", "have used your 20% of work"));
        assert_eq!(quota_line(&mine).says, "have used 0% of work, may use 20%");
        let s = |person: &str| SessionInfo { claude_token: "work".into(), person: person.into(), ..Default::default() };
        assert_eq!(quota_of_session(std::slice::from_ref(&ines), &s("ines")), Some(ines.clone()));
        assert_eq!(quota_of_session(&[ines], &s("maya")), None);
    }

    #[test]
    fn another_account_is_offered_only_where_there_is_room() {
        let account = |name: &str, week: f64| ClaudeTokenInfo {
            name: name.into(),
            seven_day_pct: Some(week),
            ..Default::default()
        };
        let all = [account("work", 1.0), account("family", 18.4), account("club", 60.0), account("gone", 100.0)];
        let l = labels(&[("project", "demo")]);
        let other = |quotas: &[QuotaInfo]| {
            other_account(&all, quotas, "work", &l, "").map(|a| (a.name.clone(), account_left(&a)))
        };
        assert_eq!(other(&[]), Some(("family".into(), "81% left".into())));
        let held = QuotaInfo { account: "family".into(), ..of("demo", 5.0, 5.0) };
        assert_eq!(other(std::slice::from_ref(&held)).unwrap().0, "club");
        assert!(other_account(&all[..2], &[held], "work", &l, "").is_none());
    }
}
