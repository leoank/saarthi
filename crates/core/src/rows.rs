//! A session's conversation as the rows a client shows (ADR-0083): a tool call with its
//! result, a prompt and what followed as a turn, a finished turn folded under a header, the
//! list keys, the time captions, the prompt map and search. The app and `saarthi tui` both
//! draw from a [`ConversationView`], which keeps the items and is asked for a range of rows
//! (EXP-20261209-gmkec8: about 1 ms a change at 5 000 items, where rebuilding in the app's
//! Kotlin took 3 to 8 ms and passing the whole list across about 150 ms).

use std::collections::HashMap;
use std::sync::Mutex;

use crate::conversation::{Item, Role};

/// A caption with the time goes above a row that comes this long after the one before.
const CAPTION_GAP_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum RowKind {
    /// An item, with a tool call's result attached.
    Shown,
    /// The header a foldable turn folds under; with [`ConversationView::set_stretches`] the line
    /// that stands over every turn, with its steps, and folds nothing.
    Header,
    /// With [`ConversationView::set_stretches`]: the line a stretch of steps folds under, between
    /// one thing Claude said and the next.
    Steps,
}

/// Where a row stands among the steps of an opened stretch.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum Thread {
    /// In none.
    Out,
    /// Others follow it.
    On,
    /// It is the last one.
    End,
}

/// How many steps, and of which kinds one looks for.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StepCount {
    pub steps: u32,
    pub edits: u32,
    pub failed: u32,
    pub agents: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum StepKind {
    /// No step: what Claude said between two of them.
    Said,
    /// Changed a file.
    Edit,
    /// Asked another agent.
    Agent,
    /// Read or searched, and changed nothing.
    Look,
    /// A command, or any other tool.
    Run,
}

/// A step of a turn, or what was said between steps, for a list of them; the items it is about are
/// asked for with [`ConversationView::item`] as they are shown.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Step {
    pub seq: u64,
    pub kind: StepKind,
    pub failed: bool,
    pub item: u32,
    pub result: Option<u32>,
    /// What was said, its first line.
    pub said: String,
}

/// What a turn did, for its header: "Worked for 2m 36s · 2 edits · 3 reads", failures apart.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnSummary {
    /// Claude Code wrote the turn's line, or another prompt followed.
    pub finished: bool,
    /// How long it worked, from the prompt to the turn's line: "45s", "2m 36s", "1h 4m".
    pub worked: String,
    /// "2 edits", "3 reads", "1 command", "2 searches", "1 other tool", the ones there are.
    pub parts: Vec<String>,
    /// Tool calls that failed.
    pub failed: u32,
}

/// One row of a conversation.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Row {
    pub kind: RowKind,
    /// The list key, the same for the same row as rows come and go around it: `<seq>-<n>`
    /// for an item (the n-th row of that seq), `turn-<start>` for a header.
    pub key: String,
    /// The item shown; for a header, its turn's first.
    pub item: Item,
    /// A tool call's result.
    pub result: Option<Item>,
    /// The seq the row's turn starts at: what [`ConversationView::set_open`] takes to open the turn.
    pub turn_start: u64,
    /// For a header: whether its turn is open.
    pub open: bool,
    pub summary: Option<TurnSummary>,
    /// For a stretch of steps: how many. It is opened by its first item's seq. For the line over a
    /// turn among stretches, all of the turn's.
    pub steps: Option<StepCount>,
    /// Where it stands in an opened stretch, for the line that is drawn down one.
    pub thread: Thread,
    /// A time to caption the row with: the first row, and a row long after the one before.
    pub caption_ms: Option<i64>,
}

/// Where a turn begins, by its header's row and key, and the prompt that began it, if that is loaded.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnAt {
    pub row: u32,
    pub key: String,
    pub prompt: Option<String>,
}

/// A prompt of the person's, by its row: the map of prompts at the list's edge.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PromptAt {
    pub row: u32,
    pub text: String,
}

/// An item whose text has the words searched for, in its turn, oldest first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Found {
    pub seq: u64,
    /// The item's place among the view's items, for [`ConversationView::row_of`].
    pub index: u32,
    /// What opens it: its turn's start or, among stretches, its stretch's.
    pub turn_start: u64,
    /// It is folded away now: open it to show the item.
    pub hidden: bool,
}

/// Tools that change files: their call shows the edit.
pub const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "NotebookEdit", "MultiEdit"];

