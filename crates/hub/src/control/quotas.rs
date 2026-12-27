//! The quotas on accounts, as clients see and set them, and what they hold up (ADR-0111).

use std::collections::HashMap;

use saarthi_proto::control::v2::{Refused, Spent, UsedBy, failure::Why, quota, used_by};
use saarthi_proto::failure::fail;
use serde_json::json;
use tonic::{Code, Status};

use super::{check_labels, internal};
use crate::authz::Res;
use crate::labels::Setter;
use crate::node_service::{Hub, now_ms};
use crate::quotas::{Period, Quota, Spender, Stand, Whom};
use crate::who::Who;

/// The label that says what a session belongs to.
const PROJECT: &str = "project";

impl Hub {
    /// How the quotas stand of the accounts that a client may see, each with how much of it its own sessions used. Of an
    /// account that is only shared with it, its person's own and those that could refuse it something, and no word of who set
    /// them. One that only warns is its owner's to know of.
    pub(crate) async fn quotas_for(&self, client: &Who) -> Result<Vec<(Stand, f64)>, Status> {
        let person = client.person();
        // What an app has are its own and those that they started.
        let launcher = client.launcher();
        let mine = |s: &Spender| match client {
            Who::App { .. } => s.launched_by == launcher,
            _ => s.person == person,
        };
        let new = Spender { launched_by: launcher.clone(), person: person.into(), ..Default::default() };
        let mut out = Vec::new();
        for (mut stand, yours, holds) in self.quotas.stand_for(now_ms(), mine).await.map_err(internal)? {
            let account = &stand.quota.account;
            if !self.authz.allows(client, "ViewAccount", Res::Account(account), json!({})) {
                continue;
            }
            if !self.authz.knows_all(client, account) {
                let own = stand.quota.whom == Whom::Person(person.into());
                let holds = holds || stand.quota.whom.counts(&new);
                if !own && (!holds || stand.quota.warns) {
                    continue;
                }
                (stand.quota.set_by, stand.quota.set_ms) = Default::default();
            }
            out.push((stand, yours));
        }
        Ok(out)
    }

