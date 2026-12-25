//! A session a client has open (ADR-0083): its conversation in a [`ConversationView`], the
//! stream that fills it from the last seq it holds, older pages, the prompts sent from this
//! client until the transcript echoes them, the usage, and the cache on disk. The app and
//! `saarthi tui` both open sessions through it; what is the client's own (when a session
//! streams, how long it lingers, how many stay open) stays with the client.
//!
//! Items that arrive wait in the session until the client calls [`OpenedSession::apply`] on
//! the thread that draws, which moves them into the view: a list fetching rows a page at a
//! time never sees the view change between two of its pages, and the items never cross to
//! the client.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::conversation::{ContextUsage, ITEMS_VERSION, Item, ModelInUse, ModelTotals, QueuedPrompt, Role};
use crate::rows::ConversationView;
use crate::{CoreError, Hub, SessionListener, Subscription};

/// How many transcript lines a first open brings, and each older page.
const TAIL: u32 = 300;
/// Only the last items go to the cache on disk.
const KEPT: usize = 2000;
/// A first open's stored items show at once when the stream has been quiet this long, so a
/// list lands at the end instead of scrolling through the history as it arrives.
const QUIET: Duration = Duration::from_millis(150);

/// A prompt sent from this client, shown until the transcript echoes it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SentPrompt {
    pub text: String,
    pub time_ms: i64,
    /// What the hub said of it ("Sent · Claude takes it after the step it is in").
    pub note: Option<String>,
    /// Photos sent with it, whose paths the node adds after the text (ADR-0071).
    pub photos: u32,
}

/// Hears what an open session's stream brings.
#[uniffi::export(with_foreign)]
pub trait OpenedListener: Send + Sync {
    /// Items or an older page came, or a prompt sent from here was echoed: call `apply` on
    /// the drawing thread.
    fn on_changed(&self);
    fn on_usage(&self, totals: Vec<ModelTotals>);
    fn on_context(&self, context: ContextUsage);
    fn on_queue(&self, queued: Vec<QueuedPrompt>);
    fn on_model(&self, model: ModelInUse);
    fn on_error(&self, message: String);
}

#[derive(Default)]
struct Inner {
    last_seq: u64,
    usage: Vec<ModelTotals>,
    /// Arrived, not yet in the view.
    pending: Vec<Item>,
    /// An older page, not yet in the view.
    older: Vec<Item>,
    /// A first open gathering its stored items until the stream goes quiet.
    loading: bool,
    older_before: Option<u64>,
    older_more: bool,
    older_loading: bool,
    sending: Vec<SentPrompt>,
    delivered: Vec<String>,
    stream: Option<Arc<Subscription>>,
    /// The turn under way as this saw it start (phase PHS-20261214-rk9bm8 item 30): when the
    /// person's last prompt was written, and the output tokens counted before it.
    turn: Option<(i64, u64)>,
}

/// How far the turn under way has gone: since when, and the output tokens it has used, when
/// known (a session opened mid-turn does not know what came before it was opened).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnProgress {
    pub since_ms: i64,
    pub output_tokens: Option<u64>,
}

fn output_tokens(usage: &[ModelTotals]) -> u64 {
    usage.iter().map(|m| m.output_tokens).sum()
}

impl Inner {
    /// A prompt of the person's in the transcript: the one sent from here it echoes, if any,
    /// is delivered. With photos the node added their paths after the text.
    fn echo(&mut self, items: &[Item]) -> bool {
        let mut any = false;
        for item in items.iter().filter(|i| i.role == Role::User) {
            if let Some(k) =
                self.sending.iter().position(|s| s.text == item.text || s.photos > 0 && item.text.starts_with(&s.text))
            {
                self.sending.remove(k);
                self.delivered.push(item.text.clone());
                any = true;
            }
        }
        any
    }
}

#[derive(uniffi::Object)]
pub struct OpenedSession {
    node_id: String,
    session_id: String,
    view: Arc<ConversationView>,
    cache: Option<PathBuf>,
    inner: Arc<Mutex<Inner>>,
}

