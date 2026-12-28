//! Accounts, statistics, labels and notifications.

use saarthi_harness::KNOWN;
use saarthi_proto::control::v1;
use saarthi_proto::control::v2::accounts_server::Accounts;
use saarthi_proto::control::v2::labels_server::Labels;
use saarthi_proto::control::v2::notifications_server::Notifications;
use saarthi_proto::control::v2::quotas_server::Quotas;
use saarthi_proto::control::v2::stats_server::Stats;
use saarthi_proto::control::v2::*;
use saarthi_proto::event::v2::{Window, Windows};
use serde_json::json;
use tokio_stream::StreamExt;
use tonic::{Request, Response, Status};

use super::super::Stream_;
use super::internal;
use crate::authz::Res;
use crate::labels;
use crate::node_service::Hub;
use crate::quotas::{Period, Stand, Whom};
use crate::stats::{GroupBy as By, Scope};
use crate::who::Who;

impl Hub {
    async fn one_account(&self, client: &Who, name: &str) -> Result<Response<Account>, Status> {
        let account = self.accounts_for(client).await?.into_iter().find(|a| a.name == name);
        let account = account.ok_or_else(|| Status::not_found(format!("the hub has no account named {name}")))?;
        Ok(Response::new(self.account_for(client, account)))
    }

    fn account_for(&self, client: &Who, a: crate::accounts::Account) -> Account {
        let may = |action| self.authz.allows(client, action, Res::Account(&a.name), json!({}));
        let window = |name: &str, used_pct: Option<f64>, resets_s| {
            used_pct.is_some().then(|| Window { name: name.into(), used_pct, resets_s })
        };
        let windows = a.windows.as_ref().map(|w| {
            let five = window("five_hour", w.five_hour_pct, w.five_hour_resets_s);
            let seven = window("seven_day", w.seven_day_pct, w.seven_day_resets_s);
            Windows { windows: five.into_iter().chain(seven).collect() }
        });
        Account {
            can_set: may("SetAccountExpiry") && may("SetAccountModel"),
            can_share: may("ShareAccount"),
            harnesses: KNOWN
                .iter()
                .map(|h| h.id())
                .filter(|h| self.goes_under(h, &a.name))
                .map(str::to_string)
                .collect(),
            shared_with: a.shared_with,
            windows_ms: a.windows.map(|w| w.time_ms).unwrap_or_default(),
            windows,
            kind: match a.kind.as_str() {
                "oauth-token" => account::Kind::OauthToken,
                "api-key" => account::Kind::ApiKey,
                _ => account::Kind::Unspecified,
            }
            .into(),
            name: a.name,
            provider: a.provider,
            person: a.person,
            first_seen_ms: a.first_seen_ms,
            expires_ms: a.expires_ms,
            expiry_set: a.expiry_set,
            default_model: a.default_model,
        }
    }
}

#[tonic::async_trait]
impl Accounts for Hub {
    async fn list(&self, request: Request<ListAccountsRequest>) -> Result<Response<ListAccountsResponse>, Status> {
        let client = self.client(&request)?;
        let accounts = self.accounts_for(&client).await?.into_iter().map(|a| self.account_for(&client, a)).collect();
        Ok(Response::new(ListAccountsResponse { accounts }))
    }

    async fn set(&self, request: Request<SetAccountDefaultsRequest>) -> Result<Response<Account>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.sees_account(&client, &r.name)?;
        let expires = r.expires_ms.map(|ms| (ms > 0).then_some(ms));
        Hub::set_account(self, &client, &r.name, expires, r.default_model.as_deref()).await?;
        self.one_account(&client, &r.name).await
    }

    async fn share(&self, request: Request<ShareAccountRequest>) -> Result<Response<Account>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.share_account(&client, &r.name, &r.person, r.ends).await?;
        self.one_account(&client, &r.name).await
    }

    async fn models(&self, request: Request<ModelsRequest>) -> Result<Response<ModelsResponse>, Status> {
        let client = self.client(&request)?;
        let account = request.into_inner().account;
        if !account.is_empty() {
            self.sees_account(&client, &account)?;
        }
        let (account, models) = self.models_of(&client, account).await?;
        let model = |m: v1::Model| Model {
            id: m.id,
            name: m.display_name,
            line: m.line,
            efforts: m.efforts,
            created_ms: m.created_ms,
        };
        Ok(Response::new(ModelsResponse { account, models: models.into_iter().map(model).collect() }))
    }
}

