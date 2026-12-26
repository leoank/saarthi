//! What an admin sets and reads, whether from a client or from the admin page.

use std::collections::HashMap;

use saarthi_proto::control::v1::Policy;
use serde::Serialize;
use serde_json::json;
use tonic::Status;

use super::internal;
use crate::authz::{Refusal, Res, Trial};
use crate::live::News;
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// Hours of calls that are shown, ending with the current one.
const CALL_HOURS: usize = 7 * 24;
const HOUR_MS: i64 = 3_600_000;

/// How the hub was used: by each client, then by each node.
pub(crate) struct Used {
    pub first_hour_ms: i64,
    pub callers: Vec<Caller>,
}

/// A client or a node with its last call and where it came from, the calls it has open (its streams), the
/// sessions it launched and its calls per hour.
#[derive(Serialize)]
pub(crate) struct Caller {
    /// `client:phone`, `node:ghost001`.
    pub launcher: String,
    pub person: String,
    pub last_ms: i64,
    pub last_call: String,
    pub address: String,
    pub open: u32,
    pub launched: i64,
    pub calls: Vec<i64>,
}

impl Hub {
    /// The refusals the policies made, newest first and older than `before`; at most `limit`, 0 for 100.
    pub(crate) async fn refusals(&self, client: &Who, before: i64, limit: u32) -> Result<Vec<(i64, Refusal)>, Status> {
        self.authz.check(client, "ViewAudit", Res::Hub, json!({}))?;
        let limit = if limit == 0 { 100 } else { limit.min(1000) };
        self.db.refusals(before, limit.into()).await.map_err(internal)
    }

    /// A single-use link that registers a passkey of `person`'s on the admin page (ADR-0082).
    pub(crate) async fn invite(&self, client: &Who, person: &str) -> Result<(String, i64), Status> {
        let person = match (person, client) {
            ("", Who::Socket) => self.authz.owner(),
            ("", _) => client.person(),
            _ => person,
        };
        if *client != Who::Socket {
            self.authz.check(client, "ManagePeople", Res::Hub, json!({}))?;
        }
        let Some(origin) = &self.admin_origin else {
            return Err(Status::failed_precondition(match cfg!(feature = "admin") {
                true => "this hub serves no admin page: start it with --admin-listen and --admin-origin",
                false => "this hub was built without its admin page, and a passkey is for nothing else",
            }));
        };
        let _changing = self.changing.lock().await;
        if !self.authz.is_person(person) {
            return Err(Status::not_found(format!(
                "no person {person:?}: the hub knows only {:?} until people are onboarded",
                self.authz.owner()
            )));
        }
        let by = client.recorded();
        let made = crate::people::enrol(&self.db, origin, person, &by).await.map_err(internal)?;
        tracing::info!(%client, %person, "admin enrolment link made");
        Ok(made)
    }

    pub(crate) async fn used(&self, now: i64) -> Result<Used, Status> {
        self.activity.flush(now).await.map_err(internal)?;
        let open = self.activity.open();
        let last: HashMap<String, (i64, String, String)> = self
            .activity
            .last_calls()
            .await
            .map_err(internal)?
            .into_iter()
            .map(|(p, ms, call, address)| (p, (ms, call, address)))
            .collect();
        let first_hour_ms = now - now.rem_euclid(HOUR_MS) - (CALL_HOURS as i64 - 1) * HOUR_MS;
        let mut calls: HashMap<String, Vec<i64>> = HashMap::new();
        for (p, h, n) in self.activity.calls_since(first_hour_ms).await.map_err(internal)? {
            let of = calls.entry(p).or_insert_with(|| vec![0; CALL_HOURS]);
            if let Some(hour) = of.get_mut(((h - first_hour_ms) / HOUR_MS) as usize) {
                *hour += n;
            }
        }
        let launched: HashMap<String, i64> = self.db.launched().await.map_err(internal)?.into_iter().collect();
        let caller = |launcher: String, person: Option<String>| {
            let (last_ms, last_call, address) = last.get(&launcher).cloned().unwrap_or_default();
            Caller {
                person: person.unwrap_or_else(|| self.authz.owner().to_string()),
                last_ms,
                last_call,
                address,
                open: open.get(&launcher).copied().unwrap_or(0),
                launched: launched.get(&launcher).copied().unwrap_or(0),
                calls: calls.get(&launcher).cloned().unwrap_or_else(|| vec![0; CALL_HOURS]),
                launcher,
            }
        };
        let of = |kind: &str, tokens: &crate::tokens::Tokens| -> Vec<Caller> {
            tokens.names().iter().map(|n| caller(format!("{kind}:{n}"), tokens.person_of(n))).collect()
        };
        let mut callers = of("client", &self.client_tokens);
        callers.extend(of("app", &self.app_tokens));
        callers.extend(of("node", &self.node_tokens));
        Ok(Used { first_hour_ms, callers })
    }