/// Feeds a stream's items into the session, and tells the client.
struct Feed {
    inner: Arc<Mutex<Inner>>,
    listener: Arc<dyn OpenedListener>,
}

impl SessionListener for Feed {
    fn on_items(&self, items: Vec<Item>, last_seq: u64) {
        let loading = {
            let mut i = self.inner.lock().unwrap();
            i.echo(&items);
            i.last_seq = last_seq;
            // a prompt of the person's starts a turn: from here its tokens are counted
            if let Some(p) = items.iter().rev().find(|it| it.role == Role::User) {
                i.turn = Some((p.time_ms, output_tokens(&i.usage)));
            }
            i.pending.extend(items);
            i.loading
        };
        if !loading {
            self.listener.on_changed();
        }
    }

    fn on_usage(&self, totals: Vec<ModelTotals>) {
        self.inner.lock().unwrap().usage = totals.clone();
        self.listener.on_usage(totals);
    }

    fn on_context(&self, context: ContextUsage) {
        self.listener.on_context(context);
    }

    fn on_queue(&self, queued: Vec<QueuedPrompt>) {
        self.listener.on_queue(queued);
    }

    fn on_model(&self, model: ModelInUse) {
        self.listener.on_model(model);
    }

    fn on_error(&self, message: String) {
        self.listener.on_error(message);
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl OpenedSession {
    /// Opens a session with what its cache at `cache_path` holds, if anything; `open_all`
    /// as [`ConversationView::new`] takes it. Nothing streams until [`Self::start`].
    #[uniffi::constructor]
    pub fn new(node_id: String, session_id: String, open_all: bool, cache_path: Option<String>) -> Arc<Self> {
        let cache = cache_path.map(PathBuf::from);
        let view = Arc::new(ConversationView::new(open_all));
        let mut inner = Inner { older_more: true, ..Default::default() };
        if let Some((items, usage, last_seq)) = cache.as_ref().and_then(load) {
            view.push(items);
            inner.usage = usage;
            inner.last_seq = last_seq;
        }
        Arc::new(Self { node_id, session_id, view, cache, inner: Arc::new(Mutex::new(inner)) })
    }

    pub fn view(&self) -> Arc<ConversationView> {
        self.view.clone()
    }

    /// Moves what arrived into the view; returns its number of rows. Call it on the thread
    /// that draws, after `on_changed` or [`Self::load_older`].
    pub fn apply(&self) -> u32 {
        let (older, pending) = {
            let mut i = self.inner.lock().unwrap();
            let pending = if i.loading { Vec::new() } else { std::mem::take(&mut i.pending) };
            (std::mem::take(&mut i.older), pending)
        };
        if !older.is_empty() {
            self.view.prepend(older);
        }
        if !pending.is_empty() {
            self.view.push(pending);
        }
        self.view.len()
    }

    /// Streams the session after the last item it holds (a first open: its last lines, and
    /// older pages on request), until [`Self::stop`]. A stream already running is replaced.
    pub async fn start(&self, hub: Arc<Hub>, listener: Arc<dyn OpenedListener>) -> Result<(), CoreError> {
        let (after, usage) = {
            let mut i = self.inner.lock().unwrap();
            i.stream = None;
            if i.last_seq == 0 {
                i.loading = true;
                i.pending.clear();
            }
            (i.last_seq, i.usage.clone())
        };
        if after == 0 {
            let (inner, listener) = (self.inner.clone(), listener.clone());
            tokio::spawn(async move {
                let mut seen = usize::MAX;
                loop {
                    tokio::time::sleep(QUIET).await;
                    let mut i = inner.lock().unwrap();
                    if !i.loading {
                        return;
                    }
                    if i.pending.len() == seen {
                        i.loading = false;
                        drop(i);
                        return listener.on_changed();
                    }
                    seen = i.pending.len();
                }
            });
        }
        let feed = Arc::new(Feed { inner: self.inner.clone(), listener });
        let tail = if after == 0 { TAIL } else { 0 };
        let sub = hub.stream_session(self.node_id.clone(), self.session_id.clone(), after, tail, usage, feed).await?;
        self.inner.lock().unwrap().stream = Some(sub);
        Ok(())
    }

    /// Stops the stream; what it holds stays.
    pub fn stop(&self) {
        let mut i = self.inner.lock().unwrap();
        i.stream = None;
        i.loading = false;
    }

    pub fn streaming(&self) -> bool {
        self.inner.lock().unwrap().stream.is_some()
    }

    /// Fetches the page before what it holds; [`Self::apply`] then puts it at the top.
    /// Returns whether a page came.
    pub async fn load_older(&self, hub: Arc<Hub>) -> Result<bool, CoreError> {
        let before = {
            let mut i = self.inner.lock().unwrap();
            if i.older_loading || !i.older_more || i.loading {
                return Ok(false);
            }
            let Some(before) = i.older_before.or_else(|| self.view.first_seq()) else {
                return Ok(false);
            };
            i.older_loading = true;
            before
        };
        let page = hub.older(self.node_id.clone(), self.session_id.clone(), before, TAIL).await;
        let mut i = self.inner.lock().unwrap();
        i.older_loading = false;
        let page = page?;
        i.older_before = Some(page.first_seq);
        i.older_more = page.more && page.first_seq < before;
        let mut older = page.items;
        older.append(&mut i.older);
        i.older = older;
        Ok(true)
    }

    pub fn older_more(&self) -> bool {
        self.inner.lock().unwrap().older_more
    }

    pub fn older_loading(&self) -> bool {
        self.inner.lock().unwrap().older_loading
    }

    /// A prompt sent from here: shown as sent until the transcript echoes it.
    pub fn expect(&self, sent: SentPrompt) {
        self.inner.lock().unwrap().sending.push(sent);
    }

    /// Prompts sent from here the transcript has not echoed yet, oldest first.
    pub fn sending(&self) -> Vec<SentPrompt> {
        self.inner.lock().unwrap().sending.clone()
    }

    /// The texts of prompts sent from here that the transcript echoed.
    pub fn delivered(&self) -> Vec<String> {
        self.inner.lock().unwrap().delivered.clone()
    }

    /// The token totals by model, from the daemon's count.
    pub fn usage(&self) -> Vec<ModelTotals> {
        self.inner.lock().unwrap().usage.clone()
    }

    /// The turn under way: since the person's last prompt, and the output tokens used since,
    /// when this saw it arrive; else since the last prompt it holds, the tokens unknown. A
    /// client shows it while the session works.
    pub fn working(&self) -> Option<TurnProgress> {
        let i = self.inner.lock().unwrap();
        if let Some((since_ms, base)) = i.turn {
            return Some(TurnProgress { since_ms, output_tokens: Some(output_tokens(&i.usage).saturating_sub(base)) });
        }
        drop(i);
        let row = self.view.last_prompt_row()?;
        let r = self.view.rows(row, 1).pop()?;
        Some(TurnProgress { since_ms: r.item.time_ms, output_tokens: None })
    }

    /// Shows a recorded session instead (the app's demo): no stream, no older pages.
    pub fn show(&self, items: Vec<Item>, usage: Vec<ModelTotals>) -> u32 {
        let mut i = self.inner.lock().unwrap();
        i.usage = usage;
        i.older_more = false;
        drop(i);
        self.view.replace(items)
    }

    /// Writes the cache: the last items, the usage and the last seq.
    pub fn save(&self) -> Result<(), CoreError> {
        let Some(path) = &self.cache else {
            return Ok(());
        };
        let (usage, last_seq) = {
            let i = self.inner.lock().unwrap();
            (i.usage.clone(), i.last_seq)
        };
        let items = self.view.last_items(KEPT as u32);
        let text = snapshot(&items, &usage, last_seq).to_string();
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, path))
            .map_err(|e| CoreError::Hub { reason: format!("{}: {e}", path.display()) })
    }
}

