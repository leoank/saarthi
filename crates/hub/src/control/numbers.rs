//! What the hub can say in numbers of its accounts, people, machines and clients, to a person on the admin page: of what
//! they may see, by the policies that a client's lists go by. Nothing here writes.

use std::collections::{BTreeMap, HashMap};

use saarthi_proto::event::v1::Session;
use serde_json::{Value, json};
use sqlx::Row;
use tonic::Status;

use super::internal;
use crate::accounts::Account;
use crate::authz::Res;
use crate::db::{Filter, NodeRow};
use crate::node_service::Hub;
use crate::stats::{DAYS, Scope};

const DAY_MS: i64 = 86_400_000;
/// How long a step of a machine's day is: its samples come every half minute.
const STEP_MS: i64 = 15 * 60_000;

impl Hub {
    /// Whether the person sees the session, as [`Hub::sees`] says it of a client.
    fn person_sees(&self, person: &str, s: &Session) -> bool {
        if !self.authz.knows_session(&s.node_id, &s.id) {
            let _ = self.authz.set_session(&s.node_id, s);
        }
        self.authz.allows_person(person, "ViewSession", Res::Session { node: &s.node_id, id: &s.id }, json!({}))
    }

    pub(crate) fn person_views_account(&self, person: &str, name: &str) -> bool {
        self.authz.allows_person(person, "ViewAccount", Res::Account(name), json!({}))
    }

    /// The accounts a person may see, each with the machines they may see whose sessions run under it when none is picked.
    pub(crate) async fn accounts_of(&self, person: &str) -> Result<Vec<(Account, Vec<String>)>, Status> {
        let names: Vec<String> =
            self.accounts.names().into_iter().filter(|name| self.person_views_account(person, name)).collect();
        let nodes = self.nodes_of(person).await?;
        let usual = |a: Account| {
            let on = nodes.iter().filter(|n| n.default_account == a.name).map(|n| n.name.clone()).collect();
            (a, on)
        };
        Ok(self.db.accounts(&names).await.map_err(internal)?.into_iter().map(usual).collect())
    }

    async fn nodes_of(&self, person: &str) -> Result<Vec<NodeRow>, Status> {
        let mut nodes = self.db.nodes().await.map_err(internal)?;
        nodes.retain(|n| self.authz.allows_person(person, "ViewNode", Res::Node(&n.id), json!({})));
        Ok(nodes)
    }

    /// How many sessions run now, by machine, person, account and client.
    pub(crate) async fn running(&self, person: &str) -> Result<BTreeMap<&'static str, BTreeMap<String, u32>>, Status> {
        let names: HashMap<String, String> =
            self.db.nodes().await.map_err(internal)?.into_iter().map(|n| (n.id, n.name)).collect();
        let live = Filter { ended: Some(false), ..Default::default() };
        let mut out: BTreeMap<&'static str, BTreeMap<String, u32>> = BTreeMap::new();
        for s in self.db.sessions(&live).await.map_err(internal)?.iter().filter(|s| self.person_sees(person, s)) {
            let node = names.get(&s.node_id).cloned().unwrap_or_default();
            let account = if s.account.is_empty() { crate::stats::OWN_LOGIN.into() } else { s.account.clone() };
            let client = s.launched_by.strip_prefix("client:").unwrap_or_default().to_string();
            for (kind, key) in
                [("node", node), ("person", self.authz.whose(s)), ("account", account), ("client", client)]
            {
                *out.entry(kind).or_default().entry(key).or_default() += 1;
            }
        }
        Ok(out)
    }

    /// What was used in the last days of the sessions a person may see. As dear as the statistics of as many days.
    pub(crate) async fn uses_for(
        &self,
        person: &str,
        now: i64,
    ) -> Result<BTreeMap<&'static str, BTreeMap<String, crate::stats::Use>>, Status> {
        let scope = Scope { since_ms: now - DAYS as i64 * DAY_MS, until_ms: i64::MAX, ..Default::default() };
        let mut rows = self.db.stats_rows(&scope).await.map_err(internal)?;
        rows.sessions.retain(|s| self.person_sees(person, s));
        let authz = self.authz.clone();
        // Some tens of thousands of answers are added up: not where the nodes are served.
        tokio::task::spawn_blocking(move || crate::stats::uses(&rows, now, |s| authz.whose(s)))
            .await
            .map_err(|e| internal(e.into()))
    }

    /// How many requests each client answered since a time, and how many calls of whom the policies refused, with the last:
    /// the first of a person's own clients, but of all, as the second, to who may read the audit.
    pub(crate) async fn answered(&self, person: &str, since_ms: i64) -> Result<Value, Status> {
        let audit = self.authz.allows_person(person, "ViewAudit", Res::Hub, json!({}));
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT by, count(*) FROM requests WHERE closed_ms >= ?1 AND by <> '' GROUP BY by")
                .bind(since_ms)
                .fetch_all(&self.db.pool)
                .await
                .map_err(|e| internal(e.into()))?;
        let answered: BTreeMap<String, i64> = rows
            .into_iter()
            .map(|(by, n)| (by.strip_prefix("client:").unwrap_or(&by).to_string(), n))
            .filter(|(c, _)| audit || self.client_tokens.person_of(c).as_deref() == Some(person))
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
    pub(crate) async fn day_of(&self, person: &str, name: &str, now: i64) -> Result<Value, Status> {
        let nodes = self.nodes_of(person).await?;
        let node = nodes.into_iter().find(|n| n.name == name).ok_or_else(|| Status::not_found("no such machine"))?;
        self.authz.check_person(person, "GetHealth", Res::Node(&node.id), json!({}))?;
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