/// Whether a tool changes files.
#[uniffi::export]
pub fn is_edit_tool(tool: String) -> bool {
    EDIT_TOOLS.contains(&tool.as_str())
}

/// A tool call said as what it did: "Read", "Edited", "Ran"; an MCP tool as its server and
/// tool, `mcp__saarthi__ask_user_question` as "saarthi · ask_user_question".
#[uniffi::export]
pub fn tool_verb(tool: String) -> String {
    match tool.as_str() {
        "Edit" | "MultiEdit" => "Edited".into(),
        "Write" => "Wrote".into(),
        "NotebookEdit" => "Edited notebook".into(),
        "Bash" => "Ran".into(),
        "Grep" => "Searched".into(),
        "Glob" => "Listed".into(),
        "WebSearch" => "Searched the web".into(),
        "WebFetch" => "Fetched".into(),
        "ToolSearch" => "Loaded tools".into(),
        "TodoWrite" => "Updated todos".into(),
        "Task" | "Agent" => "Agent".into(),
        _ => match tool.strip_prefix("mcp__") {
            Some(rest) => rest.replace("__", " · "),
            None => tool,
        },
    }
}

/// A duration as a turn's header says it: "45s", "2m 36s", "1h 4m".
#[uniffi::export]
pub fn worked_for(ms: i64) -> String {
    let s = (ms / 1000).max(1);
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

#[derive(Clone, Copy)]
struct Entry {
    item: usize,
    result: Option<usize>,
}

struct Turn {
    prompt: Option<Entry>,
    body: Vec<Entry>,
    finished: bool,
}

/// Each item an entry, a tool call taking its result with it: the result follows its call,
/// at most a notice or two in between, which then come after the call.
fn entries(items: &[Item]) -> Vec<Entry> {
    let mut out = Vec::with_capacity(items.len());
    let mut i = 0;
    while i < items.len() {
        if items[i].role == Role::Tool {
            let mut j = i + 1;
            while j < items.len() && j <= i + 3 && items[j].role == Role::System {
                j += 1;
            }
            if j < items.len() && items[j].role == Role::ToolResult {
                out.push(Entry { item: i, result: Some(j) });
                out.extend((i + 1..j).map(|k| Entry { item: k, result: None }));
                i = j + 1;
                continue;
            }
        }
        out.push(Entry { item: i, result: None });
        i += 1;
    }
    out
}

/// One prompt and what followed, up to the next prompt. Finished once Claude Code wrote the
/// turn's line, or another prompt followed (an interrupted turn).
fn turns(items: &[Item], entries: Vec<Entry>) -> Vec<Turn> {
    let mut out = Vec::new();
    let mut prompt: Option<Entry> = None;
    let mut body = Vec::new();
    let close = |out: &mut Vec<Turn>, prompt: Option<Entry>, body: Vec<Entry>, finished: bool| {
        if prompt.is_some() || !body.is_empty() {
            let finished = finished || body.iter().any(|e| items[e.item].role == Role::Turn);
            out.push(Turn { prompt, body, finished });
        }
    };
    for e in entries {
        if items[e.item].role == Role::User {
            close(&mut out, prompt.take(), std::mem::take(&mut body), true);
            prompt = Some(e);
        } else {
            body.push(e);
        }
    }
    close(&mut out, prompt, body, false);
    out
}

impl Turn {
    fn first(&self) -> Entry {
        self.prompt.unwrap_or_else(|| self.body[0])
    }

    /// Worth folding: a tool call, thinking, or more than one reply.
    fn foldable(&self, items: &[Item]) -> bool {
        self.body.iter().any(|e| matches!(items[e.item].role, Role::Tool | Role::Thinking))
            || self.body.iter().filter(|e| items[e.item].role == Role::Assistant).count() > 1
    }

    /// Folded, a turn keeps its last reply, its turn line, its notices and a compaction's
    /// summary (itself folded, under the "Conversation compacted" notice) in view.
    fn folded(&self, items: &[Item]) -> Vec<Entry> {
        let reply = self.body.iter().rposition(|e| items[e.item].role == Role::Assistant);
        self.body
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                Some(*i) == reply
                    || matches!(items[e.item].role, Role::Turn | Role::System | Role::Daemon | Role::Compaction)
            })
            .map(|(_, e)| *e)
            .collect()
    }

    fn summary(&self, items: &[Item]) -> TurnSummary {
        let calls: Vec<&Entry> = self.body.iter().filter(|e| items[e.item].role == Role::Tool).collect();
        let count = |names: &[&str]| calls.iter().filter(|e| names.contains(&items[e.item].tool.as_str())).count();
        let edits = count(&EDIT_TOOLS);
        let reads = count(&["Read"]);
        let commands = count(&["Bash"]);
        let searches = count(&["Grep", "Glob", "WebSearch", "WebFetch", "ToolSearch"]);
        let other = calls.len() - edits - reads - commands - searches;
        let n = |k: usize, one: &str, many: &str| (k > 0).then(|| format!("{k} {}", if k == 1 { one } else { many }));
        let parts = [
            n(edits, "edit", "edits"),
            n(reads, "read", "reads"),
            n(commands, "command", "commands"),
            n(searches, "search", "searches"),
            n(other, "other tool", "other tools"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let first = items[self.first().item].time_ms;
        let last = self
            .body
            .iter()
            .rev()
            .find(|e| items[e.item].role == Role::Turn)
            .or(self.body.last())
            .map_or(first, |e| items[e.item].time_ms);
        TurnSummary {
            finished: self.finished,
            worked: worked_for(last - first),
            parts,
            failed: calls.iter().filter(|e| e.result.is_some_and(|r| items[r].error)).count() as u32,
        }
    }
}

/// Tools that only look.
const LOOK_TOOLS: [&str; 6] = ["Read", "Grep", "Glob", "WebSearch", "WebFetch", "ToolSearch"];

/// A question to the person is talk and no step.
fn asks(item: &Item) -> bool {
    item.tool == "AskUserQuestion" || item.tool.ends_with("__ask_user_question")
}

fn is_step(item: &Item) -> bool {
    item.role == Role::Tool && !asks(item)
}

fn step_kind(item: &Item) -> StepKind {
    match item.tool.as_str() {
        t if EDIT_TOOLS.contains(&t) => StepKind::Edit,
        "Task" | "Agent" => StepKind::Agent,
        t if LOOK_TOOLS.contains(&t) => StepKind::Look,
        _ => StepKind::Run,
    }
}

fn count_steps(items: &[Item], entries: &[Entry]) -> StepCount {
    let mut c = StepCount { steps: 0, edits: 0, failed: 0, agents: 0 };
    for e in entries.iter().filter(|e| is_step(&items[e.item])) {
        c.steps += 1;
        c.failed += u32::from(e.result.is_some_and(|r| items[r].error));
        match step_kind(&items[e.item]) {
            StepKind::Edit => c.edits += 1,
            StepKind::Agent => c.agents += 1,
            _ => {}
        }
    }
    c
}

/// A turn's body in stretches: steps with the thinking and the notices among them, and by itself
/// each entry that is talk. A single step is no stretch.
fn stretches(items: &[Item], body: &[Entry]) -> Vec<(bool, Vec<Entry>)> {
    let mut out: Vec<(bool, Vec<Entry>)> = Vec::new();
    for e in body {
        let item = &items[e.item];
        let begins = is_step(item) || matches!(item.role, Role::Thinking | Role::ToolResult);
        match out.last_mut() {
            Some((true, run)) if begins || item.role == Role::System => run.push(*e),
            _ => out.push((begins, vec![*e])),
        }
    }
    for (folds, run) in &mut out {
        *folds = *folds && run.iter().filter(|e| is_step(&items[e.item])).count() > 1;
    }
    out
}

/// A row by the place of its items, before they are copied out.
struct Placed {
    kind: RowKind,
    key: String,
    item: usize,
    result: Option<usize>,
    turn: usize,
    open: bool,
    caption_ms: Option<i64>,
    steps: Option<StepCount>,
    thread: Thread,
}

struct State {
    items: Vec<Item>,
    /// Turns the person opened or closed, by their start; the rest are open while they run,
    /// or always with `open_all`.
    open: HashMap<u64, bool>,
    open_all: bool,
    /// Steps fold by stretches, and turns do not.
    stretches: bool,
    turns: Vec<Turn>,
    rows: Vec<Placed>,
    prompts: Vec<PromptAt>,
}

impl State {
    fn rebuild(&mut self) {
        let items = &self.items;
        let stretches_on = self.stretches;
        self.turns = turns(items, entries(items));
        let mut rows: Vec<Placed> = Vec::new();
        let mut seen: HashMap<u64, u32> = HashMap::new();
        let shown = |rows: &mut Vec<Placed>, seen: &mut HashMap<u64, u32>, e: Entry, turn: usize| {
            let item = &items[e.item];
            let n = seen.entry(item.seq).or_insert(0);
            *n += 1;
            // Among stretches a turn's line stands between a row and the one before it.
            let before = rows.iter().rev().find(|r| !stretches_on || r.kind != RowKind::Header);
            let caption_ms = match before {
                None => Some(item.time_ms),
                Some(p) if p.kind == RowKind::Shown && item.time_ms - items[p.item].time_ms > CAPTION_GAP_MS => {
                    Some(item.time_ms)
                }
                _ => None,
            };
            rows.push(Placed {
                kind: RowKind::Shown,
                key: format!("{}-{n}", item.seq),
                item: e.item,
                result: e.result,
                turn,
                open: false,
                caption_ms,
                steps: None,
                thread: Thread::Out,
            });
        };
        for (k, t) in self.turns.iter().enumerate() {
            if self.stretches {
                let first = t.first().item;
                rows.push(Placed {
                    kind: RowKind::Header,
                    key: format!("turn-{}", items[first].seq),
                    item: first,
                    result: None,
                    turn: k,
                    open: true,
                    caption_ms: None,
                    steps: Some(count_steps(items, &t.body)),
                    thread: Thread::Out,
                });
            }
            if let Some(p) = t.prompt {
                shown(&mut rows, &mut seen, p, k);
            }
            if self.stretches {
                for (folds, run) in stretches(items, &t.body) {
                    let first = run[0].item;
                    let open = !folds || self.open.get(&items[first].seq).copied().unwrap_or(self.open_all);
                    if folds {
                        rows.push(Placed {
                            kind: RowKind::Steps,
                            key: format!("steps-{}", items[first].seq),
                            item: first,
                            result: None,
                            turn: k,
                            open,
                            caption_ms: None,
                            steps: Some(count_steps(items, &run)),
                            thread: Thread::Out,
                        });
                    }
                    // Folded, its notices stay in view.
                    for e in run.iter().filter(|e| open || items[e.item].role == Role::System) {
                        shown(&mut rows, &mut seen, *e, k);
                        if folds && open {
                            rows.last_mut().unwrap().thread = Thread::On;
                        }
                    }
                    if folds && open {
                        rows.last_mut().unwrap().thread = Thread::End;
                    }
                }
                continue;
            }
            if !t.foldable(items) {
                for e in &t.body {
                    shown(&mut rows, &mut seen, *e, k);
                }
                continue;
            }
            let start = items[t.first().item].seq;
            let open = self.open.get(&start).copied().unwrap_or(!t.finished || self.open_all);
            rows.push(Placed {
                kind: RowKind::Header,
                key: format!("turn-{start}"),
                item: t.first().item,
                result: None,
                turn: k,
                open,
                caption_ms: None,
                steps: None,
                thread: Thread::Out,
            });
            for e in if open { t.body.clone() } else { t.folded(items) } {
                shown(&mut rows, &mut seen, e, k);
            }
        }
        self.prompts = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.kind == RowKind::Shown && items[r.item].role == Role::User)
            .map(|(i, r)| PromptAt { row: i as u32, text: items[r.item].text.clone() })
            .collect();
        self.rows = rows;
    }

    fn row(&self, p: &Placed) -> Row {
        let turn = &self.turns[p.turn];
        Row {
            kind: p.kind,
            key: p.key.clone(),
            item: self.items[p.item].clone(),
            result: p.result.map(|r| self.items[r].clone()),
            turn_start: self.items[turn.first().item].seq,
            open: p.open,
            summary: (p.kind == RowKind::Header).then(|| turn.summary(&self.items)),
            steps: p.steps.clone(),
            thread: p.thread,
            caption_ms: p.caption_ms,
        }
    }
}

