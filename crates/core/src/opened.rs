//! A session a client has open (ADR-0083): its conversation in a [`ConversationView`], the
//! stream that fills it from the last seq it holds, older pages, the prompts sent from this
//! client until its events have them, the usage, and the cache on disk. The app and
//! `saarthi tui` both open sessions through it; what is the client's own (when a session
//! streams, how long it lingers, how many stay open) stays with the client.
//!
//! Items that arrive wait in the session until the client calls [`OpenedSession::apply`] on
//! the thread that draws, which moves them into the view: a list fetching rows a page at a
//! time never sees the view change between two of its pages, and the items never cross to
//! the client.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use saarthi_client::v2::Cursor;
use saarthi_proto::event::v2::{Event, fact::Body};
use saarthi_proto::written::typed;
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::agents::{Agent, in_order};
use crate::conversation::{ContextUsage, Conversation, Item, ModelInUse, ModelTotals, QueuedPrompt, TurnProgress};
use crate::rows::ConversationView;
use crate::{CoreError, Hub};

/// How many of the harness's lines a first open brings, and each older page.
const TAIL: u32 = 300;
/// Only the last items go to the cache on disk.
const KEPT: usize = 2000;
/// What a stream brings as it begins, the stored lines of a first open or what one that was held missed, shows in one piece, so
/// that a list lands at its end and nobody draws a thousand times. It comes in thousands of events a second and what is said now
/// in tens, so it is all there after two looks with no more than so many each.
const LOOK: Duration = Duration::from_millis(50);
const RUSH: u64 = 10;
/// At the latest it shows so long after its first event.
const HOLDS: Duration = Duration::from_millis(1500);

/// A prompt sent from this client, shown until it is in the session's events.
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
    /// Items or an older page came, something of an agent is new, or a prompt sent from here was echoed: call `apply` on
    /// the drawing thread.
    fn on_changed(&self);
    fn on_usage(&self, totals: Vec<ModelTotals>);
    fn on_context(&self, context: ContextUsage);
    fn on_queue(&self, queued: Vec<QueuedPrompt>);
    fn on_model(&self, model: ModelInUse);
    fn on_error(&self, message: String);
}

/// What a stream says beside the talk: of each only the last counts.
#[derive(Default)]
struct Latest {
    usage: Option<Vec<ModelTotals>>,
    context: Option<ContextUsage>,
    queue: Option<Vec<QueuedPrompt>>,
    model: Option<ModelInUse>,
}

impl Latest {
    fn then(&mut self, next: Self) {
        self.usage = next.usage.or(self.usage.take());
        self.context = next.context.or(self.context.take());
        self.queue = next.queue.or(self.queue.take());
        self.model = next.model.or(self.model.take());
    }

    fn tell(self, listener: &dyn OpenedListener) {
        if let Some(usage) = self.usage {
            listener.on_usage(usage);
        }
        if let Some(context) = self.context {
            listener.on_context(context);
        }
        if let Some(queue) = self.queue {
            listener.on_queue(queue);
        }
        if let Some(model) = self.model {
            listener.on_model(model);
        }
    }
}

#[derive(Default)]
struct Inner {
    last_seq: u64,
    /// The hub's reading of the session's records that what is held is of.
    reading: u32,
    conversation: Conversation,
    usage: Vec<ModelTotals>,
    /// The session's agents by id; of an agent's own conversation, that one.
    agents: BTreeMap<String, Agent>,
    /// What the view holds is of an earlier reading, and goes with the next `apply`.
    outdated: bool,
    /// Arrived, not yet in the view.
    pending: Vec<Item>,
    /// An older page, not yet in the view.
    older: Vec<Item>,
    /// A first open that has nothing to show yet.
    loading: bool,
    /// What arrives waits until all of it is there that a stream begins with.
    gathers: bool,
    /// What else is to be told, as it stands after all that was gathered.
    latest: Latest,
    /// Something came that the client was not told of.
    untold: bool,
    older_before: Option<u64>,
    older_more: bool,
    older_loading: bool,
    sending: Vec<SentPrompt>,
    delivered: Vec<String>,
    stream: Option<Reading>,
}

