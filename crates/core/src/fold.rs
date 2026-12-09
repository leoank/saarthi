//! EXPERIMENT EXP-20261209-gmkec8 (spike, not yet the app's): the app's conversation rows
//! built in the core. A port of `entries`, `turns` and `folded` and the row list the app's
//! `Conversation` builds from them (`android/agents/.../Session.kt`), with the row keys and
//! the prompt map, in the two shapes the experiment compares: [`fold_rows`], a function of
//! the whole list, and [`FoldView`], a view that keeps the items and is asked for a range of
//! rows. [`spike_synthetic`] makes a reproducible session to time them on.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::conversation::{Item, Role};

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum RowKind {
    /// An item, with a tool call's result attached.
    Shown,
    /// The header a foldable turn folds under.
    Header,
}

/// One row of the conversation, by the place of its items in the list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Row {
    pub kind: RowKind,
    /// The item shown, or for a header the turn's first item.
    pub index: u32,
    /// A tool call's result.
    pub result: Option<u32>,
    pub turn_start: u64,
    /// For a header: whether its turn is open.
    pub open: bool,
    /// The app's list key: `<seq>-<n>` for an item, `turn-<start>` for a header.
    pub key: String,
    /// For a header: whether the turn finished, and what it holds.
    pub finished: bool,
    pub tools: u32,
    pub replies: u32,
}

/// A row with its items, as [`FoldView::rows`] hands them over.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ViewRow {
    pub row: Row,
    pub item: Item,
    pub result: Option<Item>,
}

/// A prompt of the person's, by its row: the minimap at the edge.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PromptAt {
    pub row: u32,
    pub text: String,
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

