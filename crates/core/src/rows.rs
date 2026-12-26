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
    /// The header a foldable turn folds under; with [`ConversationView::set_stretches`] the line
    /// that stands over every turn, with its steps, and folds nothing.
    Header,
    /// With [`ConversationView::set_stretches`]: the line a stretch of steps folds under, between
    /// one thing Claude said and the next.
    Steps,
    /// In an opened stretch: steps of one kind that follow each other, as one line that opens to them.
    Like,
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

/// A step, for a list of them; its item is asked for with [`ConversationView::item`] as it is shown.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Step {
    pub seq: u64,
    /// Its item's id.
    pub key: String,
    pub kind: ToolKind,
    pub failed: bool,
    pub item: u32,
}

/// A line of the list of a whole conversation's steps.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ListedKind {
    /// A turn begins, with the prompt that began it if that is loaded.
    Turn,
    /// What was said: by Claude, by an agent, by the person meanwhile, or asked of them.
    Said,
    /// A step, or several of one kind that follow each other.
    Steps,
}

/// What the list is sifted by.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum Sift {
    All,
    Edits,
    Failed,
    Agents,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Listed {
    pub kind: ListedKind,
    /// The list key, the same for the same line as others come and go around it.
    pub key: String,
    /// The seq its turn starts at.
    pub turn: u64,
    /// The first line of what was said, or of the prompt.
    pub said: String,
    /// The item that was said; for a turn its first.
    pub item: u32,
    pub time_ms: i64,
    /// The steps, one or more; for something Claude asked, the call.
    pub steps: Vec<Step>,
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
    /// The list key, the same for the same row as rows come and go around it: an item's id,
    /// `from-<its first item's>` for a header, `steps-…` for a stretch and `like-…` for like steps.
    pub key: String,
    /// The item shown; for a header, its turn's first, and for a stretch, the stretch's.
    pub item: Item,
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
    /// The steps that stand as this one line, with [`RowKind::Like`].
    pub like: Vec<Step>,
    /// A time to caption the row with: the first row, and a row long after the one before.
    pub caption_ms: Option<i64>,
}

/// Where a turn begins, by its header's row and key, and the prompt that began it, if that is loaded.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TurnAt {
    pub row: u32,
    pub key: String,
    /// Nothing, too, for one that began with a message of an agent's or another session's.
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

