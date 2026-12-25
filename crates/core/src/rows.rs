//! A session's conversation as the rows a client shows (ADR-0083): a tool call with its
//! result, a prompt and what followed as a turn, a finished turn folded under a header, the
//! list keys, the time captions, the prompt map and search. The app and `saarthi tui` both
//! draw from a [`ConversationView`], which keeps the items and is asked for a range of rows
//! (EXP-20261209-gmkec8: about 1 ms a change at 5 000 items, where rebuilding in the app's
//! Kotlin took 3 to 8 ms and passing the whole list across about 150 ms).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::Question;
use crate::conversation::{Item, Role, ToolKind};

/// A caption with the time goes above a row that comes this long after the one before.
const CAPTION_GAP_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum RowKind {
    /// An item, a tool's call with its result.
    Shown,
    /// The header a foldable turn folds under.
    Header,
}

/// What a turn did, for its header: "Worked for 2m 36s · 2 edits · 3 reads", failures apart.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnSummary {
    /// It ended, or another prompt followed.
    pub finished: bool,
    /// How long it worked, from the prompt to its end: "45s", "2m 36s", "1h 4m".
    pub worked: String,
    /// "2 edits", "3 reads", "1 command", "2 searches", "3 agents", "1 other tool", the ones there are.
    pub parts: Vec<String>,
    /// Tool calls that failed.
    pub failed: u32,
}

/// One row of a conversation.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Row {
    pub kind: RowKind,
    /// The list key, the same for the same row as rows come and go around it: an item's id, or
    /// `from-<start>` for a header.
    pub key: String,
    /// The item shown; for a header, its turn's first.
    pub item: Item,
    /// The seq the row's turn starts at: what [`ConversationView::set_open`] takes.
    pub turn_start: u64,
    /// For a header: whether its turn is open.
    pub open: bool,
    pub summary: Option<TurnSummary>,
    /// A time to caption the row with: the first row, and a row long after the one before.
    pub caption_ms: Option<i64>,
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
    pub turn_start: u64,
    /// Its turn folds, and it is folded now: open it to show the item.
    pub hidden: bool,
}

/// Whether a tool changes files: its call shows the edit.
#[uniffi::export]
pub fn is_edit_tool(kind: ToolKind) -> bool {
    kind.edits()
}

/// A tool call said as what it did: "Read", "Edited", "Ran"; an MCP tool as its server and
/// tool, `mcp__saarthi__ask_user_question` as "saarthi · ask_user_question". By Claude Code's own names, for
/// the app alone until it says a call by its kind, as [`crate::vocabulary::verb`] does.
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

/// A turn's time as its header says it, a second at least: "45s", "2m 36s", "1h 4m".
fn worked_for(ms: i64) -> String {
    crate::format::elapsed(ms.max(1000) as u64)
}

/// A turn by the places of its items.
struct Turn {
    prompt: Option<usize>,
    body: Vec<usize>,
    finished: bool,
}

/// One prompt, or message that came, and what followed up to the next. Finished once it is said to have
/// ended, or another followed.
fn turns(items: &[Item]) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for (i, item) in items.iter().enumerate().filter(|(_, i)| !i.unnamed()) {
        if item.begins() {
            if let Some(t) = out.last_mut() {
                t.finished = true;
            }
            out.push(Turn { prompt: Some(i), body: Vec::new(), finished: false });
            continue;
        }
        if out.is_empty() {
            out.push(Turn { prompt: None, body: Vec::new(), finished: false });
        }
        let turn = out.last_mut().expect("not empty");
        turn.finished |= matches!(item.role, Role::Turn | Role::Stopped);
        turn.body.push(i);
    }
    out
}

impl Turn {
    fn first(&self) -> usize {
        self.prompt.unwrap_or_else(|| self.body[0])
    }

    /// Worth folding: a tool call, thinking, or more than one reply.
    fn foldable(&self, items: &[Item]) -> bool {
        self.body.iter().any(|i| matches!(items[*i].role, Role::Tool | Role::Thinking))
            || self.body.iter().filter(|i| items[**i].role == Role::Assistant).count() > 1
    }