/// A session's conversation: its items in order and the turns the person opened or closed;
/// a client asks it for the rows it shows.
#[derive(uniffi::Object)]
pub struct ConversationView(Mutex<State>);

impl Default for ConversationView {
    fn default() -> Self {
        Self::new(false)
    }
}

#[uniffi::export]
impl ConversationView {
    /// `open_all`: finished turns open too, not only the running one.
    #[uniffi::constructor]
    pub fn new(open_all: bool) -> Self {
        Self(Mutex::new(State {
            items: Vec::new(),
            open: HashMap::new(),
            open_all,
            stretches: false,
            turns: Vec::new(),
            rows: Vec::new(),
            prompts: Vec::new(),
        }))
    }

    /// Items that came after those it has. Returns the number of rows.
    pub fn push(&self, items: Vec<Item>) -> u32 {
        self.change(|s| s.items.extend(items))
    }

    /// Items that came before those it has: an older page.
    pub fn prepend(&self, items: Vec<Item>) -> u32 {
        self.change(|s| {
            let mut all = items;
            all.append(&mut s.items);
            s.items = all;
        })
    }

    /// Every item at once, those it had dropped.
    pub fn replace(&self, items: Vec<Item>) -> u32 {
        self.change(|s| s.items = items)
    }

    /// Opens or closes a turn, by its start, as a tap on its header does.
    pub fn set_open(&self, turn_start: u64, open: bool) -> u32 {
        self.change(|s| {
            s.open.insert(turn_start, open);
        })
    }

