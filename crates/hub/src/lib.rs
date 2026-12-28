//! The saarthi hub: records every node's sessions, events and health, and passes a person's
//! decisions and prompts from a client to the node that holds the session.

pub mod accounts;
pub mod activity;
#[cfg(feature = "admin")]
pub mod admin;
pub mod agents;
pub mod apps;
pub mod authz;
pub mod claude_api;
pub mod config;
mod control;
pub mod db;
pub mod drafts;
pub mod finished;
pub mod fork;
pub mod invites;
pub mod keep;
pub mod labels;
mod line;
pub mod live;
pub mod migrate;
pub mod node_service;
pub mod notify;
mod owner;
pub mod people;
pub mod quotas;
pub mod record;
pub mod reindex;
pub mod search;
pub mod servers;
pub mod socket;
pub mod spent;
pub mod stats;
pub mod tokens;
pub mod tunnel;
pub mod who;

use std::collections::HashMap;
use std::time::Duration;

use anyhow::Result;
use saarthi_proto::MESSAGE_MOST;
use saarthi_proto::control::v1::control_service_server::ControlServiceServer;
use saarthi_proto::control::v2::{
    accounts_server::AccountsServer, admin_server::AdminServer, hub_server::HubServer, labels_server::LabelsServer,
    nodes_server::NodesServer, notifications_server::NotificationsServer, quotas_server::QuotasServer,
    requests_server::RequestsServer, sessions_server::SessionsServer, stats_server::StatsServer,
    watch_server::WatchServer,
};
use saarthi_proto::node::v2::node_service_server::NodeServiceServer;
use tokio::net::TcpListener;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::TcpListenerStream;

use crate::node_service::{Hub, now_ms};

/// Both services. Who calls is found before each call, and the call noted (phase PHS-20261126-f3e51h item 19), with
/// HTTP/2 pings from the hub's side too: a node or phone that vanished is found within half
/// a minute instead of when the OS gives up on the connection (phase 1.5 item 15).
fn router(hub: Hub) -> tonic::transport::server::Router<tower_layer::Stack<activity::Layer, tower_layer::Identity>> {
    let noted = activity::Layer(hub.clone());
    tonic::transport::Server::builder()
        .http2_keepalive_interval(Some(std::time::Duration::from_secs(15)))
        .http2_keepalive_timeout(Some(std::time::Duration::from_secs(10)))
        .tcp_keepalive(Some(std::time::Duration::from_secs(30)))
        .layer(noted)
        .add_service(NodeServiceServer::new(hub.clone()).max_decoding_message_size(MESSAGE_MOST))
        .add_service(ControlServiceServer::new(hub.clone()))
        .add_service(HubServer::new(hub.clone()))
        .add_service(NodesServer::new(hub.clone()))
        .add_service(SessionsServer::new(hub.clone()).max_decoding_message_size(MESSAGE_MOST))
        .add_service(RequestsServer::new(hub.clone()))
        .add_service(WatchServer::new(hub.clone()))
        .add_service(AccountsServer::new(hub.clone()))
        .add_service(QuotasServer::new(hub.clone()))
        .add_service(StatsServer::new(hub.clone()))
        .add_service(LabelsServer::new(hub.clone()))
        .add_service(NotificationsServer::new(hub.clone()))
        .add_service(AdminServer::new(hub.clone()))
        .add_service(node_service::Before030(hub))
}

/// Serves both services on a TCP listener until the task is dropped: the host's own
/// network, and so the host's tailscaled (ADR-0004).
pub async fn serve(listener: TcpListener, hub: Hub) -> Result<()> {
    // An answer in several pieces waited 40 ms before its last, for the caller's word that it had the others.
    let at_once = TcpListenerStream::new(listener).map(|c| c.inspect(|c| drop(c.set_nodelay(true))));
    router(hub).serve_with_incoming(at_once).await?;
    Ok(())
}

/// Serves both services on `port` of an embedded tailnet identity (ADR-0048). Each
/// request carries the caller's [`saarthi_tailnet::Remote`].
pub async fn serve_tailnet(tailnet: &std::sync::Arc<saarthi_tailnet::Tailnet>, port: u16, hub: Hub) -> Result<()> {
    router(hub).serve_with_incoming(tailnet.incoming(port)?).await?;
    Ok(())
}