// The cache keeps the shape the app's Kotlin wrote, so a phone's caches carry over.

fn role_name(r: &Role) -> &'static str {
    match r {
        Role::User => "USER",
        Role::Assistant => "ASSISTANT",
        Role::Thinking => "THINKING",
        Role::Tool => "TOOL",
        Role::ToolResult => "TOOL_RESULT",
        Role::System => "SYSTEM",
        Role::Compaction => "COMPACTION",
        Role::Daemon => "DAEMON",
        Role::Turn => "TURN",
    }
}

fn role_of(name: &str) -> Option<Role> {
    Some(match name {
        "USER" => Role::User,
        "ASSISTANT" => Role::Assistant,
        "THINKING" => Role::Thinking,
        "TOOL" => Role::Tool,
        "TOOL_RESULT" => Role::ToolResult,
        "SYSTEM" => Role::System,
        "COMPACTION" => Role::Compaction,
        "DAEMON" => Role::Daemon,
        "TURN" => Role::Turn,
        _ => return None,
    })
}

fn snapshot(items: &[Item], usage: &[ModelTotals], last_seq: u64) -> Value {
    json!({
        "itemsVersion": ITEMS_VERSION,
        "lastSeq": last_seq.to_string(),
        "items": items.iter().map(|i| json!({
            "seq": i.seq.to_string(), "timeMs": i.time_ms, "role": role_name(&i.role), "tool": i.tool,
            "text": i.text, "detail": i.detail, "error": i.error, "diff": i.diff,
        })).collect::<Vec<_>>(),
        "usage": usage.iter().map(|u| json!({
            "model": u.model, "messages": u.messages.to_string(), "input": u.input_tokens.to_string(),
            "output": u.output_tokens.to_string(), "cacheRead": u.cache_read_tokens.to_string(),
            "cacheWrite": u.cache_write_tokens.to_string(), "cost": u.cost_usd,
        })).collect::<Vec<_>>(),
    })
}