fn entries(items: &[Item]) -> Vec<Entry> {
    let mut out = Vec::with_capacity(items.len());
    let mut i = 0;
    while i < items.len() {
        if items[i].role == Role::Tool {
            // The result follows its call, at most a notice or two in between.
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
    fn start(&self, items: &[Item]) -> u64 {
        items[self.prompt.unwrap_or_else(|| self.body[0]).item].seq
    }

    fn count(&self, items: &[Item], role: Role) -> u32 {
        self.body.iter().filter(|e| items[e.item].role == role).count() as u32
    }

    /// Worth folding: a tool call, thinking, or more than one reply.
    fn foldable(&self, items: &[Item]) -> bool {
        self.body.iter().any(|e| matches!(items[e.item].role, Role::Tool | Role::Thinking)) || self.count(items, Role::Assistant) > 1
    }

    /// A folded turn keeps its last reply, its turn line, its notices and a compaction's
    /// summary in view.
    fn folded(&self, items: &[Item]) -> Vec<Entry> {
        let reply = self.body.iter().rposition(|e| items[e.item].role == Role::Assistant);
        self.body
            .iter()
            .enumerate()
            .filter(|(i, e)| Some(*i) == reply || matches!(items[e.item].role, Role::Turn | Role::System | Role::Daemon | Role::Compaction))
            .map(|(_, e)| *e)
            .collect()
    }
}

/// The rows the app shows, with each foldable turn open as `open` says (a turn the person
/// opened or closed) and otherwise while it runs, or always with `open_all`.
fn build(items: &[Item], open: &HashMap<u64, bool>, open_all: bool) -> (Vec<Row>, Vec<PromptAt>) {
    let mut rows = Vec::new();
    let mut seen: HashMap<u64, u32> = HashMap::new();
    let mut shown = |rows: &mut Vec<Row>, e: Entry, start: u64| {
        let seq = items[e.item].seq;
        let n = seen.entry(seq).or_insert(0);
        *n += 1;
        rows.push(Row {
            kind: RowKind::Shown,
            index: e.item as u32,
            result: e.result.map(|r| r as u32),
            turn_start: start,
            open: false,
            key: format!("{seq}-{n}"),
            finished: false,
            tools: 0,
            replies: 0,
        });
    };
    for t in turns(items, entries(items)) {
        let start = t.start(items);
        if let Some(p) = t.prompt {
            shown(&mut rows, p, start);
        }
        if !t.foldable(items) {
            for e in &t.body {
                shown(&mut rows, *e, start);
            }
            continue;
        }
        let is_open = open.get(&start).copied().unwrap_or(!t.finished || open_all);
        rows.push(Row {
            kind: RowKind::Header,
            index: t.prompt.unwrap_or_else(|| t.body[0]).item as u32,
            result: None,
            turn_start: start,
            open: is_open,
            key: format!("turn-{start}"),
            finished: t.finished,
            tools: t.count(items, Role::Tool),
            replies: t.count(items, Role::Assistant),
        });
        for e in if is_open { t.body.clone() } else { t.folded(items) } {
            shown(&mut rows, e, start);
        }
    }
    let prompts = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RowKind::Shown && items[r.index as usize].role == Role::User)
        .map(|(i, r)| PromptAt { row: i as u32, text: items[r.index as usize].text.clone() })
        .collect();
    (rows, prompts)
}

fn overrides(opened: Vec<u64>, closed: Vec<u64>) -> HashMap<u64, bool> {
    opened.into_iter().map(|s| (s, true)).chain(closed.into_iter().map(|s| (s, false))).collect()
}

/// Shape (a): the rows of the whole list, recomputed by the app on each change.
#[uniffi::export]
pub fn fold_rows(items: Vec<Item>, opened: Vec<u64>, closed: Vec<u64>, open_all: bool) -> Vec<Row> {
    build(&items, &overrides(opened, closed), open_all).0
}

struct View {
    items: Vec<Item>,
    open: HashMap<u64, bool>,
    open_all: bool,
    rows: Vec<Row>,
    prompts: Vec<PromptAt>,
}

impl View {
    fn rebuild(&mut self) {
        (self.rows, self.prompts) = build(&self.items, &self.open, self.open_all);
    }
}

/// Shape (b): the core keeps the items; the app pushes what arrives and asks for the rows on
/// screen.
#[derive(uniffi::Object)]
pub struct FoldView(Mutex<View>);

#[uniffi::export]
impl FoldView {
    #[uniffi::constructor]
    pub fn new(open_all: bool) -> Self {
        Self(Mutex::new(View { items: Vec::new(), open: HashMap::new(), open_all, rows: Vec::new(), prompts: Vec::new() }))
    }

    /// Items that arrived. In the app these would come from the session's stream inside the
    /// core and never cross; here they cross, which the run times too.
    pub fn push(&self, items: Vec<Item>) -> u32 {
        let mut v = self.0.lock().unwrap();
        v.items.extend(items);
        v.rebuild();
        v.rows.len() as u32
    }

    pub fn len(&self) -> u32 {
        self.0.lock().unwrap().rows.len() as u32
    }

    pub fn rows(&self, from: u32, count: u32) -> Vec<ViewRow> {
        let v = self.0.lock().unwrap();
        let from = (from as usize).min(v.rows.len());
        let to = (from + count as usize).min(v.rows.len());
        v.rows[from..to]
            .iter()
            .map(|r| ViewRow {
                row: r.clone(),
                item: v.items[r.index as usize].clone(),
                result: r.result.map(|i| v.items[i as usize].clone()),
            })
            .collect()
    }

    pub fn prompts(&self) -> Vec<PromptAt> {
        self.0.lock().unwrap().prompts.clone()
    }

    /// Opens or closes a turn, as a tap on its header does.
    pub fn set_open(&self, turn_start: u64, open: bool) -> u32 {
        let mut v = self.0.lock().unwrap();
        v.open.insert(turn_start, open);
        v.rebuild();
        v.rows.len() as u32
    }
}

/// A made-up session of about `count` items, the same for the same `seed`: turns of a
/// prompt, some thinking, tool calls with their results (some with diffs), now and then a
/// notice, replies and a turn line, with texts of the sizes the core keeps.
#[uniffi::export]
pub fn spike_synthetic(count: u32, seed: u64) -> Vec<Item> {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut next = |n: u64| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) % n.max(1)
    };
    const WORDS: &[&str] = &["the", "hub", "node", "session", "turn", "fold", "item", "core", "app", "file", "test", "change", "run", "error", "list"];
    let text = |next: &mut dyn FnMut(u64) -> u64, lo: u64, hi: u64| {
        let n = lo + next(hi - lo);
        let mut s = String::with_capacity(n as usize + 8);
        while (s.len() as u64) < n {
            s.push_str(WORDS[next(WORDS.len() as u64) as usize]);
            s.push(if next(12) == 0 { '\n' } else { ' ' });
        }
        s
    };
    let mut items = Vec::with_capacity(count as usize + 32);
    let mut seq = 1000u64;
    let mut time_ms = 1_800_000_000_000i64;
    let mut push = |items: &mut Vec<Item>, seq: u64, role: Role, tool: &str, text: String, detail: Option<String>, diff: Option<String>| {
        time_ms += 1500;
        items.push(Item { seq, time_ms, role, tool: tool.into(), text, detail, diff, error: false });
    };
    while (items.len() as u32) < count {
        seq += 1;
        push(&mut items, seq, Role::User, "", text(&mut next, 40, 400), None, None);
        if next(3) == 0 {
            seq += 1;
            push(&mut items, seq, Role::Thinking, "", text(&mut next, 200, 2000), None, None);
        }
        for _ in 0..next(13) {
            seq += 1;
            // Now and then a reply and a tool call come on one transcript line.
            if next(4) == 0 {
                push(&mut items, seq, Role::Assistant, "", text(&mut next, 60, 400), None, None);
            }
            let tool = ["Bash", "Read", "Edit", "Grep", "Write"][next(5) as usize];
            let detail = (next(3) == 0).then(|| text(&mut next, 200, 4000));
            push(&mut items, seq, Role::Tool, tool, text(&mut next, 30, 200), detail, None);
            if next(10) == 0 {
                seq += 1;
                push(&mut items, seq, Role::System, "", text(&mut next, 20, 120), None, None);
            }
            seq += 1;
            let diff = (tool == "Edit" || next(8) == 0).then(|| text(&mut next, 400, 12000));
            push(&mut items, seq, Role::ToolResult, "", text(&mut next, 40, 4000), None, diff);
        }
        for _ in 0..1 + next(2) {
            seq += 1;
            push(&mut items, seq, Role::Assistant, "", text(&mut next, 100, 1500), None, None);
        }
        seq += 1;
        push(&mut items, seq, Role::Turn, "", "14 s · 3.2k in · 410 out · $0.01".into(), None, None);
        if next(40) == 0 {
            seq += 1;
            push(&mut items, seq, Role::Compaction, "", text(&mut next, 1000, 4000), None, None);
        }
    }
    items.truncate(count as usize);
    items
}