    /// Finished turns open (true) or folded (false), except those opened or closed by hand.
    pub fn set_open_all(&self, open_all: bool) -> u32 {
        self.change(|s| s.open_all = open_all)
    }

    /// Folds steps by stretches, between what Claude said, where turns would fold: what is said
    /// stays in view, and each stretch is a line that opens.
    pub fn set_stretches(&self, stretches: bool) -> u32 {
        self.change(|s| s.stretches = stretches)
    }

    /// The steps of the turn that starts at `turn_start`, with what was said between them.
    pub fn steps(&self, turn_start: u64) -> Vec<Step> {
        let s = self.0.lock().unwrap();
        let Some(t) = s.turn(turn_start) else { return Vec::new() };
        let said = |e: &&Entry| {
            let item = &s.items[e.item];
            is_step(item) || item.role == Role::Assistant
        };
        let step = |e: &Entry| {
            let item = &s.items[e.item];
            let talk = item.role == Role::Assistant;
            Step {
                seq: item.seq,
                kind: if talk { StepKind::Said } else { step_kind(item) },
                failed: e.result.is_some_and(|r| s.items[r].error),
                item: e.item as u32,
                result: e.result.map(|r| r as u32),
                said: if talk {
                    item.text.trim().lines().next().unwrap_or_default().to_string()
                } else {
                    String::new()
                },
            }
        };
        t.body.iter().filter(said).map(step).collect()
    }