    /// Folded, a turn keeps its last reply, how it ended, its notices, the prompts and messages in it, where it
    /// started an agent and a compaction's summary (itself folded, under the "Conversation compacted" notice) in view.
    fn folded(&self, items: &[Item]) -> Vec<usize> {
        let own = |i: &usize| items[*i].parent.is_empty();
        let reply = self.body.iter().rfind(|i| items[**i].role == Role::Assistant && own(i));
        let kept = |i: &&usize| {
            let role = items[**i].role;
            Some(*i) == reply
                || matches!(role, Role::Turn | Role::System | Role::Stopped | Role::Compaction)
                || own(i) && (matches!(role, Role::User | Role::Message) || items[**i].kind == ToolKind::Agent)
        };
        self.body.iter().filter(kept).copied().collect()
    }

    fn summary(&self, items: &[Item]) -> TurnSummary {
        let calls: Vec<&Item> = self.body.iter().map(|i| &items[*i]).filter(|i| i.role == Role::Tool).collect();
        let count = |of: fn(ToolKind) -> bool| calls.iter().filter(|i| of(i.kind)).count();
        let edits = count(ToolKind::edits);
        let reads = count(|k| k == ToolKind::Read);
        let commands = count(|k| k == ToolKind::Shell);
        let searches = count(|k| matches!(k, ToolKind::Search | ToolKind::Fetch));
        let agents = count(|k| k == ToolKind::Agent);
        let other = calls.len() - edits - reads - commands - searches - agents;
        let n = |k: usize, one: &str, many: &str| (k > 0).then(|| format!("{k} {}", if k == 1 { one } else { many }));
        let parts = [
            n(edits, "edit", "edits"),
            n(reads, "read", "reads"),
            n(commands, "command", "commands"),
            n(searches, "search", "searches"),
            n(agents, "agent", "agents"),
            n(other, "other tool", "other tools"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let first = items[self.first()].time_ms;
        let ended = self.body.iter().rfind(|i| matches!(items[**i].role, Role::Turn | Role::Stopped));
        let last = ended.or(self.body.last()).map_or(first, |i| items[*i].time_ms);
        TurnSummary {
            finished: self.finished,
            worked: worked_for(last - first),
            parts,
            failed: calls.iter().filter(|i| i.result.as_ref().is_some_and(|r| r.error)).count() as u32,
        }
    }
}

/// A row by the place of its item, before it is copied out.
struct Placed {
    kind: RowKind,
    item: usize,
    turn: usize,
    open: bool,
    caption_ms: Option<i64>,
}

struct State {
    /// In the order of their events.
    items: Vec<Item>,
    /// Where each is, by its id.
    at: HashMap<String, usize>,
    /// The last event anything was said in.
    last_seq: u64,
    /// Turns the person opened or closed, by their start; the rest are open while they run,
    /// or always with `open_all`.
    open: HashMap<u64, bool>,
    open_all: bool,
    turns: Vec<Turn>,
    rows: Vec<Placed>,
    prompts: Vec<PromptAt>,
}

impl State {
    /// Takes what events say: an item that is there gets what it lacked, another goes where its event has
    /// it. Of an event that comes again, as read again, what it does not say now goes.
    fn say(&mut self, said: Vec<Item>) {
        let again: HashSet<u64> = said.iter().map(|i| i.seq).filter(|seq| *seq <= self.last_seq).collect();
        if self.items.iter().any(|i| again.contains(&i.seq)) {
            let now: HashSet<&str> = said.iter().map(|i| i.id.as_str()).collect();
            self.items.retain(|i| !again.contains(&i.seq) || now.contains(i.id.as_str()));
            self.find();
        }
        // From where on the items are to be put in order again.
        let mut from = usize::MAX;
        for mut item in said {
            self.last_seq = self.last_seq.max(item.seq);
            if let Some(at) = self.at.get(&item.id).copied() {
                let held = &mut self.items[at];
                if !held.unnamed() || item.unnamed() {
                    held.add(item);
                    continue;
                }
                // The call, after its result or how it was made: it is where it was called.
                item.add(std::mem::take(held));
                from = from.min(at);
            }
            if self.items.last().is_some_and(|last| last.seq > item.seq) {
                from = from.min(self.items.partition_point(|i| i.seq <= item.seq));
            }
            self.at.insert(item.id.clone(), self.items.len());
            self.items.push(item);
        }
        if from < self.items.len() {
            let mut rest = self.items.split_off(from);
            rest.retain(|i| !i.id.is_empty());
            rest.sort_by_key(|i| i.seq);
            self.at.extend(rest.iter().enumerate().map(|(n, i)| (i.id.clone(), from + n)));
            self.items.append(&mut rest);
        }
    }

    fn find(&mut self) {
        self.at = self.items.iter().enumerate().map(|(n, i)| (i.id.clone(), n)).collect();
    }

    fn is_open(&self, t: &Turn) -> bool {
        let start = self.items[t.first()].seq;
        self.open.get(&start).copied().unwrap_or(!t.finished || self.open_all)
    }

    fn rebuild(&mut self) {
        self.turns = turns(&self.items);
        let items = &self.items;
        let mut rows: Vec<Placed> = Vec::new();
        let shown = |rows: &mut Vec<Placed>, item: usize, turn: usize| {
            let time_ms = items[item].time_ms;
            let caption_ms = match rows.last() {
                None => Some(time_ms),
                Some(p) if p.kind == RowKind::Shown && time_ms - items[p.item].time_ms > CAPTION_GAP_MS => {
                    Some(time_ms)
                }
                _ => None,
            };
            rows.push(Placed { kind: RowKind::Shown, item, turn, open: false, caption_ms });
        };
        for (k, t) in self.turns.iter().enumerate() {
            if let Some(p) = t.prompt {
                shown(&mut rows, p, k);
            }
            if !t.foldable(items) {
                t.body.iter().for_each(|i| shown(&mut rows, *i, k));
                continue;
            }
            let open = self.is_open(t);
            rows.push(Placed { kind: RowKind::Header, item: t.first(), turn: k, open, caption_ms: None });
            if open {
                t.body.iter().for_each(|i| shown(&mut rows, *i, k));
            } else {
                t.folded(items).into_iter().for_each(|i| shown(&mut rows, i, k));
            }
        }
        self.prompts = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.kind == RowKind::Shown && items[r.item].is_prompt())
            .map(|(i, r)| PromptAt { row: i as u32, text: items[r.item].text.clone() })
            .collect();
        self.rows = rows;
    }

    fn row(&self, p: &Placed) -> Row {
        let turn = &self.turns[p.turn];
        let turn_start = self.items[turn.first()].seq;
        let item = self.items[p.item].clone();
        Row {
            kind: p.kind,
            key: if p.kind == RowKind::Header { format!("from-{turn_start}") } else { item.id.clone() },
            item,
            turn_start,
            open: p.open,
            summary: (p.kind == RowKind::Header).then(|| turn.summary(&self.items)),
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

impl ConversationView {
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
}

#[uniffi::export]
impl ConversationView {
    /// `open_all`: finished turns open too, not only the running one.
    #[uniffi::constructor]
    pub fn new(open_all: bool) -> Self {
        Self(Mutex::new(State {
            items: Vec::new(),
            at: HashMap::new(),
            last_seq: 0,
            open: HashMap::new(),
            open_all,
            turns: Vec::new(),
            rows: Vec::new(),
            prompts: Vec::new(),
        }))
    }

    /// What events say, whole events at a time: new ones, an older page, or some it has already. Returns
    /// the number of rows.
    pub fn push(&self, items: Vec<Item>) -> u32 {
        self.change(|s| s.say(items))
    }

    /// These items and no other.
    pub fn replace(&self, items: Vec<Item>) -> u32 {
        self.change(|s| {
            (s.items, s.last_seq) = (Vec::new(), 0);
            s.at.clear();
            s.say(items);
        })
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

    /// How many rows there are.
    pub fn len(&self) -> u32 {
        self.0.lock().unwrap().rows.len() as u32
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.0.lock().unwrap().rows.is_empty()
    }

    /// What a question at the end of the conversation with no answer yet asks: the last tool call of the
    /// turn under way asks and has no result (phase PHS-20261214-rk9bm8 item 26). Empty when there is none.
    pub fn open_question(&self) -> Vec<Question> {
        let s = self.0.lock().unwrap();
        // What only a hook said yet of a call is none.
        let last = s.items.iter().rev().filter(|i| !i.unnamed()).take(30);
        let last = last.into_iter().find(|i| matches!(i.role, Role::Tool | Role::Turn | Role::Stopped));
        last.filter(|i| i.result.is_none()).map(|i| i.questions.clone()).unwrap_or_default()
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

    /// The row of the person's last prompt.
    pub fn last_prompt_row(&self) -> Option<u32> {
        self.0.lock().unwrap().prompts.last().map(|p| p.row)
    }

    /// When the last turn it has began.
    pub(crate) fn turn_began(&self) -> Option<i64> {
        let s = self.0.lock().unwrap();
        s.turns.last().and_then(|t| t.prompt).map(|i| s.items[i].time_ms)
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
            let start = s.items[t.first()].seq;
            let folded = (t.foldable(&s.items) && !s.is_open(t)).then(|| t.folded(&s.items));
            for i in t.prompt.iter().chain(&t.body) {
                let item = &s.items[*i];
                let result = item.result.as_ref().map(|r| r.text.as_str());
                if [Some(item.text.as_str()), result].into_iter().flatten().any(|t| t.to_lowercase().contains(&q)) {
                    let hidden = t.prompt != Some(*i) && folded.as_ref().is_some_and(|kept| !kept.contains(i));
                    out.push(Found { seq: item.seq, index: *i as u32, turn_start: start, hidden });
                }
            }
        }
        out
    }

    /// The row that shows the item at `index`.
    pub fn row_of(&self, index: u32) -> Option<u32> {
        let s = self.0.lock().unwrap();
        s.rows.iter().position(|r| r.kind == RowKind::Shown && r.item == index as usize).map(|p| p as u32)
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
    use crate::ToolResult;

    fn item(seq: u64, role: Role) -> Item {
        Item {
            id: seq.to_string(),
            seq,
            time_ms: seq as i64 * 1000,
            role,
            text: format!("text {seq}"),
            ..Default::default()
        }
    }

    fn call(seq: u64, kind: ToolKind) -> Item {
        Item { id: format!("call{seq}"), kind, tool: format!("{kind:?}"), ..item(seq, Role::Tool) }
    }

    /// What a call returned, said by an event after it.
    fn result(seq: u64, of: u64, error: bool) -> Item {
        let result = Some(ToolResult { text: format!("result {of}"), error, diff: None });
        Item { id: format!("call{of}"), text: String::new(), result, ..item(seq, Role::Tool) }
    }

    /// A question with no answer yet is the open one; answered, or its turn over, it is not (phase
    /// PHS-20261214-rk9bm8 item 26).
    #[test]
    fn the_open_question_is_an_unanswered_last_ask() {
        let v = ConversationView::new(false);
        let questions = vec![Question { question: "Which?".into(), ..Default::default() }];
        let ask = Item { questions: questions.clone(), ..call(2, ToolKind::Ask) };
        v.push(vec![item(1, Role::User), ask.clone()]);
        assert_eq!(v.open_question(), questions);
        v.push(vec![result(3, 2, false)]);
        assert!(v.open_question().is_empty(), "answered");
        // What only a hook said yet of calls whose lines are on their way hides none.
        v.replace(vec![item(1, Role::User), ask.clone()]);
        v.push((10..60).map(|n| Item { result: None, ..result(n, n, false) }).collect());
        assert_eq!(v.open_question(), questions);
        v.replace(vec![item(1, Role::User), ask, item(3, Role::Stopped)]);
        assert!(v.open_question().is_empty(), "stopped");
    }

    fn session() -> Vec<Item> {
        use Role::*;
        vec![
            item(1, User),
            item(2, Thinking),
            call(3, ToolKind::Edit),
            item(4, System),
            result(5, 3, false),
            call(6, ToolKind::Shell),
            result(7, 6, true),
            item(8, Assistant),
            item(9, Assistant),
            item(10, Turn),
            item(11, User),
            call(12, ToolKind::Read),
            result(13, 12, false),
        ]
    }

    fn shape(v: &ConversationView) -> Vec<(RowKind, u64, bool, bool)> {
        v.rows(0, 100).iter().map(|r| (r.kind, r.item.seq, r.item.result.is_some(), r.open)).collect()
    }

    #[test]
    fn a_finished_turn_folds_to_its_notices_last_reply_and_line_and_the_running_one_stays_open() {
        use RowKind::*;
        let v = ConversationView::new(false);
        v.push(session());
        assert_eq!(
            shape(&v),
            vec![
                (Shown, 1, false, false),
                (Header, 1, false, false),
                (Shown, 4, false, false),  // the notice between a call and its result
                (Shown, 9, false, false),  // the last reply
                (Shown, 10, false, false), // the turn's line
                (Shown, 11, false, false),
                (Header, 11, false, true), // running: open
                (Shown, 12, true, false),
            ]
        );
        let rows = v.rows(0, 100);
        assert_eq!(rows[1].key, "from-1");
        assert_eq!(rows[5].key, "11");
        let s = rows[1].summary.clone().unwrap();
        assert_eq!(
            (s.finished, s.parts.clone(), s.failed, s.worked.as_str()),
            (true, vec!["1 edit".to_string(), "1 command".to_string()], 1, "9s")
        );
        assert_eq!(v.prompts().iter().map(|p| p.row).collect::<Vec<_>>(), vec![0, 5]);
        assert_eq!(v.last_prompt_row(), Some(5));
        // opened by hand, every step shows, the call with its result
        assert_eq!(v.set_open(1, true), 12);
        let steps: Vec<_> = v.rows(2, 2).iter().map(|r| (r.item.seq, r.item.result.is_some())).collect();
        assert_eq!(steps, vec![(2, false), (3, true)]);
        assert_eq!(v.set_open_all(true), 12);
        assert_eq!(v.set_open(1, false), 8);
    }

    /// An interrupt ends the turn as its own line does; a subagent's prompt begins none, and its last
    /// words are not the turn's.
    #[test]
    fn a_stopped_turn_is_over_and_a_subagent_s_words_are_within_it() {
        let v = ConversationView::new(false);
        let of = |i: Item| Item { parent: "agent:x".into(), ..i };
        v.push(vec![
            item(1, Role::User),
            call(2, ToolKind::Agent),
            item(3, Role::Assistant),
            of(item(4, Role::User)),
            of(item(5, Role::Assistant)),
        ]);
        assert_eq!((v.len(), v.prompts().len()), (6, 1));
        v.push(vec![item(6, Role::Stopped)]);
        let rows = v.rows(0, 9);
        assert!(rows[1].summary.as_ref().unwrap().finished && !rows[1].open);
        assert_eq!(rows.iter().map(|r| r.item.seq).collect::<Vec<_>>(), [1, 1, 2, 3, 6]);
    }

    /// What is typed or comes while claude works is part of the turn, stays in view when it folds, and is on the
    /// map of prompts when a person wrote it.
    #[test]
    fn a_prompt_within_a_turn_begins_none_and_stays_in_view() {
        let v = ConversationView::new(false);
        let within = |i: Item| Item { within: true, ..i };
        v.push(vec![
            item(1, Role::User),
            call(2, ToolKind::Agent),
            within(item(3, Role::User)),
            within(item(4, Role::Message)),
            item(5, Role::Assistant),
            item(6, Role::Turn),
            item(7, Role::Message),
            item(8, Role::Assistant),
        ]);
        let rows = v.rows(0, 99);
        let shown: Vec<_> = rows.iter().map(|r| (r.kind == RowKind::Header, r.item.seq)).collect();
        assert_eq!(
            shown,
            [(false, 1), (true, 1), (false, 2), (false, 3), (false, 4), (false, 5), (false, 6), (false, 7), (false, 8)]
        );
        assert_eq!(rows[1].summary.as_ref().unwrap().worked, "5s");
        assert_eq!(v.prompts().iter().map(|p| p.row).collect::<Vec<_>>(), [0, 3]);
        assert_eq!(v.turn_began(), Some(7000));
    }

    #[test]
    fn older_pages_keep_the_keys_of_the_rows_already_there_and_a_prompt_alone_is_a_turn() {
        let v = ConversationView::new(false);
        let all = session();
        v.push(all[10..].to_vec());
        let key = v.rows(0, 1)[0].key.clone();
        v.push(all[..10].to_vec());
        assert_eq!(v.rows(5, 1)[0].key, key);
        assert_eq!(v.first_seq(), Some(1));
        // a prompt with nothing after it yet (the experiment's run caught an eager body[0])
        v.replace(vec![item(1, Role::User), item(2, Role::Assistant), item(3, Role::User)]);
        assert_eq!(v.rows(0, 9).iter().map(|r| r.item.seq).collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    /// Whatever comes first, of a call, how it was made and what it returned, the call is where it was made.
    #[test]
    fn a_call_is_one_row_in_its_own_place_whatever_is_heard_of_it_first() {
        let shown = |v: &ConversationView| {
            v.rows(0, 99)
                .iter()
                .filter(|r| r.kind == RowKind::Shown)
                .map(|r| (r.item.seq, r.item.tool.clone(), r.item.result.clone().map(|r| r.text)))
                .collect::<Vec<_>>()
        };
        let v = ConversationView::new(false);
        // A page that begins between the two shows nothing of a call it does not know.
        v.push(vec![result(7, 6, false), item(8, Role::Assistant)]);
        assert_eq!(shown(&v), [(8, String::new(), None)]);
        v.push(vec![item(5, Role::Assistant), call(6, ToolKind::Shell)]);
        assert_eq!(
            shown(&v),
            [(5, "".into(), None), (6, "Shell".into(), Some("result 6".into())), (8, "".into(), None)]
        );
        // A hook ahead of the lines: what claude said before the call comes before it.
        v.push(vec![Item { result: None, ..result(9, 11, false) }]);
        v.push(vec![item(10, Role::Assistant)]);
        v.push(vec![call(11, ToolKind::Read)]);
        assert_eq!(shown(&v)[3..], [(10, "".into(), None), (11, "Read".into(), None)]);
        v.push(vec![result(12, 11, true)]);
        assert_eq!(shown(&v).len(), 5);
        assert_eq!(v.find("result 11".into()).len(), 1, "a result is found in its call's row");
    }

    /// An event the hub has read again comes with the same seq and other facts, which are what it says.
    #[test]
    fn an_event_read_again_says_what_it_says_now() {
        let v = ConversationView::new(true);
        let more = Item { id: "2b".into(), ..item(2, Role::Assistant) };
        v.push(vec![
            item(1, Role::User),
            item(2, Role::Assistant),
            more,
            call(3, ToolKind::Shell),
            result(4, 3, false),
        ]);
        let better = Item { text: "better".into(), ..item(2, Role::Assistant) };
        let new = Item { id: "2c".into(), ..item(2, Role::System) };
        v.push(vec![better, new, call(3, ToolKind::Read)]);
        let items = v.last_items(9);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["1", "2", "2c", "call3"]);
        assert_eq!(items[1].text, "better");
        assert_eq!((items[3].kind, items[3].result.is_some()), (ToolKind::Read, true));
        v.push(vec![result(4, 3, true), item(5, Role::Turn)]);
        assert_eq!((v.items_len(), v.last_items(2)[0].result.as_ref().unwrap().error), (5, true));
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
        assert!(is_edit_tool(ToolKind::Write) && !is_edit_tool(ToolKind::Read));
        assert_eq!(worked_for(156_000), "2m 36s");
        assert_eq!(worked_for(0), "1s");
        assert_eq!(worked_for(3_840_000), "1h 4m");
    }
}