/// The items of a recording file (the demo's format), read by the core: a long recording
/// held as a Java string runs the run's process out of memory.
#[uniffi::export]
pub fn spike_recording_items(path: String) -> Result<Vec<Item>, crate::CoreError> {
    let text = std::fs::read_to_string(&path).map_err(|e| crate::CoreError::Hub { reason: format!("{path}: {e}") })?;
    Ok(crate::demo(text, 1_800_000_000_000)?.items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(seq: u64, role: Role) -> Item {
        Item { seq, time_ms: 0, role, tool: String::new(), text: format!("{seq}"), detail: None, diff: None, error: false }
    }

    #[test]
    fn a_finished_turn_folds_to_its_last_reply_and_the_running_one_stays_open() {
        use Role::*;
        let items = vec![
            item(1, User),
            item(2, Thinking),
            item(3, Tool),
            item(4, System),
            item(5, ToolResult),
            item(6, Assistant),
            item(7, Assistant),
            item(8, Turn),
            item(9, User),
            item(10, Tool),
            item(11, ToolResult),
        ];
        let rows = fold_rows(items.clone(), vec![], vec![], false);
        let shape: Vec<(RowKind, u32, Option<u32>, bool)> = rows.iter().map(|r| (r.kind, r.index, r.result, r.open)).collect();
        assert_eq!(
            shape,
            vec![
                (RowKind::Shown, 0, None, false),
                (RowKind::Header, 0, None, false),
                (RowKind::Shown, 3, None, false), // the notice between a call and its result
                (RowKind::Shown, 6, None, false), // the last reply
                (RowKind::Shown, 7, None, false), // the turn line
                (RowKind::Shown, 8, None, false),
                (RowKind::Header, 8, None, true), // running: open
                (RowKind::Shown, 9, Some(10), false),
            ]
        );
        // opened by the person, the first turn shows everything
        let open = fold_rows(items.clone(), vec![1], vec![], false);
        assert_eq!(open.len(), rows.len() + 3);
        // the view says the same, and keeps prompts by row
        let v = FoldView::new(false);
        v.push(items[..5].to_vec());
        assert_eq!(v.push(items[5..].to_vec()), rows.len() as u32);
        assert_eq!(v.rows(0, 100).into_iter().map(|r| r.row).collect::<Vec<_>>(), rows);
        assert_eq!(v.prompts().iter().map(|p| p.row).collect::<Vec<_>>(), vec![0, 5]);
        assert_eq!(rows[5].key, "9-1");
        assert_eq!(rows[6].key, "turn-9");
        // a prompt with nothing after it yet (the run found the port taking body[0] eagerly)
        let waiting = fold_rows(vec![item(1, User), item(2, Assistant), item(3, User)], vec![], vec![], false);
        assert_eq!(waiting.iter().map(|r| r.index).collect::<Vec<_>>(), vec![0, 1, 2]);
    }

    #[test]
    fn the_synthetic_session_is_the_same_for_a_seed_and_has_the_size_asked() {
        let a = spike_synthetic(5000, 7);
        assert_eq!(a.len(), 5000);
        assert_eq!(a, spike_synthetic(5000, 7));
        assert!(a.iter().any(|i| i.role == Role::Compaction));
    }
}
