//! What stays open: what a client is told of, and what it holds to end it.

use saarthi_proto::control::v1::*;
use saarthi_proto::event::v2::Event;
use tokio::sync::watch;

use super::error::CoreError;
use super::types::{Change, HeaderInfo};

/// Receives the hub's changes to nodes, sessions and pending requests.
#[uniffi::export(with_foreign)]
pub trait WatchListener: Send + Sync {
    fn on_change(&self, change: Change);
    /// The stream ended; list again and watch again.
    fn on_error(&self, message: String);
}

/// Receives the hub's notifications on a held stream (ADR-0075).
#[uniffi::export(with_foreign)]
pub trait NotificationListener: Send + Sync {
    /// One notification, as the JSON a UnifiedPush endpoint would get.
    fn on_notification(&self, push_json: String);
    /// The hub's keep-alive: the stream is still open.
    fn on_beat(&self);
    /// The stream ended; open it again.
    fn on_error(&self, message: String);
}

/// Receives a session's events, first the one that says where they begin.
pub trait EventListener: Send + Sync {
    fn on_event(&self, event: Event);
    fn on_error(&self, message: String);
}

/// Receives a terminal's output (ADR-0054, ADR-0078): first the shell it attached to, then
/// the shell's screen as it is and its bytes as they come; then once either why the shell
/// ended, or that the stream was lost while the shell may well go on, to attach to again.
#[uniffi::export(with_foreign)]
pub trait TerminalListener: Send + Sync {
    /// The shell attached to, by the id its node's holder gives it; a node older than 0.22
    /// sends none.
    fn on_attached(&self, shell_id: String);
    fn on_output(&self, bytes: Vec<u8>);
    /// The shell ended, or could not start or be found: nothing to attach to again.
    fn on_ended(&self, reason: String);
    /// The stream went (the connection, the hub, the node), not the shell.
    fn on_dropped(&self, reason: String);
}

/// An open terminal on a node: what is typed goes in, in order; closing it, or dropping it,
/// ends the shell.
#[derive(uniffi::Object)]
pub struct TerminalHandle {
    pub(super) up: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedSender<TerminalUp>>>,
}

#[uniffi::export]
impl TerminalHandle {
    /// Bytes for the shell: typed text, or a key's sequence.
    pub fn input(&self, bytes: Vec<u8>) {
        self.send(saarthi_proto::node::v2::TerminalIn { input: bytes, ..Default::default() });
    }

    /// The window's new size in cells, and in pixels for programs that draw images (0 if
    /// unknown).
    pub fn resize(&self, cols: u32, rows: u32, width_px: u32, height_px: u32) {
        if cols > 0 && rows > 0 {
            self.send(saarthi_proto::node::v2::TerminalIn { cols, rows, width_px, height_px, ..Default::default() });
        }
    }

    /// Detaches from the shell, which goes on in its holder (ADR-0078). (Not `close`: UniFFI
    /// gives every object a `close` that frees it.)
    pub fn hang_up(&self) {
        if let Ok(mut up) = self.up.lock() {
            up.take();
        }
    }
}

impl TerminalHandle {
    fn send(&self, m: saarthi_proto::node::v2::TerminalIn) {
        if let Ok(up) = self.up.lock()
            && let Some(up) = up.as_ref()
        {
            let _ = up.send(TerminalUp { node_id: String::new(), r#in: Some(m), shell_id: String::new() });
        }
    }
}

/// A running watch or session stream; dropping it or calling `cancel` stops it.
#[derive(uniffi::Object)]
pub struct Subscription {
    pub(super) stop: watch::Sender<bool>,
}

#[uniffi::export]
impl Subscription {
    pub fn cancel(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

/// A node service's answer (ADR-0052): its status and headers at once, its body read
/// piece by piece as the service writes it.
#[derive(uniffi::Object)]
pub struct ServiceResponse {
    pub(super) status: u32,
    pub(super) headers: Vec<HeaderInfo>,
    pub(super) body: tokio::sync::Mutex<Option<tonic::Streaming<ServiceResponsePart>>>,
    pub(super) stop: watch::Sender<bool>,
}

#[uniffi::export(async_runtime = "tokio")]
impl ServiceResponse {
    pub fn status(&self) -> u32 {
        self.status
    }

    pub fn headers(&self) -> Vec<HeaderInfo> {
        self.headers.clone()
    }

    /// The next piece of the body, as it arrives; `None` at its end or once cancelled.
    pub async fn read(&self) -> Result<Option<Vec<u8>>, CoreError> {
        let mut stopped = self.stop.subscribe();
        let mut body = self.body.lock().await;
        loop {
            if *stopped.borrow_and_update() {
                *body = None;
                return Ok(None);
            }
            let Some(stream) = body.as_mut() else {
                return Ok(None);
            };
            tokio::select! {
                _ = stopped.changed() => continue,
                m = stream.message() => match m {
                    Ok(Some(p)) if p.body.is_empty() => continue,
                    Ok(Some(p)) => return Ok(Some(p.body)),
                    Ok(None) => {
                        *body = None;
                        return Ok(None);
                    }
                    Err(s) => {
                        *body = None;
                        return Err(s.into());
                    }
                },
            }
        }
    }

    /// Stops the answer: a read waiting returns `None`, and the stream to the node closes.
    pub fn cancel(&self) {
        let _ = self.stop.send(true);
    }
}
