//! What the hub can say in numbers of its accounts, people, machines and clients, to a person on the admin page: of what
//! they may see, by the policies that a client's lists go by. Nothing here writes.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use sqlx::Row;
use tonic::Status;

use super::internal;
use crate::accounts::Account;
use crate::authz::Res;
use crate::db::{Filter, NodeRow};
use crate::node_service::Hub;
use crate::stats::{DAYS, Scope};
use crate::who::Who;

const DAY_MS: i64 = 86_400_000;
/// How long a step of a machine's day is: its samples come every half minute.
const STEP_MS: i64 = 15 * 60_000;

impl Hub {
    /// The accounts a person may see, each with the machines they may see whose sessions run under it when none is picked.
    pub(crate) async fn accounts_of(&self, who: &Who) -> Result<Vec<(Account, Vec<String>)>, Status> {
        let names: Vec<String> =
            self.accounts.names().into_iter().filter(|name| self.views_account(who, name)).collect();
        let nodes = self.nodes_for(who).await?;
        let mut others = HashMap::new();
        for n in &nodes {
            others.insert(n.id.clone(), self.db.default_accounts(&n.id).await.map_err(internal)?);
        }
        let usual = |a: Account| {
            let is = |n: &&NodeRow| n.default_account == a.name || others[&n.id].values().any(|name| *name == a.name);
            let on = nodes.iter().filter(is).map(|n| n.name.clone()).collect();
            (a, on)
        };
        Ok(self.accounts_now(&names).await?.into_iter().map(usual).collect())
    }