    pub(crate) async fn stored_policies(&self) -> Result<Vec<Policy>, Status> {
        let stored = self.db.policies().await.map_err(internal)?;
        Ok(stored
            .into_iter()
            .map(|(id, text, updated_ms, updated_by)| Policy { id, text, updated_ms, updated_by })
            .collect())
    }

    /// What a request comes to under the policies in force and, with a change of a stored one, under that:
    /// allowed or not and which policies decided it. Nothing is saved.
    pub(crate) fn try_policies(
        &self,
        principal: (&str, &str),
        action: &str,
        resource: (&str, &str),
        context: serde_json::Value,
        change: Option<(&str, Option<&str>)>,
    ) -> Result<(Trial, Option<Trial>), Status> {
        let run = |stored: &[(String, String)]| {
            let trial = self.authz.trial(stored, principal, action, resource, context.clone());
            trial.map_err(|e| Status::invalid_argument(format!("{e:#}")))
        };
        let now = run(&self.authz.stored())?;
        Ok((now, change.map(|(id, text)| run(&self.stored_with(id, text))).transpose()?))
    }

    /// Puts `stored` in force, with nobody else at them, then records the change in the database; a change that does
    /// not fit the schema is refused, and one the database does not take is undone.
    async fn change_policies(
        &self,
        stored: Vec<(String, String)>,
        write: impl std::future::Future<Output = anyhow::Result<()>>,
    ) -> Result<(), Status> {
        let before: Vec<(String, String)> =
            self.db.policies().await.map_err(internal)?.into_iter().map(|(id, text, ..)| (id, text)).collect();
        self.authz.set_stored(stored).map_err(|e| Status::invalid_argument(format!("{e:#}")))?;
        if let Err(e) = write.await {
            let _ = self.authz.set_stored(before);
            return Err(internal(e));
        }
        self.live.tell(News::Rights);
        Ok(())
    }

    /// The stored policies with `id` set to `text` (added or replaced), or without it; checked
    /// as a whole against the schema, in force at once.
    pub(crate) fn stored_with(&self, id: &str, text: Option<&str>) -> Vec<(String, String)> {
        let mut stored: Vec<(String, String)> = self.authz.stored().into_iter().filter(|(i, _)| i != id).collect();
        if let Some(text) = text {
            stored.push((id.to_string(), text.to_string()));
        }
        stored.sort();
        stored
    }

    /// Stores a policy under `id`, replacing one there, once the set it makes fits the schema;
    /// `by` is who set it (ADR-0081, phase item 8; the admin page's, item 21).
    pub(crate) async fn store_policy(&self, id: &str, text: &str, by: &str) -> Result<(), Status> {
        if !(1..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(Status::invalid_argument("a policy id is 1 to 64 letters, digits, - or _"));
        }
        let _changing = self.changing.lock().await;
        let stored = self.stored_with(id, Some(text));
        self.change_policies(stored, self.db.set_policy(id, text, now_ms(), by)).await?;
        tracing::info!(%by, policy = %id, "policy set");
        Ok(())
    }

    /// Removes a stored policy.
    pub(crate) async fn remove_policy(&self, id: &str, by: &str) -> Result<(), Status> {
        let _changing = self.changing.lock().await;
        if !self.authz.stored().iter().any(|(i, _)| i == id) {
            return Err(Status::not_found(format!("no stored policy {id}")));
        }
        let stored = self.stored_with(id, None);
        let db = self.db.clone();
        let owned = id.to_string();
        self.change_policies(stored, async move { db.delete_policy(&owned).await.map(|_| ()) }).await?;
        tracing::info!(%by, policy = %id, "policy removed");
        Ok(())
    }
}