/// A cache, unless it is missing, unreadable or converted under another `ITEMS_VERSION` (a
/// cache from before the stamp has none): then the session is read again from its start.
fn load(path: &PathBuf) -> Option<(Vec<Item>, Vec<ModelTotals>, u64)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    if v["itemsVersion"].as_u64().unwrap_or(1) != ITEMS_VERSION as u64 {
        return None;
    }
    let num = |v: &Value| v.as_str().and_then(|s| s.parse::<u64>().ok());
    let text = |v: &Value| v.as_str().map(String::from);
    let items = v["items"]
        .as_array()?
        .iter()
        .map(|i| {
            Some(Item {
                seq: num(&i["seq"])?,
                time_ms: i["timeMs"].as_i64()?,
                role: role_of(i["role"].as_str()?)?,
                tool: text(&i["tool"]).unwrap_or_default(),
                text: text(&i["text"]).unwrap_or_default(),
                detail: text(&i["detail"]),
                diff: text(&i["diff"]),
                error: i["error"].as_bool().unwrap_or(false),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let usage = v["usage"]
        .as_array()?
        .iter()
        .map(|u| {
            Some(ModelTotals {
                model: text(&u["model"])?,
                messages: num(&u["messages"])?,
                input_tokens: num(&u["input"])?,
                output_tokens: num(&u["output"])?,
                cache_read_tokens: num(&u["cacheRead"])?,
                cache_write_tokens: num(&u["cacheWrite"])?,
                cost_usd: u["cost"].as_f64()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((items, usage, num(&v["lastSeq"])?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(seq: u64, role: Role, text: &str) -> Item {
        Item {
            seq,
            time_ms: seq as i64,
            role,
            tool: String::new(),
            text: text.into(),
            detail: Some("d".into()),
            diff: None,
            error: false,
        }
    }

    struct Quiet;
    impl OpenedListener for Quiet {
        fn on_changed(&self) {}
        fn on_usage(&self, _: Vec<ModelTotals>) {}
        fn on_context(&self, _: ContextUsage) {}
        fn on_queue(&self, _: Vec<QueuedPrompt>) {}
        fn on_model(&self, _: ModelInUse) {}
        fn on_error(&self, _: String) {}
    }

    /// The turn under way (item 30): since the prompt that began it, with the output tokens
    /// used after it; a session opened mid-turn knows the time, not the tokens.
    #[test]
    fn a_turn_runs_from_its_prompt_and_counts_the_tokens_after_it() {
        let totals = |out: u64| {
            vec![ModelTotals {
                model: "m".into(),
                messages: 1,
                input_tokens: 0,
                output_tokens: out,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                cost_usd: 0.0,
            }]
        };
        let s = OpenedSession::new("n".into(), "s".into(), false, None);
        let feed = Feed { inner: s.inner.clone(), listener: Arc::new(Quiet) };
        feed.on_usage(totals(500));
        feed.on_items(vec![item(7, Role::User, "go")], 7);
        feed.on_usage(totals(1_700));
        assert_eq!(s.working(), Some(TurnProgress { since_ms: 7, output_tokens: Some(1_200) }));
        // opened with the prompt already held: its time only
        let late = OpenedSession::new("n".into(), "s".into(), false, None);
        late.view().push(vec![item(9, Role::User, "go on")]);
        assert_eq!(late.working(), Some(TurnProgress { since_ms: 9, output_tokens: None }));
    }

    #[test]
    fn items_wait_for_apply_a_sent_prompt_is_delivered_by_its_echo_and_the_cache_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json").to_string_lossy().to_string();
        let s = OpenedSession::new("n".into(), "s".into(), false, Some(path.clone()));
        s.expect(SentPrompt { text: "look".into(), time_ms: 1, note: None, photos: 0 });
        s.expect(SentPrompt { text: "see this".into(), time_ms: 2, note: None, photos: 1 });
        let feed = Feed { inner: s.inner.clone(), listener: Arc::new(Quiet) };
        feed.on_items(vec![item(5, Role::User, "look"), item(6, Role::Assistant, "ok")], 6);
        assert_eq!(s.view.items_len(), 0, "nothing moves until apply");
        assert_eq!(s.apply(), 2);
        assert_eq!(s.delivered(), vec!["look".to_string()]);
        feed.on_items(vec![item(7, Role::User, "see this /tmp/p.jpg")], 7);
        s.apply();
        assert!(s.sending().is_empty());
        feed.on_usage(vec![ModelTotals {
            model: "m".into(),
            messages: 1,
            input_tokens: 2,
            output_tokens: 3,
            cache_read_tokens: 4,
            cache_write_tokens: 5,
            cost_usd: 0.5,
        }]);
        s.save().unwrap();
        // a reopen has the items, the usage and where to resume
        let again = OpenedSession::new("n".into(), "s".into(), false, Some(path.clone()));
        assert_eq!(again.view.items_len(), 3);
        assert_eq!(again.inner.lock().unwrap().last_seq, 7);
        assert_eq!(again.usage()[0].cache_write_tokens, 5);
        assert_eq!(again.view.rows(0, 9)[1].item.detail.as_deref(), Some("d"));
        // a cache from another ITEMS_VERSION is not read
        std::fs::write(&path, r#"{"itemsVersion": 1, "lastSeq": "7", "items": [], "usage": []}"#).unwrap();
        assert_eq!(OpenedSession::new("n".into(), "s".into(), false, Some(path)).view.items_len(), 0);
    }

    #[test]
    fn a_page_of_older_items_goes_above_and_a_first_open_gathers_until_quiet() {
        let s = OpenedSession::new("n".into(), "s".into(), false, None);
        let feed = Feed { inner: s.inner.clone(), listener: Arc::new(Quiet) };
        s.inner.lock().unwrap().loading = true;
        feed.on_items(vec![item(10, Role::User, "late")], 10);
        assert_eq!(s.apply(), 0, "a first open's items wait while it loads");
        s.inner.lock().unwrap().loading = false;
        s.inner.lock().unwrap().older = vec![item(1, Role::User, "early")];
        s.apply();
        assert_eq!(s.view.rows(0, 9).iter().map(|r| r.item.seq).collect::<Vec<_>>(), vec![1, 10]);
    }
}
