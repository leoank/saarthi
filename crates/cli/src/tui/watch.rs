//! What is followed: the hub's changes, the session open full screen and the one previewed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use saarthi_core::opened::{OpenedListener, OpenedSession};
use saarthi_core::{ContextUsage, ModelInUse, ModelTotals, QueuedPrompt};
use saarthi_proto::control::v1::*;
use tokio::sync::mpsc;

use super::CALL;
use super::state::{self, State};
use crate::ctl::Client;

/// What an open session's stream and its older pages report.
pub(super) enum FromSession {
    Changed,
    Older(Result<bool, String>),
    Error(String),
    Model(ModelInUse),
    Context(ContextUsage),
    Usage(Vec<ModelTotals>),
    Queue(Vec<QueuedPrompt>),
}

/// Passes an open session's news to the event loop.
pub(super) struct Listen(pub(super) mpsc::UnboundedSender<FromSession>);

impl OpenedListener for Listen {
    fn on_changed(&self) {
        let _ = self.0.send(FromSession::Changed);
    }
    fn on_usage(&self, totals: Vec<ModelTotals>) {
        let _ = self.0.send(FromSession::Usage(totals));
    }
    fn on_context(&self, context: ContextUsage) {
        let _ = self.0.send(FromSession::Context(context));
    }
    fn on_queue(&self, queued: Vec<QueuedPrompt>) {
        let _ = self.0.send(FromSession::Queue(queued));
    }
    fn on_model(&self, model: ModelInUse) {
        let _ = self.0.send(FromSession::Model(model));
    }
    fn on_error(&self, message: String) {
        let _ = self.0.send(FromSession::Error(message));
    }
}

pub(super) fn cost(totals: &[ModelTotals]) -> f64 {
    totals.iter().map(|t| t.cost_usd).sum()
}

/// The session open full screen and how to reach the hub for it: the core's client, made on
/// the first open.
#[derive(Default)]
pub(super) struct Open {
    pub(super) hub: Option<Arc<saarthi_core::Hub>>,
    pub(super) session: Option<Arc<OpenedSession>>,
    /// The session's own, while `session` is that of one of its agents.
    pub(super) under: Option<Arc<OpenedSession>>,
    /// The session the Agents tab previews, once its conversation is followed (item 12); the
    /// one the cursor rests on, being started; and a count that moves each time the preview
    /// changes, so a start overtaken by the cursor is dropped.
    pub(super) preview: Option<((String, String), Arc<OpenedSession>)>,
    pub(super) preview_want: Option<(String, String)>,
    pub(super) preview_gen: Arc<std::sync::atomic::AtomicU64>,
}

/// How long the cursor rests on a session before its conversation is followed.
const PREVIEW_REST: Duration = Duration::from_millis(200);

/// A preview's start, finished in the background: the conversation followed, or why not.
pub(super) struct PreviewReady {
    pub(super) at: u64,
    pub(super) key: (String, String),
    pub(super) hub: Option<Arc<saarthi_core::Hub>>,
    pub(super) got: Result<Arc<OpenedSession>, String>,
    /// Its usage by the accounts that served it (item 21), when the hub answered.
    pub(super) usage: Option<state::AccountUsage>,
}