/// Whether a tool changes files: its call shows the edit.
#[uniffi::export]
pub fn is_edit_tool(kind: ToolKind) -> bool {
    kind.edits()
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

/// A call of the session's own. A question to the person is talk and no step.
fn is_step(item: &Item) -> bool {
    item.role == Role::Tool && item.kind != ToolKind::Ask && item.parent.is_empty() && !item.unnamed()
}

fn failed(item: &Item) -> bool {
    item.result.as_ref().is_some_and(|r| r.error)
}

fn count_steps(items: &[Item], places: &[usize]) -> StepCount {
    let steps: Vec<&Item> = places.iter().map(|i| &items[*i]).filter(|i| is_step(i)).collect();
    let count = |of: fn(&Item) -> bool| steps.iter().filter(|i| of(i)).count() as u32;
    StepCount {
        steps: steps.len() as u32,
        edits: count(|i| i.kind.edits()),
        failed: count(failed),
        agents: count(|i| i.kind == ToolKind::Agent),
    }
}

/// A turn's body in stretches: steps with the thinking, the notices and a subagent's own items among
/// them, and by itself each item that is talk. Where an agent was started stands by itself too, as it has a state
/// to be seen, with only what it did. A single step is no stretch.
fn stretches(items: &[Item], body: &[usize]) -> Vec<(bool, Vec<usize>)> {
    let within = |i: usize| !items[i].parent.is_empty();
    let starts = |i: usize| is_step(&items[i]) && items[i].kind == ToolKind::Agent;
    let mut out: Vec<(bool, Vec<usize>)> = Vec::new();
    for &i in body {
        let begins = is_step(&items[i]) || within(i) || items[i].role == Role::Thinking;
        let joins = begins && !starts(i) || items[i].role == Role::System;
        match out.last_mut() {
            Some((true, run)) if within(i) || joins && !starts(run[0]) => run.push(i),
            _ => out.push((begins, vec![i])),
        }
    }
    for (folds, run) in &mut out {
        *folds = *folds && (count_steps(items, run).steps > 1 || run.iter().any(|i| within(*i)));
    }
    out
}

/// Items that stand as one line: steps that are over, went well and are of one kind, with the thinking between them. An
/// agent, a failure and what still runs stand alone, as everything else does.
fn alike(items: &[Item], run: &[usize]) -> Vec<Vec<usize>> {
    let fits = |i: usize| {
        let item = &items[i];
        let well = is_step(item) && item.kind != ToolKind::Agent && item.result.as_ref().is_some_and(|r| !r.error);
        well.then_some(match item.kind {
            ToolKind::Write => (ToolKind::Edit, ""),
            // Of a tool that is of no kind only itself is like it.
            ToolKind::Other => (ToolKind::Other, item.tool.as_str()),
            kind => (kind, ""),
        })
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut at = 0;
    while at < run.len() {
        let (mut last, mut next) = (at, at + 1);
        if let Some(like) = fits(run[at]) {
            while next < run.len() {
                if fits(run[next]) == Some(like) {
                    last = next;
                } else if items[run[next]].role != Role::Thinking {
                    break;
                }
                next += 1;
            }
        }
        out.push(run[at..=last].to_vec());
        at = last + 1;
    }
    out
}

/// A row by the place of its item, before it is copied out.
struct Placed {
    kind: RowKind,
    item: usize,
    turn: usize,
    open: bool,
    caption_ms: Option<i64>,
    steps: Option<StepCount>,
    thread: Thread,
    like: Vec<usize>,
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
    /// Lines of like steps the person opened, by the first one's id.
    open_like: HashSet<String>,
    /// Steps fold by stretches, and turns do not.
    stretches: bool,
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

    /// Whether a stretch that begins with that item is open.
    fn is_run_open(&self, first: usize) -> bool {
        self.open.get(&self.items[first].seq).copied().unwrap_or(self.open_all)
    }

    fn turn(&self, start: u64) -> Option<&Turn> {
        self.turns.iter().find(|t| self.items[t.first()].seq == start)
    }

    fn step(&self, i: usize) -> Step {
        let item = &self.items[i];
        Step { seq: item.seq, key: item.id.clone(), kind: item.kind, failed: failed(item), item: i as u32 }
    }

    fn rebuild(&mut self) {
        self.turns = turns(&self.items);
        let items = &self.items;
        let mut rows: Vec<Placed> = Vec::new();
        let shown = |rows: &mut Vec<Placed>, item: usize, turn: usize| {
            let time_ms = items[item].time_ms;
            // Among stretches a turn's line stands between a row and the one before it.
            let before = rows.iter().rev().find(|r| !self.stretches || r.kind != RowKind::Header);
            let caption_ms = match before {
                None => Some(time_ms),
                Some(p) if p.kind == RowKind::Shown && time_ms - items[p.item].time_ms > CAPTION_GAP_MS => {
                    Some(time_ms)
                }
                _ => None,
            };
            let (steps, thread) = (None, Thread::Out);
            let like = Vec::new();
            rows.push(Placed { kind: RowKind::Shown, item, turn, open: false, caption_ms, steps, thread, like });
        };
        let line = |kind, item, turn, open, steps| {
            let (caption_ms, thread) = (None, Thread::Out);
            Placed { kind, item, turn, open, caption_ms, steps, thread, like: Vec::new() }
        };
        for (k, t) in self.turns.iter().enumerate() {
            if self.stretches {
                rows.push(line(RowKind::Header, t.first(), k, true, Some(count_steps(items, &t.body))));
            }
            if let Some(p) = t.prompt {
                shown(&mut rows, p, k);
            }
            if self.stretches {
                for (folds, run) in stretches(items, &t.body) {
                    let open = !folds || self.is_run_open(run[0]);
                    if folds {
                        rows.push(line(RowKind::Steps, run[0], k, open, Some(count_steps(items, &run))));
                    }
                    // Folded, its notices stay in view.
                    if !open {
                        let notices = run.iter().filter(|i| items[**i].role == Role::System);
                        notices.for_each(|i| shown(&mut rows, *i, k));
                    } else {
                        for group in alike(items, &run) {
                            let from = rows.len();
                            let like = group.len() > 1;
                            let opened = !like || self.open_like.contains(&items[group[0]].id);
                            if like {
                                rows.push(line(RowKind::Like, group[0], k, opened, None));
                                rows[from].like = group.iter().filter(|i| is_step(&items[**i])).copied().collect();
                            }
                            group.iter().filter(|_| opened).for_each(|i| shown(&mut rows, *i, k));
                            for r in rows[from..].iter_mut().filter(|_| folds) {
                                r.thread = Thread::On;
                            }
                        }
                    }
                    if folds && open {
                        rows.last_mut().expect("its items").thread = Thread::End;
                    }
                }
                continue;
            }
            if !t.foldable(items) {
                t.body.iter().for_each(|i| shown(&mut rows, *i, k));
                continue;
            }
            let open = self.is_open(t);
            rows.push(line(RowKind::Header, t.first(), k, open, None));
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
            key: match p.kind {
                RowKind::Header => format!("from-{}", item.id),
                RowKind::Steps => format!("steps-{}", item.id),
                RowKind::Like => format!("like-{}", item.id),
                RowKind::Shown => item.id.clone(),
            },
            item,
            turn_start,
            open: p.open,
            summary: (p.kind == RowKind::Header).then(|| turn.summary(&self.items)),
            steps: p.steps.clone(),
            thread: p.thread,
            like: p.like.iter().map(|i| self.step(*i)).collect(),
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
            open_like: HashSet::new(),
            stretches: false,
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

    /// Folds steps by stretches, between what Claude said, where turns would fold: what is said
    /// stays in view, and each stretch is a line that opens.
    pub fn set_stretches(&self, stretches: bool) -> u32 {
        self.change(|s| s.stretches = stretches)
    }

    /// Opens or closes a line of like steps, by its first one's key.
    pub fn set_like_open(&self, first: String, open: bool) -> u32 {
        self.change(|s| {
            if open {
                s.open_like.insert(first);
            } else {
                s.open_like.remove(&first);
            }
        })
    }

    /// Opens what the item at `index` is folded in.
    pub fn reveal(&self, index: u32) -> u32 {
        let i = index as usize;
        self.change(|s| {
            let (mut opens, mut like) = (None, None);
            for t in s.turns.iter().filter(|t| t.body.contains(&i)) {
                if !s.stretches {
                    opens = Some(s.items[t.first()].seq);
                }
                for (_, run) in stretches(&s.items, &t.body).iter().filter(|(_, run)| s.stretches && run.contains(&i)) {
                    opens = Some(s.items[run[0]].seq);
                    let group = alike(&s.items, run).into_iter().find(|g| g.len() > 1 && g.contains(&i));
                    like = group.map(|g| s.items[g[0]].id.clone());
                }
            }
            s.open.extend(opens.map(|o| (o, true)));
            s.open_like.extend(like);
        })
    }

    /// The whole conversation as its steps, turn by turn, with what was said between them: those `sift` keeps, and
    /// that have every word of `query` in what was asked, done or came back. Like steps that follow each other are one
    /// line, but where they are searched for. A turn has a line only if something of it does.
    pub fn listed(&self, sift: Sift, query: String) -> Vec<Listed> {
        let s = self.0.lock().unwrap();
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        let has = |i: usize| {
            let item = &s.items[i];
            let result = item.result.as_ref();
            let parts =
                [Some(&item.text), item.detail.as_ref(), result.map(|r| &r.text), result.and_then(|r| r.diff.as_ref())];
            let all: String = parts.into_iter().flatten().map(|p| p.to_lowercase() + " ").collect();
            words.iter().all(|w| all.contains(w))
        };
        // Every call of the session's own, a question too, and all that is said.
        let of_talk = |i: usize| {
            let item = &s.items[i];
            let talk = matches!(item.role, Role::Tool | Role::Assistant | Role::Message | Role::User);
            talk && item.parent.is_empty() && !item.unnamed()
        };
        let keeps = |i: usize| {
            let item = &s.items[i];
            (match sift {
                Sift::All => of_talk(i),
                Sift::Edits => is_step(item) && item.kind.edits(),
                Sift::Failed => is_step(item) && failed(item),
                Sift::Agents => is_step(item) && item.kind == ToolKind::Agent,
            }) && (words.is_empty() || has(i))
        };
        let mut out = Vec::new();
        for t in &s.turns {
            let first = t.first();
            let all: Vec<usize> = t.body.iter().copied().filter(|i| of_talk(*i)).collect();
            // Alike as they follow each other in the talk, and only then sifted.
            let groups = if words.is_empty() { alike(&s.items, &all) } else { all.iter().map(|i| vec![*i]).collect() };
            let kept: Vec<Vec<usize>> = groups.into_iter().filter(|g| keeps(g[0])).collect();
            let asked = t.prompt.is_some_and(|p| sift == Sift::All && (words.is_empty() || has(p)));
            if kept.is_empty() && !asked {
                continue;
            }
            let line = |kind, key: String, item: usize, steps, said| Listed {
                kind,
                key,
                turn: s.items[first].seq,
                said,
                item: item as u32,
                time_ms: s.items[item].time_ms,
                steps,
            };
            let prompt = t.prompt.map(|p| first_line(&s.items[p].text)).unwrap_or_default();
            out.push(line(ListedKind::Turn, format!("turn-{}", s.items[first].id), first, Vec::new(), prompt));
            for g in kept {
                let item = &s.items[g[0]];
                let calls = if item.role == Role::Tool { g.iter().map(|i| s.step(*i)).collect() } else { Vec::new() };
                let (kind, said) = match is_step(item) {
                    true => (ListedKind::Steps, String::new()),
                    false => (ListedKind::Said, first_line(&item.text)),
                };
                out.push(line(kind, item.id.clone(), g[0], calls, said));
            }
        }
        out
    }

    /// How many steps there are in all that is loaded.
    pub fn count_all(&self) -> StepCount {
        let s = self.0.lock().unwrap();
        count_steps(&s.items, &(0..s.items.len()).collect::<Vec<_>>())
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

    /// The call that is still open, which is what the session does now; between calls it thinks.
    pub fn doing(&self) -> Option<Item> {
        let s = self.0.lock().unwrap();
        // What comes meanwhile, a prompt or a message, ends no call.
        let own = |i: &&Item| i.parent.is_empty() && !i.within && !i.unnamed() && i.role != Role::System;
        s.items.iter().rev().find(own).filter(|i| i.role == Role::Tool && i.result.is_none()).cloned()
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

    /// What a question at the end of the conversation with no answer yet asks: the last tool call of the
    /// turn under way asks and has no result (phase PHS-20261214-rk9bm8 item 26). Empty when there is none.
    pub fn open_question(&self) -> Vec<Question> {
        let s = self.0.lock().unwrap();
        // What only a hook said yet of a call is none.
        let last = s.items.iter().rev().filter(|i| !i.unnamed()).take(30);
        let last = last.into_iter().find(|i| matches!(i.role, Role::Tool | Role::Turn | Role::Stopped));
        last.filter(|i| i.result.is_none()).map(|i| i.questions.clone()).unwrap_or_default()
    }

    /// The person's prompt of the last turn, if that was stopped: what to send again. None of a turn that began by itself, as
    /// when an agent was done, and none once something follows.
    pub fn stopped_prompt(&self) -> Option<String> {
        let s = self.0.lock().unwrap();
        let turn = s.turns.last()?;
        let prompt = &s.items[turn.prompt?];
        let ends: Vec<Role> =
            turn.body.iter().map(|i| s.items[*i].role).filter(|r| matches!(r, Role::Turn | Role::Stopped)).collect();
        (prompt.is_prompt() && ends == [Role::Stopped]).then(|| prompt.text.clone())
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
                let t = &s.turns[r.turn];
                let key = format!("from-{}", s.items[t.first()].id);
                let prompt = t.prompt.filter(|p| s.items[*p].is_prompt());
                TurnAt { row: i as u32, key, prompt: prompt.map(|p| s.items[p].text.clone()) }
            })
            .collect()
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
        let has = |i: usize| {
            let item = &s.items[i];
            let result = item.result.as_ref().map(|r| r.text.as_str());
            [Some(item.text.as_str()), result].into_iter().flatten().any(|t| t.to_lowercase().contains(&q))
        };
        let mut out = Vec::new();
        for t in &s.turns {
            let start = s.items[t.first()].seq;
            let mut look = |i: usize, turn_start: u64, hidden: bool| {
                if has(i) {
                    out.push(Found { seq: s.items[i].seq, index: i as u32, turn_start, hidden });
                }
            };
            t.prompt.iter().for_each(|i| look(*i, start, false));
            if s.stretches {
                for (folds, run) in stretches(&s.items, &t.body) {
                    let folded = folds && !s.is_run_open(run[0]);
                    let opens = s.items[run[0]].seq;
                    run.iter().for_each(|i| look(*i, opens, folded && s.items[*i].role != Role::System));
                }
                continue;
            }
            let folded = (t.foldable(&s.items) && !s.is_open(t)).then(|| t.folded(&s.items));
            t.body.iter().for_each(|i| look(*i, start, folded.as_ref().is_some_and(|kept| !kept.contains(i))));
        }
        out
    }

    /// The row that shows the item at `index`.
    pub fn row_of(&self, index: u32) -> Option<u32> {
        let s = self.0.lock().unwrap();
        s.rows.iter().position(|r| r.kind == RowKind::Shown && r.item == index as usize).map(|p| p as u32)
    }
}

/// The first line of what was said that says something, and no more of it than a line holds.
fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect()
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

    /// The prompt that goes again is that of the turn that was stopped, also when that did nothing and has no line of its own.
    #[test]
    fn what_is_sent_again_is_the_prompt_of_the_turn_that_was_stopped() {
        let v = ConversationView::new(false);
        let has = |items: Vec<Item>| {
            v.replace(items);
            v.stopped_prompt()
        };
        let one = || vec![item(1, Role::User), call(2, ToolKind::Shell), result(3, 2, false), item(4, Role::Turn)];
        let then = |more: Vec<Item>| [one(), more].concat();
        assert_eq!(has(one()), None, "it ended as it should");
        let refused = || vec![item(5, Role::User), item(6, Role::Stopped)];
        assert_eq!(has(then(refused())).as_deref(), Some("text 5"));
        assert_eq!(has(then([refused(), vec![item(7, Role::User)]].concat())), None, "another is under way");
        // What an agent's end began is nobody's prompt, though it stands under one.
        assert_eq!(has(then(vec![item(5, Role::Assistant), item(6, Role::Stopped)])), None);
        assert_eq!(has(then(vec![item(5, Role::Message), item(6, Role::Stopped)])), None);
        assert_eq!(has(Vec::new()), None);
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

    #[test]
    fn stretches_of_steps_fold_between_what_was_said() {
        use RowKind::*;
        let v = ConversationView::new(false);
        v.push(session());
        v.set_stretches(true);
        // the thinking and the notice are the stretch's; the notice stays in view, both replies do,
        // and the running turn's single step is no stretch; over each turn stands its line
        let folded = vec![
            (Header, 1, false, true),
            (Shown, 1, false, false),
            (Steps, 2, false, false),
            (Shown, 4, false, false),
            (Shown, 8, false, false),
            (Shown, 9, false, false),
            (Shown, 10, false, false),
            (Header, 11, false, true),
            (Shown, 11, false, false),
            (Shown, 12, true, false),
        ];
        assert_eq!(shape(&v), folded);
        let line = v.rows(2, 1).remove(0);
        assert_eq!((line.key.as_str(), line.turn_start), ("steps-2", 1));
        assert_eq!(line.steps, Some(StepCount { steps: 2, edits: 1, failed: 1, agents: 0 }));
        assert_eq!(v.set_open_all(true), 13);
        assert_eq!(v.set_open(2, false), 10);
        v.set_open_all(false);
        // what is found in a fold says what opens it, the words of a result in its call's row
        let found = v.find("result 6".into()).remove(0);
        assert_eq!((found.turn_start, found.hidden), (2, true));
        v.set_open(found.turn_start, true);
        assert_eq!(v.row_of(found.index), Some(6));
        // an opened stretch is a thread from its first row to its last
        let threads: Vec<_> = v.rows(1, 8).iter().map(|r| r.thread).collect();
        use Thread::*;
        assert_eq!(threads, vec![Out, Out, On, On, On, End, Out, Out]);
        // a question to the person is talk, and where an agent was started stands by itself between the steps
        v.replace(vec![
            item(20, Role::User),
            call(21, ToolKind::Ask),
            result(22, 21, false),
            call(23, ToolKind::Read),
            call(24, ToolKind::Agent),
            call(25, ToolKind::Read),
            call(26, ToolKind::Read),
        ]);
        assert_eq!(
            shape(&v),
            [
                (Header, 20, false, true),
                (Shown, 20, false, false),
                (Shown, 21, true, false),
                (Shown, 23, false, false),
                (Shown, 24, false, false),
                (Steps, 25, false, false)
            ]
        );
        assert_eq!(v.rows(0, 1)[0].steps, Some(v.count_steps(20)));
        assert_eq!(v.turn_rows(), [TurnAt { row: 0, key: "from-20".into(), prompt: Some("text 20".into()) }]);
        assert_eq!(v.count_steps(20), StepCount { steps: 4, edits: 0, failed: 0, agents: 1 });
        // one whose prompt is on an older page has none
        v.replace(vec![call(23, ToolKind::Read), item(24, Role::User), call(25, ToolKind::Read)]);
        let at: Vec<_> = v.turn_rows().into_iter().map(|t| (t.row, t.prompt.is_some())).collect();
        assert_eq!(at, [(0, false), (2, true)]);
        // nor has one that a message began, and what came within a turn is talk, no step
        let within = Item { within: true, ..item(3, Role::Message) };
        v.replace(vec![item(1, Role::Message), call(2, ToolKind::Read), within, call(4, ToolKind::Read)]);
        assert_eq!(v.turn_rows(), [TurnAt { row: 0, key: "from-1".into(), prompt: None }]);
        assert_eq!(shape(&v).iter().map(|r| r.1).collect::<Vec<_>>(), [1, 1, 2, 3, 4]);
    }

    /// What a subagent did is in the stretch it was asked in, and is no step or word of the session's own.
    #[test]
    fn a_subagent_s_items_fold_with_the_step_that_asked_for_them() {
        let of = |i: Item| Item { parent: "agent:x".into(), ..i };
        let v = ConversationView::new(false);
        v.set_stretches(true);
        v.push(vec![
            item(1, Role::User),
            call(2, ToolKind::Agent),
            of(item(3, Role::User)),
            of(call(4, ToolKind::Read)),
            of(item(5, Role::Assistant)),
            item(6, Role::Assistant),
        ]);
        let seqs = |v: &ConversationView| v.rows(0, 99).iter().map(|r| r.item.seq).collect::<Vec<_>>();
        assert_eq!(seqs(&v), [1, 1, 2, 6]);
        assert_eq!(v.count_steps(1).steps, 1);
        assert_eq!(
            v.listed(Sift::All, String::new()).iter().map(|l| l.key.as_str()).collect::<Vec<_>>(),
            ["turn-1", "call2", "6"]
        );
        v.set_open(2, true);
        assert_eq!(seqs(&v), [1, 1, 2, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn what_a_session_does_now_is_the_call_that_is_still_open() {
        let v = ConversationView::new(false);
        assert!(!v.has_steps());
        v.push(session());
        assert!(v.has_steps());
        assert_eq!(v.doing(), None);
        v.push(vec![call(14, ToolKind::Shell)]);
        assert_eq!(v.doing().unwrap().seq, 14);
        v.push(vec![Item { within: true, ..item(15, Role::Message) }]);
        assert_eq!(v.doing().unwrap().seq, 14);
        assert_eq!(v.count_steps(99).steps, 0);
    }

    /// A turn with like steps: two reads with a thought between, two edits of which one failed, and a question.
    fn working() -> Vec<Item> {
        use Role::*;
        vec![
            item(1, User),
            call(2, ToolKind::Read),
            result(3, 2, false),
            item(4, Thinking),
            call(5, ToolKind::Read),
            result(6, 5, false),
            item(7, Thinking),
            call(8, ToolKind::Edit),
            result(9, 8, false),
            call(10, ToolKind::Write),
            result(11, 10, true),
            call(12, ToolKind::Ask),
            result(13, 12, false),
            item(14, Assistant),
            item(20, User),
            call(21, ToolKind::Edit),
            result(22, 21, false),
            call(23, ToolKind::Write),
            result(24, 23, false),
            call(25, ToolKind::Shell),
        ]
    }

    #[test]
    fn like_steps_that_follow_each_other_are_one_line_and_a_failure_stands_alone() {
        use RowKind::*;
        let v = ConversationView::new(true);
        v.set_stretches(true);
        v.push(working());
        let of = |from, n| v.rows(from, n).iter().map(|r| (r.kind, r.item.seq, r.like.len())).collect::<Vec<_>>();
        assert_eq!(
            of(2, 6),
            [(Steps, 2, 0), (Like, 2, 2), (Shown, 7, 0), (Shown, 8, 0), (Shown, 10, 0), (Shown, 12, 0)]
        );
        assert_eq!(v.rows(3, 4).iter().map(|r| r.thread).collect::<Vec<_>>(), {
            use Thread::*;
            [On, On, On, End]
        });
        // opened, they are there with the thought between them, and are still one line over them
        v.set_like_open("call2".into(), true);
        assert_eq!(of(3, 4), [(Like, 2, 2), (Shown, 2, 0), (Shown, 4, 0), (Shown, 5, 0)]);
        v.set_like_open("call2".into(), false);
        // the one that still runs is like no other
        assert_eq!(of(11, 3), [(Steps, 21, 0), (Like, 21, 2), (Shown, 25, 0)]);
        // what is found opens all it is folded in
        v.set_open_all(false);
        let found = v.find("result 5".into()).remove(0);
        assert_eq!(v.row_of(found.index), None);
        v.reveal(found.index);
        assert_eq!(v.rows(v.row_of(found.index).unwrap(), 1)[0].item.seq, 5);
    }

    #[test]
    fn a_whole_conversation_is_listed_by_its_steps_and_searched() {
        use ListedKind::*;
        let v = ConversationView::new(false);
        v.push(working());
        let of = |sift, q: &str| {
            let l = v.listed(sift, q.into());
            l.iter().map(|l| (l.kind, l.steps.iter().map(|s| s.seq).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        assert_eq!(
            of(Sift::All, ""),
            [
                (Turn, vec![]),
                (Steps, vec![2, 5]),
                (Steps, vec![8]),
                (Steps, vec![10]),
                (Said, vec![12]),
                (Said, vec![]),
                (Turn, vec![]),
                (Steps, vec![21, 23]),
                (Steps, vec![25]),
            ]
        );
        assert_eq!(of(Sift::Failed, ""), [(Turn, vec![]), (Steps, vec![10])]);
        assert_eq!(
            of(Sift::Edits, ""),
            [(Turn, vec![]), (Steps, vec![8]), (Steps, vec![10]), (Turn, vec![]), (Steps, vec![21, 23])]
        );
        // by what came back too, each alone, and the prompt that has the words with nothing under it
        assert_eq!(of(Sift::All, "RESULT 23"), [(Turn, vec![]), (Steps, vec![23])]);
        assert_eq!(of(Sift::All, "text 20"), [(Turn, vec![])]);
        assert!(of(Sift::All, "nobody").is_empty());
        let l = v.listed(Sift::All, String::new());
        assert_eq!((l[0].said.as_str(), l[0].turn, l[6].turn, l[5].said.as_str()), ("text 1", 1, 20, "text 14"));
        assert_eq!(v.count_all(), StepCount { steps: 7, edits: 4, failed: 1, agents: 0 });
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
    fn an_edit_is_told_and_a_turn_works_a_second_at_least() {
        assert!(is_edit_tool(ToolKind::Write) && !is_edit_tool(ToolKind::Read));
        assert_eq!(worked_for(156_000), "2m 36s");
        assert_eq!(worked_for(0), "1s");
        assert_eq!(worked_for(3_840_000), "1h 4m");
    }
}