    /// How many steps that turn took.
    pub fn count_steps(&self, turn_start: u64) -> StepCount {
        let s = self.0.lock().unwrap();
        count_steps(&s.items, s.turn(turn_start).map_or(&[], |t| &t.body))
    }

    /// Whether any turn took a step.
    pub fn has_steps(&self) -> bool {
        self.0.lock().unwrap().items.iter().any(is_step)
    }

    /// An item by its place, as a [`Step`] names it.
    pub fn item(&self, index: u32) -> Option<Item> {
        self.0.lock().unwrap().items.get(index as usize).cloned()
    }

    /// How many rows there are.
    pub fn len(&self) -> u32 {
        self.0.lock().unwrap().rows.len() as u32
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.0.lock().unwrap().rows.is_empty()
    }

    /// How many items it holds.
    pub fn items_len(&self) -> u32 {
        self.0.lock().unwrap().items.len() as u32
    }

    /// Its last `count` items, oldest first: what a cache keeps.
    pub fn last_items(&self, count: u32) -> Vec<Item> {
        let s = self.0.lock().unwrap();
        s.items[s.items.len().saturating_sub(count as usize)..].to_vec()
    }

    /// The seq of its first item, where an older page ends.
    pub fn first_seq(&self) -> Option<u64> {
        self.0.lock().unwrap().items.first().map(|i| i.seq)
    }

    /// The questions, as AskUserQuestion's input JSON (for `lists::questions_of`), of a
    /// question at the end of the conversation with no answer yet: its last tool call is an
    /// AskUserQuestion without a result (phase PHS-20261214-rk9bm8 item 26).
    pub fn open_question(&self) -> Option<String> {
        let n = self.len();
        let rows = self.rows(n.saturating_sub(30), 30);
        let last = rows.iter().rev().find(|r| r.kind == RowKind::Shown && r.item.role == Role::Tool)?;
        (last.item.tool == "AskUserQuestion" && last.result.is_none()).then(|| last.item.detail.clone()).flatten()
    }

    /// Up to `count` rows from `from`.
    pub fn rows(&self, from: u32, count: u32) -> Vec<Row> {
        let s = self.0.lock().unwrap();
        let from = (from as usize).min(s.rows.len());
        let to = from.saturating_add(count as usize).min(s.rows.len());
        s.rows[from..to].iter().map(|p| s.row(p)).collect()
    }

