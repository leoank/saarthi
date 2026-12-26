//! What a person is told of when no client is open.

use std::time::Duration;

use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tonic::Status;

use super::{Stream_, async_stream, internal};
use crate::authz::Res;
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// How often an empty notification goes out on a held stream, so a dead link is noticed
/// and a quiet one stays open through NATs and the phone's radio.
const NOTIFICATION_BEAT: Duration = Duration::from_secs(45);

impl Hub {
    /// The pushes as an endpoint would get them, for as long as the client holds on (ADR-0075).
    pub(crate) async fn pushes(&self, client: &Who) -> Result<Stream_<String>, Status> {
        self.authz.check(client, "Notifications", Res::Hub, json!({}))?;
        let mut held = self.notifier.hold(&client.to_string());
        let (notifier, client) = (self.notifier.clone(), client.to_string());
        tracing::info!(%client, "holds the notifications stream");
        let stream = async_stream(move |tx| async move {
            let mut beat = tokio::time::interval(NOTIFICATION_BEAT);
            loop {
                let next = tokio::select! {
                    m = held.messages.recv() => match m {
                        // Only what the policies let this client hear of (phase item 10).
                        Ok(m) => match serde_json::from_str(&m.body) {
                            Ok(push) if !notifier.hears(Some(&client), &push, &m.holds) => continue,
                            _ => m.body.clone(),
                        },
                        // Missed some: carry on with the next; what was missed shows in the app.
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => return,
                    },
                    _ = beat.tick() => String::new(),
                    // Gone: let go at once, so the next message goes to its endpoints.
                    _ = tx.closed() => {
                        tracing::info!(%client, "let go of the notifications stream");
                        return;
                    }
                };
                if tx.send(Ok(next)).await.is_err() {
                    tracing::info!(%client, "let go of the notifications stream");
                    return;
                }
            }
        });
        Ok(stream)
    }

    /// Adds a UnifiedPush endpoint, or removes it.
    pub(crate) async fn push_to(&self, client: &Who, endpoint: &str, unregister: bool) -> Result<(), Status> {
        self.authz.check(client, "RegisterPush", Res::Hub, json!({}))?;
        let url = reqwest::Url::parse(endpoint).map_err(|_| Status::invalid_argument("the endpoint is not a URL"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Status::invalid_argument("the endpoint must be http or https"));
        }
        if crate::notify::names_this_machine(&url) && !self.authz.is_admin(&client.to_string()) {
            return Err(Status::invalid_argument("the endpoint is the hub's own machine"));
        }
        if unregister {
            self.db.remove_push_endpoint(endpoint).await.map_err(internal)?;
        } else {
            self.db.add_push_endpoint(&client.to_string(), endpoint, now_ms()).await.map_err(internal)?;
        }
        tracing::info!(%client, %unregister, "push endpoint");
        Ok(())
    }
}