    /// Whose the windows were of the accounts that a client may see and that have a quota: by project, as far as it sees the
    /// sessions. An admin who sets its quotas sees all its projects. Whoever an account is only shared with has one number
    /// for all that is not its own (ADR-0113).
    pub(crate) async fn windows_for(&self, client: &Who) -> Result<Vec<UsedBy>, Status> {
        let mut out = Vec::new();
        for w in self.quotas.windows(now_ms()).await.map_err(internal)? {
            if !self.authz.allows(client, "ViewAccount", Res::Account(&w.account), json!({})) {
                continue;
            }
            let admins = self.authz.allows(client, "ManageTokens", Res::Hub, json!({}));
            let sees_all = admins && self.sets_quotas(client, &w.account);
            let mut by: HashMap<Option<String>, f64> = HashMap::new();
            let mut people: HashMap<String, f64> = HashMap::new();
            let (mut unknown, mut others) = (0.0, 0.0);
            for (session, spender, used) in w.sessions {
                let Some(mut spender) = spender else {
                    unknown += used;
                    continue;
                };
                *people.entry(spender.person.clone()).or_default() += used;
                // Of one that is deleted, or was never heard of, there is left whom it was for.
                let own = matches!(client, Who::Client { .. } | Who::Person(_))
                    && spender.person == client.person()
                    && self.db.launched_by(&session).await.map_err(internal)?.is_none();
                if sees_all || own || self.finds(client, &session).await? {
                    *by.entry(spender.labels.remove(PROJECT)).or_default() += used;
                } else {
                    others += used;
                }
            }
            let mut elsewhere = w.elsewhere;
            if !self.authz.knows_all(client, &w.account) {
                others += std::mem::take(&mut unknown) + std::mem::take(&mut elsewhere);
                people.clear();
            }
            let mut people: Vec<_> = people.into_iter().map(|(name, used)| used_by::Person { name, used }).collect();
            people.sort_by(|a, b| b.used.total_cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
            let mut projects: Vec<_> = by.into_iter().map(|(name, used)| used_by::Project { name, used }).collect();
            projects.sort_by(|a, b| b.used.total_cmp(&a.used).then_with(|| a.name.cmp(&b.name)));
            out.push(UsedBy {
                account: w.account,
                period: match w.period {
                    Period::FiveHour => quota::Period::FiveHours,
                    _ => quota::Period::SevenDays,
                }
                .into(),
                used: w.used,
                until_ms: w.until_ms.unwrap_or_default(),
                projects,
                elsewhere,
                unknown,
                others,
                people,
            });
        }
        Ok(out)
    }

    /// Whether there is a session of this id that a client may see.
    async fn finds(&self, client: &Who, session: &str) -> Result<bool, Status> {
        match self.found(client, session).await {
            Ok(_) => Ok(true),
            Err(e) if e.code() == Code::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The same as a yes or no, for what is offered.
    pub(crate) fn sets_quotas(&self, client: &Who, account: &str) -> bool {
        self.authz.allows(client, "ManageQuotas", Res::Account(account), json!({}))
    }

    pub(crate) fn may_set_quotas(&self, client: &Who, account: &str) -> Result<(), Status> {
        self.authz.check(client, "ManageQuotas", Res::Account(account), json!({}))
    }

    /// Sets a quota, a new one without an id, and says how it stands.
    pub(crate) async fn set_quota(&self, client: &Who, mut q: Quota) -> Result<Stand, Status> {
        self.sees_account(client, &q.account)?;
        self.may_set_quotas(client, &q.account)?;
        match &q.whom {
            Whom::Label(key, value) => {
                check_labels(&HashMap::from([(key.clone(), value.clone().unwrap_or_default())]))?
            }
            Whom::Client(name) if name.is_empty() => {
                return Err(Status::invalid_argument("a quota is a label's, a client's or a person's"));
            }
            // What is a person's or an app's is not said as a client's name.
            Whom::Client(name) if name.starts_with("person:") => {
                return Err(Status::invalid_argument("name the person as one"));
            }
            Whom::Person(name) if !self.authz.is_person(name) => {
                return Err(Status::not_found(format!("no person {name}")));
            }
            Whom::Client(_) | Whom::Person(_) => {}
        }
        if !q.most.is_finite() || q.most <= 0.0 {
            return Err(Status::invalid_argument("a quota is of more than nothing"));
        }
        if matches!(q.period, Period::FiveHour | Period::SevenDay) {
            if q.most > 100.0 {
                return Err(Status::invalid_argument("a window has 100 percent"));
            }
            let account = self.db.accounts(std::slice::from_ref(&q.account)).await.map_err(internal)?;
            if account.first().is_some_and(|a| a.kind == "api-key") {
                let why = "an account with an API key has no window: give it a quota in fresh tokens";
                return Err(Status::invalid_argument(why));
            }
        }
        if jiff::tz::TimeZone::get(&q.zone).is_err() {
            return Err(Status::invalid_argument(format!("{:?} is no time zone, as Asia/Kolkata is one", q.zone)));
        }
        if q.id.is_empty() {
            q.id = format!("q_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        } else if let Some(was) = self.quotas.get(&q.id).await.map_err(internal)? {
            self.may_set_quotas(client, &was.account)?;
        } else {
            return Err(Status::not_found(format!("no quota {}", q.id)));
        }
        (q.set_by, q.set_ms) = (client.to_string(), now_ms());
        self.quotas.set(&q).await.map_err(internal)?;
        tracing::info!(%client, quota = %q.id, account = %q.account, "quota set");
        let mut all = self.quotas.stand(now_ms()).await.map_err(internal)?;
        all.retain(|s| s.quota.id == q.id);
        all.pop().ok_or_else(|| Status::not_found(format!("no quota {}", q.id)))
    }

    pub(crate) async fn remove_quota(&self, client: &Who, id: &str) -> Result<(), Status> {
        let none = || Status::not_found(format!("no quota {id}"));
        let q = self.quotas.get(id).await.map_err(internal)?.ok_or_else(none)?;
        // One that it is not told of is not there for it.
        if !self.quotas_for(client).await?.iter().any(|(s, _)| s.quota.id == id) {
            return Err(none());
        }
        self.may_set_quotas(client, &q.account)?;
        tracing::info!(%client, quota = %id, account = %q.account, "quota removed");
        if self.quotas.remove(id).await.map_err(internal)? { Ok(()) } else { Err(none()) }
    }

    /// Refuses what would begin under an account of which whoever it counts for has used up a quota.
    pub(crate) async fn has_room(&self, account: &str, whose: &Spender) -> Result<(), Status> {
        match self.quotas.spent_for(account, whose).await.map_err(internal)? {
            Some(stand) => {
                let (quota, until_ms) = (stand.quota.id.clone(), stand.until_ms.unwrap_or_default());
                Err(fail(stand.words(), Why::Spent(Spent { quota, account: account.into(), until_ms })))
            }
            None => Ok(()),
        }
    }

    /// Whose a session that `client` starts will be: with its own labels, and those of the rules for its directory.
    pub(crate) async fn spender(
        &self,
        client: &Who,
        node: &str,
        labels: &HashMap<String, String>,
        cwd: &str,
    ) -> Result<Spender, Status> {
        let by = Setter::launcher(&client.launcher());
        let all = self.db.labels_there(node, cwd, client.person(), labels, &by).await.map_err(internal)?;
        let launched_by = if let Who::Session { first, .. } = client { first.clone() } else { client.launcher() };
        Ok(Spender { labels: all.labels(), held: all.held(), launched_by, person: client.person().into() })
    }

    /// Whether `client` may have `is` in place of `was` for a session's label. A session changes none that a quota goes by,
    /// or it would take itself, or what it starts, out of one and into another's.
    pub(crate) fn may_label(
        &self,
        client: &Who,
        key: &str,
        was: Option<&String>,
        is: Option<&String>,
    ) -> Result<(), Status> {
        if !matches!(client, Who::Session { .. }) || was == is || !self.quotas.labels().contains(key) {
            return Ok(());
        }
        let reason = format!("a quota goes by the label {key}");
        let refused = Refused { action: "SetLabels".into(), resource: key.into(), reason: reason.clone() };
        Err(fail(format!("{reason}: a session does not change it, on itself or on another"), Why::Refused(refused)))
    }

    /// Whose a session is, for the count: what one starts is counted as it is itself.
    pub(crate) async fn spends(&self, s: &saarthi_proto::event::v1::Session) -> Result<Spender, Status> {
        let all = self.db.layers_of(&[(&s.id, &s.labels)]).await.map_err(internal)?;
        let held = all.get(&s.id).map(|l| l.held()).unwrap_or_default();
        Ok(Spender { labels: s.labels.clone(), held, launched_by: self.authz.first_of(s), person: self.authz.whose(s) })
    }
}