    /// The person's prompts by row.
    pub fn prompts(&self) -> Vec<PromptAt> {
        self.0.lock().unwrap().prompts.clone()
    }

    /// Where each turn begins among the rows, by its header: what a list needs of every turn at once,
    /// without its rows.
    pub fn turn_rows(&self) -> Vec<TurnAt> {
        let s = self.0.lock().unwrap();
        let heads = s.rows.iter().enumerate().filter(|(_, r)| r.kind == RowKind::Header);
        heads
            .map(|(i, r)| {
                let prompt = s.turns[r.turn].prompt.map(|p| s.items[p.item].text.clone());
                TurnAt { row: i as u32, key: r.key.clone(), prompt }
            })
            .collect()
    }

    /// The row of the person's last prompt.
    pub fn last_prompt_row(&self) -> Option<u32> {
        self.0.lock().unwrap().prompts.last().map(|p| p.row)
    }

    /// Items whose text has `query` (any case), oldest first: a prompt or anything in a turn.
    pub fn find(&self, query: String) -> Vec<Found> {
        let s = self.0.lock().unwrap();
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for t in &s.turns {
            let start = s.items[t.first().item].seq;
            if s.stretches {
                let mut look = |e: &Entry, opens: u64, hidden: bool| {
                    // The words of a step are in its call or in what came of it.
                    for i in std::iter::once(e.item).chain(e.result) {
                        let item = &s.items[i];
                        if item.text.to_lowercase().contains(&q) {
                            out.push(Found { seq: item.seq, index: i as u32, turn_start: opens, hidden });
                            break;
                        }
                    }
                };
                if let Some(e) = &t.prompt {
                    look(e, start, false);
                }
                for (folds, run) in stretches(&s.items, &t.body) {
                    let first = s.items[run[0].item].seq;
                    let open = !folds || s.open.get(&first).copied().unwrap_or(s.open_all);
                    for e in &run {
                        look(e, first, !open && s.items[e.item].role != Role::System);
                    }
                }
                continue;
            }
            let folds = t.foldable(&s.items);
            let open = s.open.get(&start).copied().unwrap_or(!t.finished || s.open_all);
            let kept: Vec<usize> =
                if folds && !open { t.folded(&s.items).iter().map(|e| e.item).collect() } else { Vec::new() };
            for e in t.prompt.iter().chain(t.body.iter()) {
                let item = &s.items[e.item];
                if item.text.to_lowercase().contains(&q) {
                    let in_prompt = t.prompt.is_some_and(|p| p.item == e.item);
                    let hidden = folds && !open && !in_prompt && !kept.contains(&e.item);
                    out.push(Found { seq: item.seq, index: e.item as u32, turn_start: start, hidden });
                }
            }
        }
        out
    }

    /// The row that shows the item at `index` (a tool call's row shows its result too).
    pub fn row_of(&self, index: u32) -> Option<u32> {
        let s = self.0.lock().unwrap();
        let i = index as usize;
        s.rows.iter().position(|r| r.kind == RowKind::Shown && (r.item == i || r.result == Some(i))).map(|p| p as u32)
    }
}

impl State {
    fn turn(&self, start: u64) -> Option<&Turn> {
        self.turns.iter().find(|t| self.items[t.first().item].seq == start)
    }
}