const PERIODS: [(Period, quota::Period); 5] = [
    (Period::FiveHour, quota::Period::FiveHours),
    (Period::SevenDay, quota::Period::SevenDays),
    (Period::Day, quota::Period::Day),
    (Period::Week, quota::Period::Week),
    (Period::Month, quota::Period::Month),
];

/// A quota and how it stands, as a client is told of it.
fn quota(s: &Stand, yours: f64, can_set: bool) -> Quota {
    let q = &s.quota;
    let period = PERIODS.iter().find(|(p, _)| *p == q.period).expect("all are there").1;
    Quota {
        id: q.id.clone(),
        account: q.account.clone(),
        whom: Some(match &q.whom {
            Whom::Label(key, value) => quota::Whom::Label(quota::OfLabel { key: key.clone(), value: value.clone() }),
            Whom::Client(name) => quota::Whom::Client(name.clone()),
            Whom::Person(name) => quota::Whom::Person(name.clone()),
        }),
        period: period.into(),
        most: q.most,
        zone: q.zone.clone(),
        only_warns: q.warns,
        set_by: q.set_by.clone(),
        set_ms: q.set_ms,
        used: s.used,
        until_ms: s.until_ms.unwrap_or_default(),
        can_set,
        words: s.words(),
        yours,
    }
}

#[tonic::async_trait]
impl Quotas for Hub {
    async fn list(&self, request: Request<ListQuotasRequest>) -> Result<Response<ListQuotasResponse>, Status> {
        let client = self.client(&request)?;
        let all = self.quotas_for(&client).await?;
        let quotas =
            all.iter().map(|(s, yours)| quota(s, *yours, self.sets_quotas(&client, &s.quota.account))).collect();
        let mut unread = self.quotas.unread();
        unread.retain(|(account, _)| {
            self.authz.knows_all(&client, account) && all.iter().any(|(s, _)| s.quota.account == *account)
        });
        let unread =
            unread.into_iter().map(|(account, answers)| list_quotas_response::Unread { account, answers }).collect();
        let windows = self.windows_for(&client).await?;
        Ok(Response::new(ListQuotasResponse { quotas, unread, windows }))
    }

    async fn set(&self, request: Request<SetQuotaRequest>) -> Result<Response<Quota>, Status> {
        let client = self.client(&request)?;
        let q = request.into_inner().quota.unwrap_or_default();
        let period = PERIODS.iter().find(|(_, p)| *p == q.period()).map(|(p, _)| *p);
        let set = crate::quotas::Quota {
            whom: match q.whom {
                Some(quota::Whom::Label(l)) => Whom::Label(l.key, l.value),
                Some(quota::Whom::Client(name)) => Whom::Client(name),
                Some(quota::Whom::Person(name)) => Whom::Person(name),
                None => return Err(Status::invalid_argument("a quota is a label's, a client's or a person's")),
            },
            period: period.ok_or_else(|| Status::invalid_argument("a quota has a period"))?,
            id: q.id,
            account: q.account,
            most: q.most,
            zone: if q.zone.is_empty() { "UTC".into() } else { q.zone },
            warns: q.only_warns,
            set_by: String::new(),
            set_ms: 0,
        };
        let id = self.set_quota(&client, set).await?.quota.id;
        let (stand, yours) = self
            .quotas_for(&client)
            .await?
            .into_iter()
            .find(|(s, _)| s.quota.id == id)
            .ok_or_else(|| Status::not_found(format!("no quota {id}")))?;
        Ok(Response::new(quota(&stand, yours, true)))
    }

    async fn remove(&self, request: Request<RemoveQuotaRequest>) -> Result<Response<RemoveQuotaResponse>, Status> {
        let client = self.client(&request)?;
        self.remove_quota(&client, &request.into_inner().id).await?;
        Ok(Response::new(RemoveQuotaResponse {}))
    }
}

/// The label that a request is about when it names none.
fn or_project(label: String) -> String {
    if label.is_empty() { "project".into() } else { label }
}