/// Follows the conversation of the session the Agents tab previews, and stops following the
/// last one (item 12). Nothing here waits: once the cursor has rested, a task reaches the
/// hub if it must, reads the session's cache and starts its stream, and hands the result
/// back (pre-review T17); a session the cursor only passes over is never read or written.
pub(super) fn sync_preview(
    address: &crate::route::Route,
    token: &str,
    open: &mut Open,
    preview_tx: &mpsc::UnboundedSender<FromSession>,
    ready_tx: &mpsc::UnboundedSender<PreviewReady>,
    want: Option<(String, String)>,
) {
    if want == open.preview_want {
        return;
    }
    end_preview(open, false);
    open.preview_want = want.clone();
    let Some(key) = want else { return };
    let at = open.preview_gen.load(std::sync::atomic::Ordering::SeqCst);
    let (moves, preview_tx, ready_tx) = (open.preview_gen.clone(), preview_tx.clone(), ready_tx.clone());
    let (hub, address, token) = (open.hub.clone(), address.clone(), token.to_string());
    tokio::spawn(async move {
        tokio::time::sleep(PREVIEW_REST).await;
        let current = || moves.load(std::sync::atomic::Ordering::SeqCst) == at;
        if !current() {
            return;
        }
        let made = hub.is_none();
        let hub = match hub {
            Some(h) => h,
            None => match tokio::time::timeout(CALL, address.core_hub(&token)).await {
                Ok(Ok(h)) => h,
                Ok(Err(e)) => {
                    return drop(ready_tx.send(PreviewReady {
                        at,
                        key,
                        hub: None,
                        got: Err(format!("the hub: {e:#}")),
                        usage: None,
                    }));
                }
                Err(_) => {
                    return drop(ready_tx.send(PreviewReady {
                        at,
                        key,
                        hub: None,
                        got: Err("the hub did not answer".into()),
                        usage: None,
                    }));
                }
            },
        };
        let (node, session) = key.clone();
        let cache = cache_dir().map(|d| d.join(format!("{node}_{session}.json")).to_string_lossy().into_owned());
        let Ok(o) = tokio::task::spawn_blocking(move || OpenedSession::new(node, session, false, cache)).await else {
            return;
        };
        // A failed start is said, not left as "coming…" for ever (T18).
        let got = match tokio::time::timeout(CALL, o.start(hub.clone(), Arc::new(Listen(preview_tx)))).await {
            Ok(Ok(())) => Ok(o.clone()),
            Ok(Err(e)) => Err(format!("its conversation: {e}")),
            Err(_) => Err("its conversation: the hub did not answer".into()),
        };
        if !current() {
            o.stop();
            return;
        }
        // Its tokens by account: in (with the cache) and out.
        let usage = match tokio::time::timeout(CALL, hub.session_usage(key.0.clone(), key.1.clone())).await {
            Ok(Ok(st)) => {
                Some(st.groups.into_iter().map(|g| (g.key, g.input + g.cache_read + g.cache_write, g.output)).collect())
            }
            _ => None,
        };
        let _ = ready_tx.send(PreviewReady { at, key, hub: made.then_some(hub), got, usage });
    });
}

/// A preview's start come back: followed if the cursor still rests on it.
pub(super) fn preview_ready(open: &mut Open, state: &mut State, r: PreviewReady) {
    if let Some(h) = r.hub {
        open.hub.get_or_insert(h);
    }
    let current = r.at == open.preview_gen.load(std::sync::atomic::Ordering::SeqCst)
        && open.preview_want.as_ref() == Some(&r.key);
    if current && let Some(u) = r.usage {
        state.preview_usage = Some((r.key.clone(), u));
    }
    match (r.got, current) {
        (Ok(o), true) => {
            o.apply();
            open.preview = Some((r.key, o));
        }
        (Ok(o), false) => o.stop(),
        (Err(e), true) => state.say(format!("the preview: {e}"), true),
        (Err(_), false) => {}
    }
}

/// Stops following the previewed session; what it holds goes to the cache off the loop, or
/// at once with `now` (before the same session opens full screen, or the TUI quits).
pub(super) fn end_preview(open: &mut Open, now: bool) {
    open.preview_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    open.preview_want = None;
    if let Some((_, p)) = open.preview.take() {
        p.stop();
        if now {
            let _ = p.save();
        } else {
            tokio::task::spawn_blocking(move || {
                let _ = p.save();
            });
        }
    }
}

/// Where an open session's items are kept between runs: `$XDG_CACHE_HOME/saarthi/tui`, else
/// `~/.cache/saarthi/tui`.
pub(super) fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let dir = base.join("saarthi").join("tui");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// What the watch task reports.
pub(super) enum Watched {
    /// The stream is open: reload everything, then follow updates.
    Up,
    Update(Box<update::Body>),
    /// The stream ended; it is retried.
    Down(String),
}

/// Follows `Watch`, reconnecting every few seconds after it ends.
pub(super) async fn watch(mut c: Client, tx: mpsc::Sender<Watched>) {
    loop {
        let why = match c.watch(WatchRequest::default()).await {
            Ok(stream) => {
                if tx.send(Watched::Up).await.is_err() {
                    return;
                }
                let mut stream = stream.into_inner();
                loop {
                    match stream.message().await {
                        Ok(Some(u)) => {
                            if let Some(body) = u.body
                                && tx.send(Watched::Update(Box::new(body))).await.is_err()
                            {
                                return;
                            }
                        }
                        Ok(None) => break "the hub closed the stream".to_string(),
                        Err(e) => break e.message().to_string(),
                    }
                }
            }
            Err(e) => e.message().to_string(),
        };
        if tx.send(Watched::Down(why)).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