impl ConversationView {
    fn change(&self, f: impl FnOnce(&mut State)) -> u32 {
        let mut s = self.0.lock().unwrap();
        f(&mut s);
        s.rebuild();
        s.rows.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(seq: u64, role: Role) -> Item {
        Item {
            seq,
            time_ms: seq as i64 * 1000,
            role,
            tool: String::new(),
            text: format!("text {seq}"),
            detail: None,
            diff: None,
            error: false,
        }
    }

    fn tool(seq: u64, name: &str) -> Item {
        Item { tool: name.into(), ..item(seq, Role::Tool) }
    }

    /// A question with no answer yet is the open one; answered, or followed by another tool
    /// call, it is not (phase PHS-20261214-rk9bm8 item 26).
    #[test]
    fn the_open_question_is_an_unanswered_last_ask() {
        let v = ConversationView::new(false);
        let mut ask = tool(2, "AskUserQuestion");
        ask.detail = Some(r#"{"questions":[{"question":"Which?"}]}"#.into());
        v.push(vec![item(1, Role::User), ask.clone()]);
        assert_eq!(v.open_question().as_deref(), ask.detail.as_deref());
        v.push(vec![Item { role: Role::ToolResult, ..item(3, Role::ToolResult) }]);
        assert_eq!(v.open_question(), None, "answered");
    }

    fn session() -> Vec<Item> {
        use Role::*;
        vec![
            item(1, User),
            item(2, Thinking),
            tool(3, "Edit"),
            item(4, System),
            item(5, ToolResult),
            tool(6, "Bash"),
            Item { error: true, ..item(7, ToolResult) },
            item(8, Assistant),
            item(9, Assistant),
            item(10, Turn),
            item(11, User),
            tool(12, "Read"),
            item(13, ToolResult),
        ]
    }

    fn shape(v: &ConversationView) -> Vec<(RowKind, u64, Option<u64>, bool)> {
        v.rows(0, 100).iter().map(|r| (r.kind, r.item.seq, r.result.as_ref().map(|i| i.seq), r.open)).collect()
    }

    #[test]
    fn a_finished_turn_folds_to_its_notices_last_reply_and_line_and_the_running_one_stays_open() {
        use RowKind::*;
        let v = ConversationView::new(false);
        v.push(session());
        assert_eq!(
            shape(&v),
            vec![
                (Shown, 1, None, false),
                (Header, 1, None, false),
                (Shown, 4, None, false),  // the notice between a call and its result
                (Shown, 9, None, false),  // the last reply
                (Shown, 10, None, false), // the turn's line
                (Shown, 11, None, false),
                (Header, 11, None, true), // running: open
                (Shown, 12, Some(13), false),
            ]
        );
        let rows = v.rows(0, 100);
        assert_eq!(rows[1].key, "turn-1");
        assert_eq!(rows[5].key, "11-1");
        let s = rows[1].summary.clone().unwrap();
        assert_eq!(
            (s.finished, s.parts.clone(), s.failed, s.worked.as_str()),
            (true, vec!["1 edit".to_string(), "1 command".to_string()], 1, "9s")
        );
        assert_eq!(v.prompts().iter().map(|p| p.row).collect::<Vec<_>>(), vec![0, 5]);
        assert_eq!(v.last_prompt_row(), Some(5));
        // opened by hand, every step shows, the call with its result
        assert_eq!(v.set_open(1, true), 12);
        assert_eq!(
            v.rows(2, 2).iter().map(|r| (r.item.seq, r.result.as_ref().map(|i| i.seq))).collect::<Vec<_>>(),
            vec![(2, None), (3, Some(5))]
        );
        assert_eq!(v.set_open_all(true), 12);
        assert_eq!(v.set_open(1, false), 8);
    }

    #[test]
    fn stretches_of_steps_fold_between_what_was_said() {
        use RowKind::*;
        let v = ConversationView::new(false);
        v.push(session());
        v.set_stretches(true);
        // the thinking and the notice are the stretch's; the notice stays in view, both replies do,
        // and the running turn's single step is no stretch; over each turn stands its line
        let folded = vec![
            (Header, 1, None, true),
            (Shown, 1, None, false),
            (Steps, 2, None, false),
            (Shown, 4, None, false),
            (Shown, 8, None, false),
            (Shown, 9, None, false),
            (Shown, 10, None, false),
            (Header, 11, None, true),
            (Shown, 11, None, false),
            (Shown, 12, Some(13), false),
        ];
        assert_eq!(shape(&v), folded);
        let line = v.rows(2, 1).remove(0);
        assert_eq!((line.key.as_str(), line.turn_start), ("steps-2", 1));
        assert_eq!(line.steps, Some(StepCount { steps: 2, edits: 1, failed: 1, agents: 0 }));
        assert_eq!(v.set_open_all(true), 13);
        assert_eq!(v.set_open(2, false), 10);
        v.set_open_all(false);
        // what is found in a fold says what opens it
        let found = v.find("text 7".into()).remove(0);
        assert_eq!((found.turn_start, found.hidden), (2, true));
        v.set_open(found.turn_start, true);
        assert_eq!(v.row_of(found.index), Some(6));
        // an opened stretch is a thread from its first row to its last
        let threads: Vec<_> = v.rows(1, 8).iter().map(|r| r.thread).collect();
        use Thread::*;
        assert_eq!(threads, vec![Out, Out, On, On, On, End, Out, Out]);
        // a question to the person is talk
        let mut ask = tool(21, "AskUserQuestion");
        ask.detail = Some("{}".into());
        v.replace(vec![item(20, Role::User), ask, item(22, Role::ToolResult), tool(23, "Read"), tool(24, "Agent")]);
        assert_eq!(
            shape(&v),
            vec![
                (Header, 20, None, true),
                (Shown, 20, None, false),
                (Shown, 21, Some(22), false),
                (Steps, 23, None, false)
            ]
        );
        assert_eq!(v.rows(0, 1)[0].steps, Some(v.count_steps(20)));
        assert_eq!(v.turn_rows(), vec![TurnAt { row: 0, key: "turn-20".into(), prompt: Some("text 20".into()) }]);
        assert_eq!(v.count_steps(20), StepCount { steps: 2, edits: 0, failed: 0, agents: 1 });
        // one whose prompt is on an older page has none
        v.replace(vec![tool(23, "Read"), item(24, Role::User), tool(25, "Read")]);
        let at: Vec<_> = v.turn_rows().into_iter().map(|t| (t.row, t.prompt.is_some())).collect();
        assert_eq!(at, vec![(0, false), (2, true)]);
    }

    #[test]
    fn a_turns_steps_are_listed_with_what_was_said_between_them() {
        let v = ConversationView::new(false);
        assert!(!v.has_steps());
        v.push(session());
        assert!(v.has_steps());
        let steps = v.steps(1);
        assert_eq!(
            steps.iter().map(|s| (s.seq, s.kind, s.failed)).collect::<Vec<_>>(),
            vec![
                (3, StepKind::Edit, false),
                (6, StepKind::Run, true),
                (8, StepKind::Said, false),
                (9, StepKind::Said, false),
            ]
        );
        assert_eq!(steps[2].said, "text 8");
        assert_eq!(v.item(steps[1].result.unwrap()).unwrap().seq, 7);
        assert_eq!(v.steps(11)[0].kind, StepKind::Look);
        assert!(v.steps(99).is_empty());
        assert_eq!(v.count_steps(99).steps, 0);
    }

    #[test]
    fn older_pages_keep_the_keys_of_the_rows_already_there_and_a_prompt_alone_is_a_turn() {
        let v = ConversationView::new(false);
        let all = session();
        v.push(all[10..].to_vec());
        let key = v.rows(0, 1)[0].key.clone();
        v.prepend(all[..10].to_vec());
        assert_eq!(v.rows(5, 1)[0].key, key);
        assert_eq!(v.first_seq(), Some(1));
        // a prompt with nothing after it yet (the experiment's run caught an eager body[0])
        v.replace(vec![item(1, Role::User), item(2, Role::Assistant), item(3, Role::User)]);
        assert_eq!(v.rows(0, 9).iter().map(|r| r.item.seq).collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn search_finds_folded_items_and_says_which_need_their_turn_opened() {
        let v = ConversationView::new(false);
        v.push(session());
        let found = v.find("TEXT 2".into());
        assert_eq!(found.iter().map(|f| (f.seq, f.hidden)).collect::<Vec<_>>(), vec![(2, true)]);
        assert_eq!(v.row_of(found[0].index), None);
        v.set_open(found[0].turn_start, true);
        assert_eq!(v.row_of(found[0].index), Some(2));
        // a result is found in its call's row
        assert_eq!(v.row_of(4), Some(3));
        assert!(!v.find("text 9".into())[0].hidden);
    }

    #[test]
    fn a_caption_marks_the_first_row_and_a_long_pause() {
        let v = ConversationView::new(false);
        let mut later = item(3, Role::User);
        later.time_ms = 3000 + 11 * 60_000;
        v.push(vec![item(1, Role::User), item(2, Role::Assistant), later]);
        let rows = v.rows(0, 3);
        assert_eq!(rows.iter().map(|r| r.caption_ms.is_some()).collect::<Vec<_>>(), vec![true, false, true]);
    }

    #[test]
    fn tools_are_said_as_what_they_did() {
        assert_eq!(tool_verb("Edit".into()), "Edited");
        assert_eq!(tool_verb("mcp__saarthi__ask_user_question".into()), "saarthi · ask_user_question");
        assert_eq!(tool_verb("Frobnicate".into()), "Frobnicate");
        assert!(is_edit_tool("Write".into()));
        assert_eq!(worked_for(156_000), "2m 36s");
        assert_eq!(worked_for(0), "1s");
        assert_eq!(worked_for(3_840_000), "1h 4m");
    }
}