/// A prompt as it may stand in the conversation, to tell one that was sent from here: to a terminal it goes with its tabs, line ends
/// and unseen characters made plain.
pub fn as_typed(prompt: &str) -> String {
    typed(prompt).trim().to_string()
}

impl Inner {
    /// A prompt of the person's arrived: the one sent from here it is, if any, is delivered. With photos
    /// the node added their paths after the text.
    fn echo(&mut self, items: &[Item]) -> bool {
        let mut any = false;
        for item in items.iter().filter(|i| i.is_prompt() || i.is_command()) {
            let came = as_typed(&item.text);
            let is = |s: &SentPrompt| {
                let sent = as_typed(&s.text);
                came == sent || s.photos > 0 && item.is_prompt() && came.starts_with(&sent)
            };
            if let Some(k) = self.sending.iter().position(is) {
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
    session_id: String,
    /// The agent whose conversation it is; empty for the session's own.
    agent: String,
    view: Arc<ConversationView>,
    cache: Option<PathBuf>,
    inner: Arc<Mutex<Inner>>,
}

/// Feeds a stream's items into the session, and tells the client.
struct Feed {
    inner: Arc<Mutex<Inner>>,
    listener: Arc<dyn OpenedListener>,
}

impl Feed {
    fn on_event(&self, e: Event) {
        let mut i = self.inner.lock().unwrap();
        if let Some(begins) = e.facts.iter().find_map(|f| match &f.body {
            Some(Body::Before(b)) => Some(b),
            _ => None,
        }) {
            let outdated = i.reading != begins.reading && i.last_seq > 0;
            if outdated {
                // The hub read its records again since, and sends what they say now from the last page on.
                i.outdated = true;
                i.pending.clear();
                i.older.clear();
                i.agents.clear();
            }
            if outdated || i.last_seq == 0 {
                (i.older_before, i.older_more) = (Some(e.seq + 1), e.seq > 0);
            }
            i.reading = begins.reading;
        }
        let heard = i.conversation.push(&e);
        i.last_seq = e.seq;
        if let Some(usage) = &heard.usage {
            i.usage.clone_from(usage);
        }
        i.echo(&heard.items);
        let new = !heard.items.is_empty() || !heard.agents.is_empty();
        let changed = new && !i.gathers;
        i.untold |= new && !changed;
        i.agents.extend(heard.agents.into_iter().map(|a| (a.id.clone(), a)));
        i.pending.extend(heard.items);
        i.latest.then(Latest { usage: heard.usage, context: heard.context, queue: heard.queue, model: heard.model });
        let latest = if i.gathers { Latest::default() } else { std::mem::take(&mut i.latest) };
        drop(i);
        if changed {
            self.listener.on_changed();
        }
        latest.tell(&*self.listener);
    }
}

/// Whether a stream begins with this: the first time, as it goes on after a link that broke, or as the hub reads its records anew.
fn begins(e: &Event) -> bool {
    e.facts.iter().any(|f| matches!(f.body, Some(Body::Before(_))))
}

/// Looks after what a stream begins with, until all of it is there.
struct Gathering {
    since: Instant,
    looked: Instant,
    seq: u64,
    calm: u32,
}

impl Gathering {
    fn new(i: &mut Inner) -> Self {
        i.gathers = true;
        Self { since: Instant::now(), looked: Instant::now(), seq: i.last_seq, calm: 0 }
    }

    /// Whether it is over: looked at by the clock, however much comes.
    fn is_over(&mut self, feed: &Feed) -> bool {
        if self.looked.elapsed() < LOOK {
            return false;
        }
        self.looked = Instant::now();
        let seq = feed.inner.lock().unwrap().last_seq;
        self.calm = if seq.saturating_sub(self.seq) <= RUSH { self.calm + 1 } else { 0 };
        self.seq = seq;
        self.calm == 2 || self.since.elapsed() >= HOLDS
    }
}

impl Feed {
    /// What was gathered is told, in one.
    fn tells(&self) {
        let mut i = self.inner.lock().unwrap();
        (i.gathers, i.loading) = (false, false);
        let (untold, latest) = (std::mem::take(&mut i.untold), std::mem::take(&mut i.latest));
        drop(i);
        if untold {
            self.listener.on_changed();
        }
        latest.tell(&*self.listener);
    }
}

/// A stream that is read; it ends when this is dropped.
struct Reading(AbortHandle);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl OpenedSession {
    /// Opens a session with what its cache at `cache_path` holds, if anything; `open_all`
    /// as [`ConversationView::new`] takes it. Nothing streams until [`Self::start`].
    #[uniffi::constructor]
    pub fn new(session_id: String, open_all: bool, cache_path: Option<String>) -> Arc<Self> {
        let cache = cache_path.map(PathBuf::from);
        let view = Arc::new(ConversationView::new(open_all));
        let mut inner = Inner { older_more: true, ..Default::default() };
        // One it cannot read is from another version of the app: the session is read from the hub again.
        let kept = cache.as_ref().and_then(|path| std::fs::read(path).ok());
        if let Some(kept) = kept.and_then(|text| serde_json::from_slice::<Kept>(&text).ok()) {
            view.push(kept.items);
            (inner.usage, inner.last_seq, inner.reading) = (kept.usage, kept.last_seq, kept.reading);
        }
        Arc::new(Self { session_id, agent: String::new(), view, cache, inner: Arc::new(Mutex::new(inner)) })
    }

    /// Opens the conversation of an agent of a session's (ADR-0104), which is read and not written to. It is
    /// kept in no cache.
    #[uniffi::constructor]
    pub fn of_agent(session_id: String, agent: String, open_all: bool) -> Arc<Self> {
        let conversation = Conversation::of_agent(&agent);
        let inner = Inner { older_more: true, conversation, ..Default::default() };
        let view = Arc::new(ConversationView::new(open_all));
        Arc::new(Self { session_id, agent, view, cache: None, inner: Arc::new(Mutex::new(inner)) })
    }

    /// The session's agents, those at work first and each after whoever started it; of an agent's own
    /// conversation, that one.
    pub fn agents(&self) -> Vec<Agent> {
        let i = self.inner.lock().unwrap();
        let all: Vec<Agent> = i.agents.values().cloned().collect();
        in_order(&all).into_iter().map(|(_, a)| a.clone()).collect()
    }

    pub fn view(&self) -> Arc<ConversationView> {
        self.view.clone()
    }

    /// Moves what arrived into the view; returns its number of rows. Call it on the thread
    /// that draws, after `on_changed` or [`Self::load_older`].
    pub fn apply(&self) -> u32 {
        let (outdated, older, pending) = {
            let mut i = self.inner.lock().unwrap();
            let pending = if i.gathers { Vec::new() } else { std::mem::take(&mut i.pending) };
            // What the view holds goes when there is something in its place, and an older page of the new reading waits for that too.
            let older = if i.gathers && i.outdated { Vec::new() } else { std::mem::take(&mut i.older) };
            let outdated = !i.gathers && std::mem::take(&mut i.outdated);
            (outdated, older, pending)
        };
        if outdated {
            return self.view.replace([older, pending].concat());
        }
        if !older.is_empty() {
            self.view.push(older);
        }
        if !pending.is_empty() {
            self.view.push(pending);
        }
        self.view.len()
    }

    /// Streams the session after the last item it holds (a first open: its last lines, and
    /// older pages on request), until [`Self::stop`]: a link that breaks is waited for, and the stream goes on from
    /// where it was. One already running is replaced. The listener's `on_error` says that it is over for good.
    pub async fn start(&self, hub: Arc<Hub>, listener: Arc<dyn OpenedListener>) {
        let at = {
            let mut i = self.inner.lock().unwrap();
            i.stream = None;
            i.loading = i.last_seq == 0;
            i.gathers = true;
            if i.loading {
                i.pending.clear();
            }
            Cursor { seq: i.last_seq, reading: i.reading, ..Default::default() }
        };
        let read = hub.client().session(&self.session_id).events().agent(&self.agent).last(TAIL).beginnings();
        let mut events = if at.seq > 0 { read.after(at) } else { read }.follow();
        // The session may be dropped while its stream waits for more.
        let inner = Arc::downgrade(&self.inner);
        let mut i = self.inner.lock().unwrap();
        let stream = tokio::spawn(async move {
            let mut gathering: Option<Gathering> = None;
            loop {
                let event = tokio::select! {
                    event = events.next() => Some(event),
                    () = tokio::time::sleep(LOOK), if gathering.is_some() => None,
                };
                let Some(inner) = inner.upgrade() else { return };
                let feed = Feed { inner, listener: listener.clone() };
                match event {
                    Some(Some(Ok(event))) => {
                        if gathering.is_none() && (begins(&event) || feed.inner.lock().unwrap().gathers) {
                            gathering = Some(Gathering::new(&mut feed.inner.lock().unwrap()));
                        }
                        feed.on_event(event);
                    }
                    Some(over) => {
                        feed.tells();
                        feed.inner.lock().unwrap().stream = None;
                        if let Some(Err(e)) = over {
                            listener.on_error(e.to_string());
                        }
                        return;
                    }
                    None => {}
                }
                if gathering.as_mut().is_some_and(|g| g.is_over(&feed)) {
                    gathering = None;
                    feed.tells();
                }
            }
        });
        i.stream = Some(Reading(stream.abort_handle()));
    }

    /// Stops the stream; what it holds stays.
    pub fn stop(&self) {
        let mut i = self.inner.lock().unwrap();
        i.stream = None;
        (i.loading, i.gathers) = (false, false);
    }

    pub fn streaming(&self) -> bool {
        self.inner.lock().unwrap().stream.is_some()
    }

    /// Fetches the page before what it holds; [`Self::apply`] then puts it at the top.
    /// Returns whether a page came.
    pub async fn load_older(&self, hub: Arc<Hub>) -> Result<bool, CoreError> {
        let at = {
            let mut i = self.inner.lock().unwrap();
            if i.older_loading || !i.older_more || i.loading {
                return Ok(false);
            }
            let Some(before) = i.older_before.or_else(|| self.view.first_seq()) else {
                return Ok(false);
            };
            i.older_loading = true;
            Cursor { seq: before, reading: i.reading, ..Default::default() }
        };
        let reading = at.reading;
        let page = hub.older(&self.session_id, &self.agent, at, TAIL).await;
        let mut i = self.inner.lock().unwrap();
        i.older_loading = false;
        let page = page?;
        // The hub has read the records anew meanwhile: this is of what goes, and there is another place to go on from.
        if i.reading != reading {
            return Ok(false);
        }
        let after = page.first().map_or(0, |e| e.seq);
        i.older_before = Some(after + 1);
        i.older_more = after > 0;
        let mut conversation = Conversation::of_agent(&self.agent);
        let mut older: Vec<Item> = page.iter().flat_map(|e| conversation.push(e).items).collect();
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

    /// A prompt sent from here: shown as sent until it is in the session's events.
    pub fn expect(&self, sent: SentPrompt) {
        self.inner.lock().unwrap().sending.push(sent);
    }

    /// Prompts sent from here that are not in the session's events yet, oldest first.
    pub fn sending(&self) -> Vec<SentPrompt> {
        self.inner.lock().unwrap().sending.clone()
    }

    /// The texts of prompts sent from here that came back in the session's events.
    pub fn delivered(&self) -> Vec<String> {
        self.inner.lock().unwrap().delivered.clone()
    }

    /// The token totals by model.
    pub fn usage(&self) -> Vec<ModelTotals> {
        self.inner.lock().unwrap().usage.clone()
    }

    /// The turn under way, when this saw it begin; else since what began the last it holds, the tokens
    /// unknown. A client shows it while the session works.
    pub fn working(&self) -> Option<TurnProgress> {
        if let Some(turn) = self.inner.lock().unwrap().conversation.working() {
            return Some(turn);
        }
        Some(TurnProgress { since_ms: self.view.turn_began()?, output_tokens: None })
    }

    /// Shows a recorded session instead (the app's demo): no stream, no older pages.
    pub fn show(&self, items: Vec<Item>, usage: Vec<ModelTotals>) -> u32 {
        let mut i = self.inner.lock().unwrap();
        i.usage = usage;
        i.older_more = false;
        drop(i);
        self.view.replace(items)
    }

    /// Writes the cache: the last items, the usage, the last seq and the hub's reading they are of.
    pub fn save(&self) -> Result<(), CoreError> {
        let Some(path) = &self.cache else {
            return Ok(());
        };
        let kept = {
            let i = self.inner.lock().unwrap();
            let items = self.view.last_items(KEPT as u32);
            if i.outdated || items.is_empty() {
                return Ok(());
            }
            // What the stream brought and the view does not have yet is asked for again.
            let last_seq = i.pending.first().map_or(i.last_seq, |p| p.seq.saturating_sub(1));
            // A machine that answers by itself gives no number of the hub's: what is kept stays as it was.
            if last_seq == 0 {
                return Ok(());
            }
            Kept { reading: i.reading, last_seq, usage: i.usage.clone(), items }
        };
        let tmp = path.with_extension("tmp");
        serde_json::to_vec(&kept)
            .map_err(std::io::Error::from)
            .and_then(|text| std::fs::write(&tmp, text))
            .and_then(|_| std::fs::rename(&tmp, path))
            .map_err(|e| CoreError::Hub { reason: format!("{}: {e}", path.display()) })
    }
}

/// The cache on disk.
#[derive(Serialize, Deserialize)]
struct Kept {
    reading: u32,
    last_seq: u64,
    usage: Vec<ModelTotals>,
    items: Vec<Item>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v2::{self, Before, Ended, Fact, Role, Spent, Turn, Usage};

    fn event(seq: u64, facts: Vec<Body>) -> Event {
        let facts = facts.into_iter().map(|body| Fact { body: Some(body) }).collect();
        Event { seq, time_ms: seq as i64, facts, ..Default::default() }
    }

    fn says(seq: u64, role: Role, text: &str) -> Event {
        let item = v2::Item { id: format!("i{seq}"), role: role.into(), text: text.into(), ..Default::default() };
        event(seq, vec![Body::Item(item)])
    }

    fn begins(after: u64, reading: u32) -> Event {
        let spent = vec![Spent { model: "m".into(), messages: 1, output: 500, ..Default::default() }];
        event(after, vec![Body::Before(Before { spent, reading })])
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

    fn open(cache: Option<&str>) -> (Arc<OpenedSession>, Feed) {
        let s = OpenedSession::new("s".into(), false, cache.map(String::from));
        let feed = Feed { inner: s.inner.clone(), listener: Arc::new(Quiet) };
        (s, feed)
    }

    /// The turn under way (item 30): since it began, with the output tokens used after that; a session
    /// opened mid-turn knows the time, not the tokens.
    #[test]
    fn a_turn_runs_from_its_beginning_and_counts_the_tokens_after_it() {
        let (s, feed) = open(None);
        feed.on_event(begins(6, 0));
        let turn = |ended| Body::Turn(Turn { id: "t".into(), ended });
        feed.on_event(event(7, vec![turn(None)]));
        feed.on_event(says(8, Role::User, "go"));
        let usage = Usage { message: "x".into(), model: "m".into(), output: 1200, ..Default::default() };
        feed.on_event(event(9, vec![Body::Usage(usage)]));
        assert_eq!(s.usage()[0].output_tokens, 1700);
        assert_eq!(s.working(), Some(TurnProgress { since_ms: 7, output_tokens: Some(1200) }));
        s.apply();
        feed.on_event(event(10, vec![turn(Some(Ended::default()))]));
        assert_eq!(s.working(), Some(TurnProgress { since_ms: 8, output_tokens: None }));
        // opened with the prompt already held: its time only
        let (late, feed) = open(None);
        feed.on_event(says(9, Role::User, "go on"));
        late.apply();
        assert_eq!(late.working(), Some(TurnProgress { since_ms: 9, output_tokens: None }));
    }

    /// What a machine says while the hub is away has no place among the hub's events: the cache stays at the last that had.
    #[test]
    fn what_a_machine_said_alone_moves_no_cache() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json").to_string_lossy().to_string();
        let (s, feed) = open(Some(&path));
        feed.on_event(says(7, Role::User, "go"));
        s.apply();
        s.save().unwrap();
        feed.on_event(says(0, Role::User, "alone"));
        s.save().unwrap();
        s.apply();
        s.save().unwrap();
        let (again, _) = open(Some(&path));
        assert_eq!(again.inner.lock().unwrap().last_seq, 7);
        assert_eq!(again.view.items_len(), 1);
    }

    /// What is typed at a terminal is not to the letter what was sent.
    #[test]
    fn a_prompt_that_was_made_plain_on_its_way_is_delivered_all_the_same() {
        use saarthi_harness::Harness;
        let claude = saarthi_harness::claude::Claude;
        for text in ["if x:\n\treturn", "one\r\ntwo\n", "a\u{ad}b", "a path\\", " plain ", "क्\u{200d}ष"] {
            let typed = claude.terminal().unwrap().typed(text).unwrap();
            for came in [text, &typed, typed.trim_end()] {
                let (s, feed) = open(None);
                s.expect(SentPrompt { text: text.into(), time_ms: 1, note: None, photos: 0 });
                feed.on_event(says(4, Role::User, "another"));
                assert_eq!(s.sending().len(), 1);
                feed.on_event(says(5, Role::User, came));
                assert!(s.sending().is_empty(), "{text:?} as {came:?}");
            }
        }
    }

    /// What the agent did itself comes as a notice and no prompt.
    #[test]
    fn a_command_that_was_sent_is_delivered_by_its_notice() {
        let (s, feed) = open(None);
        for text in ["/compact ", "go"] {
            s.expect(SentPrompt { text: text.into(), time_ms: 1, note: None, photos: 0 });
        }
        feed.on_event(says(5, Role::Notice, "go"));
        assert_eq!(s.sending().len(), 2, "a notice that is no command says nothing of it");
        feed.on_event(says(6, Role::Notice, "/compact"));
        assert_eq!(s.sending().iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["go"]);
    }

    #[test]
    fn items_wait_for_apply_a_sent_prompt_is_delivered_by_its_event_and_the_cache_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json").to_string_lossy().to_string();
        let (s, feed) = open(Some(&path));
        s.expect(SentPrompt { text: "look".into(), time_ms: 1, note: None, photos: 0 });
        s.expect(SentPrompt { text: "see this".into(), time_ms: 2, note: None, photos: 1 });
        feed.on_event(begins(4, 3));
        feed.on_event(says(5, Role::User, "look"));
        feed.on_event(says(6, Role::Assistant, "ok"));
        assert_eq!(s.view.items_len(), 0, "nothing moves until apply");
        assert_eq!(s.apply(), 2);
        assert_eq!(s.delivered(), vec!["look".to_string()]);
        feed.on_event(says(7, Role::User, "see this /tmp/p.jpg"));
        s.apply();
        assert!(s.sending().is_empty());
        // One the view has not got is not in the cache, and is asked for again.
        feed.on_event(says(9, Role::Assistant, "seen"));
        s.save().unwrap();
        let (again, feed) = open(Some(&path));
        assert_eq!(again.view.items_len(), 3);
        let at = |i: &Inner| (i.last_seq, i.reading);
        assert_eq!(at(&again.inner.lock().unwrap()), (8, 3));
        assert_eq!(again.usage()[0].output_tokens, 500);
        // The hub goes on after it, and the event is there once.
        feed.on_event(begins(8, 3));
        feed.on_event(says(9, Role::Assistant, "seen"));
        assert_eq!(again.apply(), 4);
        // a cache of another shape is not read
        std::fs::write(&path, r#"{"itemsVersion": 1, "lastSeq": "7", "items": [], "usage": []}"#).unwrap();
        assert_eq!(open(Some(&path)).0.view.items_len(), 0);
    }

    /// When the hub has read the session's records again since, it sends what they say now, and nothing
    /// of the earlier reading stays.
    #[test]
    fn what_was_kept_of_an_earlier_reading_goes() {
        let (s, feed) = open(None);
        feed.on_event(begins(0, 0));
        feed.on_event(says(1, Role::User, "one"));
        feed.on_event(says(2, Role::Assistant, "two"));
        s.apply();
        feed.on_event(begins(1, 1));
        feed.on_event(says(2, Role::Assistant, "two, better"));
        assert_eq!(s.apply(), 1);
        assert_eq!(s.view.rows(0, 9)[0].item.text, "two, better");
        assert!(s.older_more(), "what is before it is there to load");
    }

    /// What was missed comes in one piece, and what was there stays in sight until then, also when the hub has read it anew.
    #[test]
    fn one_that_was_held_gathers_what_it_missed_and_shows_what_it_had() {
        let (s, feed) = open(None);
        feed.on_event(begins(0, 0));
        feed.on_event(says(1, Role::User, "one"));
        s.apply();
        s.inner.lock().unwrap().gathers = true;
        feed.on_event(begins(0, 1));
        for seq in 1..=9 {
            feed.on_event(says(seq, Role::Assistant, "anew"));
        }
        assert_eq!((s.apply(), s.view.rows(0, 9)[0].item.text.as_str()), (1, "one"));
        assert!(s.inner.lock().unwrap().untold);
        // Its tokens and the like are told once as well, as they are after all of it.
        for output in [10, 20] {
            let usage = Usage { message: "x".into(), model: "m".into(), output, ..Default::default() };
            feed.on_event(event(10, vec![Body::Usage(usage)]));
        }
        let told = s.inner.lock().unwrap().latest.usage.clone().unwrap();
        assert_eq!(told, s.usage(), "of all of it");
        s.inner.lock().unwrap().gathers = false;
        s.apply();
        assert_eq!(s.view.items_len(), 9);
    }

    /// Somebody scrolls up while the hub's new reading comes: the older page of it is not lost with what goes.
    #[test]
    fn an_older_page_waits_for_the_reading_that_it_is_of() {
        let (s, feed) = open(None);
        feed.on_event(begins(5, 0));
        feed.on_event(says(6, Role::User, "as it was"));
        s.apply();
        s.inner.lock().unwrap().gathers = true;
        feed.on_event(begins(5, 1));
        feed.on_event(says(6, Role::User, "anew"));
        s.inner.lock().unwrap().older = Conversation::default().push(&says(3, Role::User, "before it")).items;
        s.apply();
        assert_eq!(s.view.rows(0, 9).iter().map(|r| r.item.text.as_str()).collect::<Vec<_>>(), ["as it was"]);
        s.inner.lock().unwrap().gathers = false;
        s.apply();
        assert_eq!(s.view.last_items(9).iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["before it", "anew"]);
    }

    #[test]
    fn a_page_of_older_items_goes_above_and_a_first_open_gathers_until_quiet() {
        let (s, feed) = open(None);
        s.inner.lock().unwrap().gathers = true;
        feed.on_event(says(10, Role::User, "late"));
        assert_eq!(s.apply(), 0, "a first open's items wait while it loads");
        s.inner.lock().unwrap().gathers = false;
        s.inner.lock().unwrap().older = Conversation::default().push(&says(1, Role::User, "early")).items;
        s.apply();
        assert_eq!(s.view.rows(0, 9).iter().map(|r| r.item.seq).collect::<Vec<_>>(), vec![1, 10]);
    }
}
