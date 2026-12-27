//! An account that is shared (ADR-0113), as every client says it: whose it is and with whom, what of it is one's own, and
//! what others have.

use saarthi_client::v2;

use crate::quotas::{QuotaInfo, QuotaState, quota_numbers, quota_state};
use crate::types::ClaudeTokenInfo;

/// Whose the week of an account was, which has a quota: without one nothing is counted.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct WeekInfo {
    pub account: String,
    pub used: f64,
    /// By sessions that this client may not see. Of another's account that is all but its own.
    pub others: f64,
    /// For whom the sessions were, as the account's owner and an admin are told.
    pub people: Vec<PersonWeek>,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct PersonWeek {
    pub name: String,
    pub used: f64,
}

impl From<v2::UsedBy> for WeekInfo {
    fn from(w: v2::UsedBy) -> Self {
        let people = w.people.into_iter().map(|p| PersonWeek { name: p.name, used: p.used }).collect();
        Self { account: w.account, used: w.used, others: w.others, people }
    }
}

/// What an account's part of a list says beside its windows. All of it is empty where nobody shares anything.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Sharing {
    /// `maya's`; or `yours`, where one of another's stands beside it.
    pub whose: String,
    /// `shared with you`, `shared with ines and tomas`.
    pub with: String,
    /// The part of another's account that is this person's, where they have a limit.
    pub part: Option<OwnPart>,
    /// How much of another's account is used in all: `38% of it is used, 29% by others`.
    pub rest: String,
    /// Of one's own, each person with how much they have: `ines 9%, may use 20%`.
    pub people: Vec<String>,
}

/// What somebody has of another's account: a bar that is full at their limit.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct OwnPart {
    pub quota: QuotaInfo,
    /// From 0 to 1.
    pub full: f64,
    /// `9%, may use 20%`.
    pub numbers: String,
    pub state: QuotaState,
}

fn percent(n: f64) -> String {
    format!("{}%", n.max(0.0).floor())
}

/// How an account is shared, among all that this client sees.
#[uniffi::export]
pub fn account_sharing(
    account: &ClaudeTokenInfo,
    all: &[ClaudeTokenInfo],
    quotas: &[QuotaInfo],
    weeks: &[WeekInfo],
) -> Sharing {
    let week = weeks.iter().find(|w| w.account == account.name);
    // Of several the longest window says the most.
    let limit = |person: &str| {
        let theirs = quotas.iter().filter(|q| q.account == account.name && q.person == person);
        theirs.min_by_key(|q| (q.period != crate::quotas::QuotaPeriod::SevenDays, q.period)).cloned()
    };
    // An admin reads another's account as its owner does.
    if account.yours || account.can_set || !account.shared_with.is_empty() {
        let person = |name: &String| {
            let used = week.map(|w| w.people.iter().find(|p| p.name == *name).map_or(0.0, |p| p.used));
            match (limit(name), used) {
                (Some(q), _) => format!("{name} {}", quota_numbers(&q)),
                (None, Some(used)) => format!("{name} {}, may use all", percent(used)),
                (None, None) => format!("{name} may use all"),
            }
        };
        let with = match account.shared_with.as_slice() {
            [] => String::new(),
            [one] => format!("shared with {one}"),
            [most @ .., last] => format!("shared with {} and {last}", most.join(", ")),
        };
        let whose = match account.yours {
            true if all.iter().any(|a| !a.yours) => "yours".into(),
            true => String::new(),
            false => format!("{}'s", account.person),
        };
        return Sharing { whose, with, people: account.shared_with.iter().map(person).collect(), ..Default::default() };
    }
    let mine = quotas.iter().find(|q| q.account == account.name && q.mine).map(|q| q.person.clone());
    let part = mine.and_then(|me| limit(&me)).map(|q| OwnPart {
        full: (q.used / q.most).clamp(0.0, 1.0),
        numbers: quota_numbers(&q),
        state: quota_state(&q),
        quota: q,
    });
    let rest = week.map(|w| format!("{} of it is used, {} by others", percent(w.used), percent(w.others)));
    Sharing {
        whose: format!("{}'s", account.person),
        with: "shared with you".into(),
        part,
        rest: rest.unwrap_or_default(),
        people: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotas::QuotaPeriod;

    fn account(name: &str, person: &str, yours: bool, with: &[&str]) -> ClaudeTokenInfo {
        ClaudeTokenInfo {
            name: name.into(),
            person: person.into(),
            yours,
            can_set: yours,
            shared_with: with.iter().map(|w| w.to_string()).collect(),
            ..Default::default()
        }
    }

    fn limit(person: &str, period: QuotaPeriod, used: f64, most: f64) -> QuotaInfo {
        QuotaInfo { account: "work".into(), person: person.into(), period, used, most, ..Default::default() }
    }

    #[test]
    fn its_owner_reads_with_whom_and_how_much_each_has() {
        let work = account("work", "maya", true, &["ines", "tomas"]);
        let week = |people: &[(&str, f64)]| WeekInfo {
            account: "work".into(),
            used: 38.0,
            people: people.iter().map(|(n, used)| PersonWeek { name: n.to_string(), used: *used }).collect(),
            ..Default::default()
        };
        let quotas =
            [limit("ines", QuotaPeriod::FiveHours, 1.0, 5.0), limit("ines", QuotaPeriod::SevenDays, 9.4, 20.0)];
        let own = std::slice::from_ref(&work);
        let s = account_sharing(&work, own, &quotas, &[week(&[("maya", 20.0), ("ines", 9.4), ("tomas", 4.9)])]);
        assert_eq!((&*s.whose, &*s.with, s.part), ("", "shared with ines and tomas", None));
        assert_eq!(s.people, ["ines 9%, may use 20%", "tomas 4%, may use all"]);
        // Nothing is counted on an account without a quota.
        assert_eq!(account_sharing(&work, own, &[], &[]).people, ["ines may use all", "tomas may use all"]);
        // Who shares nothing with anybody reads what they always did.
        let alone = account("work", "maya", true, &[]);
        assert_eq!(account_sharing(&alone, std::slice::from_ref(&alone), &[], &[]), Sharing::default());
    }

    #[test]
    fn who_has_it_from_another_reads_their_part_and_one_number_for_the_rest() {
        let all = [account("work", "maya", false, &[]), account("studio", "ines", true, &[])];
        let week = WeekInfo { account: "work".into(), used: 38.0, others: 29.0, people: Vec::new() };
        let mine = QuotaInfo { mine: true, ..limit("ines", QuotaPeriod::SevenDays, 9.0, 20.0) };
        let s = account_sharing(&all[0], &all, std::slice::from_ref(&mine), std::slice::from_ref(&week));
        assert_eq!((&*s.whose, &*s.with, &*s.rest), ("maya's", "shared with you", "38% of it is used, 29% by others"));
        let part = s.part.unwrap();
        assert_eq!((part.full, &*part.numbers, part.state), (0.45, "9%, may use 20%", QuotaState::Quiet));
        // Past the limit the bar is full and no more.
        let over = account_sharing(&all[0], &all, &[QuotaInfo { used: 21.0, ..mine }], &[]).part.unwrap();
        assert_eq!((over.full, over.state), (1.0, QuotaState::Spent));
        assert_eq!(account_sharing(&all[1], &all, &[], &[]).whose, "yours");
        assert_eq!(account_sharing(&all[0], &all, &[], &[]).part, None, "all of it is theirs to use");
    }
}