/// Sends the reminder for every account whose token is within a month of expiring that has not had
/// one for its current expiry date (ADR-0039). Run at start and then hourly.
pub async fn remind_expiring(hub: &Hub) -> Result<()> {
    let now = now_ms();
    let names = hub.accounts.names();
    for t in hub.db.accounts(&names).await? {
        if hub.db.claim_expiry_reminder(&t.name, now).await? {
            tracing::info!(account = %t.name, expires_ms = t.expires_ms, "account expiry reminder");
            hub.notifier.token_expiry(&t.name, t.expires_ms, now);
        }
    }
    Ok(())
}

/// How long the hub waits for a node to run a usage probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);

/// Usage probes (ADR-0043): keeps every account's windows fresh by having
/// the node named `node` run one throwaway Haiku turn under each, about every `every`
/// (each wait drawn between 85% and 115% of it), skipping an account a real session has
/// reported on within 85% of `every`. The first probes after a start come within
/// `first_within`, spread out. Runs until the hub stops; a node offline or a probe failing
/// only waits for the next round.
pub async fn run_usage_probes(hub: Hub, node: String, every: Duration, first_within: Duration) {
    let mut next: HashMap<String, i64> = HashMap::new();
    let tick = (every / 8).clamp(Duration::from_millis(100), Duration::from_secs(30));
    let mut ticks = tokio::time::interval(tick);
    loop {
        ticks.tick().await;
        if let Err(e) = probe_due(&hub, &node, every, first_within, &mut next).await {
            tracing::warn!(error = %format!("{e:#}"), "usage probes failed");
        }
    }
}

/// A random time between 85% and 115% of `every`, in ms.
fn spread(every: Duration) -> i64 {
    let base = every.as_millis() as i64;
    let r = (uuid::Uuid::new_v4().as_u128() % 301) as i64; // 0..=300
    base * (850 + r) / 1000
}

async fn probe_due(
    hub: &Hub,
    node: &str,
    every: Duration,
    first_within: Duration,
    next: &mut HashMap<String, i64>,
) -> Result<()> {
    use saarthi_proto::node::v2::{Account, Probe, command};
    let now = now_ms();
    let Some(node_id) = hub.db.nodes().await?.into_iter().find(|n| n.name == node).map(|n| n.id) else {
        return Ok(());
    };
    if hub.live.offers(&node_id).await.is_none() {
        return Ok(());
    }
    let names = hub.accounts.names();
    let fresh = every.as_millis() as i64 * 85 / 100;
    for t in hub.db.accounts(&names).await? {
        // Only a subscription has windows.
        if t.provider != servers::ANTHROPIC {
            continue;
        }
        let first = first_within.as_millis().max(1);
        let at = *next.entry(t.name.clone()).or_insert_with(|| now + (uuid::Uuid::new_v4().as_u128() % first) as i64);
        if now < at {
            continue;
        }
        if let Some(w) = &t.windows
            && now - w.time_ms < fresh
        {
            // A session under the token reported its windows lately.
            next.insert(t.name.clone(), w.time_ms + spread(every));
            continue;
        }
        next.insert(t.name.clone(), now + spread(every));
        // The name only: the node relays the probe's request through the hub (ADR-0051).
        let action =
            command::Action::Probe(Probe { account: Some(Account { name: t.name.clone(), ..Default::default() }) });
        let result = match hub.live.command_within(&node_id, "", action, PROBE_TIMEOUT).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(account = %t.name, error = %e.message(), "usage probe not run");
                continue;
            }
        };
        if !result.ok {
            tracing::warn!(account = %t.name, error = %result.error, "usage probe failed");
            continue;
        }
        let Some(w) = result.windows.and_then(|w| accounts::windows(&w, now_ms())) else {
            tracing::warn!(account = %t.name, "usage probe reported no windows");
            continue;
        };
        tracing::info!(account = %t.name, five_hour = ?w.five_hour_pct, seven_day = ?w.seven_day_pct, "usage probe");
        hub.db.record_account_windows(&t.name, "", &w).await?;
        hub.notifier.token_usage(&t.name, &node_id, &w).await;
    }
    Ok(())
}