#[tonic::async_trait]
impl Stats for Hub {
    async fn query(&self, request: Request<StatsRequest>) -> Result<Response<StatsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let by = match r.group_by() {
            GroupBy::Unspecified => By::Label(or_project(r.label)),
            GroupBy::Node => By::Node,
            GroupBy::Account => By::Account,
            GroupBy::Model => By::Model,
            GroupBy::Directory => By::Directory,
            GroupBy::Launcher => By::Launcher,
        };
        let scope = Scope {
            since_ms: r.since_ms,
            until_ms: if r.until_ms > 0 { r.until_ms } else { i64::MAX },
            filter: self.filter_of(&client, r.filter).await?,
        };
        let mut all = self.stats_of(&client, &scope, &by).await?;
        // An account goes by one name everywhere here.
        let own = |key: &mut String| {
            if key == crate::stats::OWN_LOGIN {
                *key = super::LOCAL.into();
            }
        };
        for g in all.groups.iter_mut().chain(&mut all.total) {
            if by == By::Account {
                own(&mut g.key);
            }
            g.by_account.iter_mut().for_each(|s| own(&mut s.key));
        }
        Ok(Response::new(all))
    }
}

#[tonic::async_trait]
impl Labels for Hub {
    async fn rules(&self, request: Request<RulesRequest>) -> Result<Response<RulesResponse>, Status> {
        let rules = Hub::rules(self, &self.client(&request)?).await?;
        let rule = |r: labels::Rule| Rule {
            id: r.id,
            cwd: r.cwd,
            remote: r.remote,
            node: r.node,
            labels: r.labels.into_iter().collect(),
            everyone: r.person.is_empty(),
            person: r.person,
            set_by: r.set_by,
            set_ms: r.set_ms,
        };
        Ok(Response::new(RulesResponse { rules: rules.into_iter().map(rule).collect() }))
    }

    async fn set_rule(&self, request: Request<SetRuleRequest>) -> Result<Response<SetRuleResponse>, Status> {
        let client = self.client(&request)?;
        let SetRuleRequest { rule, dry_run } = request.into_inner();
        let r = rule.unwrap_or_default();
        let person = match (r.everyone, r.person.as_str()) {
            (true, "") => String::new(),
            (true, _) => return Err(Status::invalid_argument("a rule is for everybody or for one person")),
            (false, "" | "me") => client.person().into(),
            (false, person) => person.into(),
        };
        let node = if r.node.is_empty() { r.node } else { self.node_called(&client, &r.node).await? };
        let labels = r.labels.into_iter().collect();
        let rule = labels::Rule { id: r.id, person, cwd: r.cwd, remote: r.remote, node, labels, ..Default::default() };
        let done = Hub::set_rule(self, &client, rule, dry_run).await?;
        Ok(Response::new(SetRuleResponse { filed: done.filed, cleared: done.cleared }))
    }

    async fn delete_rule(&self, request: Request<DeleteRuleRequest>) -> Result<Response<DeleteRuleResponse>, Status> {
        let client = self.client(&request)?;
        let done = self.remove_rule(&client, &request.into_inner().id).await?;
        Ok(Response::new(DeleteRuleResponse { cleared: done.cleared }))
    }

    async fn values(&self, request: Request<ValuesRequest>) -> Result<Response<ValuesResponse>, Status> {
        let client = self.client(&request)?;
        let label = or_project(request.into_inner().label);
        Ok(Response::new(ValuesResponse { values: self.label_values(&client, &label).await? }))
    }
}

impl Hub {
    /// The values that a label has on the sessions that a client may see, the latest first.
    pub(crate) async fn label_values(&self, client: &Who, label: &str) -> Result<Vec<values_response::Value>, Status> {
        let mut values: Vec<values_response::Value> = Vec::new();
        for s in self.db.sessions(&Default::default()).await.map_err(internal)? {
            let Some(value) = s.labels.get(label).filter(|_| self.sees(client, &s)) else { continue };
            let last_ms = s.ended_ms.unwrap_or(s.started_ms);
            match values.iter_mut().find(|v| v.value == *value) {
                Some(v) => {
                    v.sessions += 1;
                    v.last_ms = v.last_ms.max(last_ms);
                }
                None => values.push(values_response::Value { value: value.clone(), sessions: 1, last_ms }),
            }
        }
        values.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then(a.value.cmp(&b.value)));
        Ok(values)
    }
}

#[tonic::async_trait]
impl Notifications for Hub {
    type SubscribeStream = Stream_<Notification>;

    async fn subscribe(&self, request: Request<SubscribeRequest>) -> Result<Response<Self::SubscribeStream>, Status> {
        let pushes = self.pushes(&self.client(&request)?).await?;
        Ok(Response::new(Box::pin(pushes.map(|p| p.map(|push_json| Notification { push_json })))))
    }

    async fn register_push(
        &self,
        request: Request<RegisterPushRequest>,
    ) -> Result<Response<RegisterPushResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.push_to(&client, &r.endpoint, r.unregister).await?;
        Ok(Response::new(RegisterPushResponse {}))
    }
}