    /// How many sessions run now, by machine, person, account and client.
    pub(crate) async fn running(&self, who: &Who) -> Result<BTreeMap<&'static str, BTreeMap<String, u32>>, Status> {
        let names: HashMap<String, String> =
            self.db.nodes().await.map_err(internal)?.into_iter().map(|n| (n.id, n.name)).collect();
        let live = Filter { ended: Some(false), ..Default::default() };
        let mut out: BTreeMap<&'static str, BTreeMap<String, u32>> = BTreeMap::new();
        for s in self.db.sessions(&live).await.map_err(internal)?.iter().filter(|s| self.sees(who, s)) {
            let node = names.get(&s.node_id).cloned().unwrap_or_default();
            let account = if s.account.is_empty() { crate::stats::OWN_LOGIN.into() } else { s.account.clone() };
            let client = crate::who::counted(&self.authz.first_of(s)).to_string();
            for (kind, key) in
                [("node", node), ("person", self.authz.whose(s)), ("account", account), ("client", client)]
            {
                *out.entry(kind).or_default().entry(key).or_default() += 1;
            }
        }
        Ok(out)
    }

    /// How many sessions run under each account, and for whom.
    pub(crate) async fn under_accounts(&self) -> Result<Vec<(String, String, u32)>, Status> {
        let live = Filter { ended: Some(false), ..Default::default() };
        let mut out: BTreeMap<(String, String), u32> = BTreeMap::new();
        for s in self.db.sessions(&live).await.map_err(internal)? {
            *out.entry((s.account.clone(), self.authz.whose(&s))).or_default() += 1;
        }
        Ok(out.into_iter().map(|((account, person), n)| (account, person, n)).collect())
    }

    /// What was used in the last days of the sessions a person may see. As dear as the statistics of as many days.
    pub(crate) async fn uses_for(
        &self,
        who: &Who,
        now: i64,
    ) -> Result<BTreeMap<&'static str, BTreeMap<String, crate::stats::Use>>, Status> {
        let scope = Scope { since_ms: now - DAYS as i64 * DAY_MS, until_ms: i64::MAX, ..Default::default() };
        let mut rows = self.db.stats_rows(&scope).await.map_err(internal)?;
        rows.sessions.retain(|s| self.sees(who, s));
        rows.sessions.iter_mut().for_each(|s| s.launched_by = self.authz.first_of(s));
        let authz = self.authz.clone();
        // Some tens of thousands of answers are added up: not where the nodes are served.
        tokio::task::spawn_blocking(move || crate::stats::uses(&rows, now, |s| authz.whose(s)))
            .await
            .map_err(|e| internal(e.into()))
    }

    /// How many requests each client answered since a time, and how many calls of whom the policies refused, with the last:
    /// the first of a person's own clients, but of all, as the second, to who may read the audit.
    pub(crate) async fn answered(&self, who: &Who, since_ms: i64) -> Result<Value, Status> {
        let audit = self.authz.allows(who, "ViewAudit", Res::Hub, json!({}));
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT by, count(*) FROM requests WHERE closed_ms >= ?1 AND by <> '' GROUP BY by")
                .bind(since_ms)
                .fetch_all(&self.db.pool)
                .await
                .map_err(|e| internal(e.into()))?;
        let answered: BTreeMap<String, i64> = rows
            .into_iter()
            .map(|(by, n)| (by.strip_prefix("client:").unwrap_or(&by).to_string(), n))
            .filter(|(c, _)| audit || self.person_of(c).as_deref() == Some(who.person()))
            .collect();
        let mut refused = BTreeMap::new();
        if audit {
            let rows: Vec<(String, i64, i64)> = sqlx::query_as(
                "SELECT principal, count(*), max(time_ms) FROM refusals WHERE time_ms >= ?1 GROUP BY principal",
            )
            .bind(since_ms)
            .fetch_all(&self.db.pool)
            .await
            .map_err(|e| internal(e.into()))?;
            refused.extend(rows.into_iter().map(|(p, n, last)| (p, json!({"count": n, "last_ms": last}))));
        }
        Ok(json!({"answered": answered, "refused": refused}))
    }

    /// A machine's last day in steps, each the mean of its samples or none, and all of its last sample.
    pub(crate) async fn day_of(&self, who: &Who, name: &str, now: i64) -> Result<Value, Status> {
        let nodes = self.nodes_for(who).await?;
        let node = nodes.into_iter().find(|n| n.name == name).ok_or_else(|| Status::not_found("no such machine"))?;
        self.authz.check(who, "GetHealth", Res::Node(&node.id), json!({}))?;
        let since = now - DAY_MS;
        let steps = (DAY_MS / STEP_MS) as usize;
        let error = |e: sqlx::Error| internal(e.into());
        let mut day: HashMap<String, Vec<Option<f64>>> = HashMap::new();
        for r in sqlx::query(
            "SELECT metric, (time_ms - ?2) / ?3 AS step, avg(value) AS mean FROM health
             WHERE node_id = ?1 AND time_ms >= ?2
               AND metric IN ('cpu.util_pct', 'mem.used_bytes', 'mem.total_bytes', 'disk.used_bytes', 'disk.total_bytes',
                 'battery.charge_pct', 'claude.processes')
             GROUP BY metric, step",
        )
        .bind(&node.id)
        .bind(since)
        .bind(STEP_MS)
        .fetch_all(&self.db.pool)
        .await
        .map_err(error)?
        {
            let of = day.entry(r.get("metric")).or_insert_with(|| vec![None; steps]);
            if let Some(step) = of.get_mut(r.get::<i64, _>("step").max(0) as usize) {
                *step = Some(r.get("mean"));
            }
        }
        let last: BTreeMap<String, f64> = sqlx::query_as::<_, (String, f64)>(
            "SELECT metric, value FROM health
             WHERE node_id = ?1 AND time_ms = (SELECT max(time_ms) FROM health WHERE node_id = ?1)",
        )
        .bind(&node.id)
        .fetch_all(&self.db.pool)
        .await
        .map_err(error)?
        .into_iter()
        .collect();
        let first_seen: i64 = sqlx::query_scalar("SELECT first_seen_ms FROM nodes WHERE id = ?1")
            .bind(&node.id)
            .fetch_one(&self.db.pool)
            .await
            .map_err(error)?;
        let tenth = |v: f64| (v * 10.0).round() / 10.0;
        let of = |name: &str| day.get(name).cloned().unwrap_or_else(|| vec![None; steps]);
        let plain = |name: &str| of(name).into_iter().map(|v| v.map(tenth)).collect::<Vec<_>>();
        let share = |used: &str, whole: &str| -> Vec<Option<f64>> {
            let of_whole = |(u, t): (Option<f64>, Option<f64>)| Some(tenth(100.0 * u? / t.filter(|t| *t > 0.0)?));
            of(used).into_iter().zip(of(whole)).map(of_whole).collect()
        };
        Ok(json!({
            "since_ms": since, "step_ms": STEP_MS, "first_seen_ms": first_seen,
            "account": node.default_account, "cpu": plain("cpu.util_pct"),
            "mem": share("mem.used_bytes", "mem.total_bytes"), "disk": share("disk.used_bytes", "disk.total_bytes"),
            "battery": plain("battery.charge_pct"), "claudes": plain("claude.processes"),
            "last": last,
        }))
    }
}
