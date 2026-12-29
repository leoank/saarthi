//! The rule for a turn's end over the arrivals of 107 turns ([[RUN-20261224-j8mwnp]]), read as the node reads
//! them: the transcript every 500 ms and at once after a Stop, the registry every 2 s, at ten phases of both.
//! `arrivals/` holds what the run recorded, kinds and times and no text; the lines, hooks and results are made
//! up again from those and go through the harness's own parsing.

use std::collections::{BTreeMap, HashSet};

use saarthi_harness::claude::Claude;
use saarthi_harness::fact::{Body, Mark, Status, Turn};
use saarthi_harness::turns::Turns;
use saarthi_harness::{Control, Harness, NoFiles, ParseState, Signal};
use serde_json::{Value, json};

const POLL: i64 = 500;
const REGISTRY: i64 = 2_000;

struct Line {
    t: i64,
    end: u64,
    main: bool,
    raw: String,
    /// Its id, when it is what a command printed.
    did: Option<String>,
    prompt: bool,
    item: bool,
}

fn load(path: &std::path::Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn ms(v: &Value) -> i64 {
    v["t"].as_i64().unwrap()
}

/// The lines as claude wrote them, as far as the parsing looks. The parents are not in the log; the run's
/// notes say what they were: a prompt taken back and the one after it follow the same line.
fn lines(all: &[Value]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let (mut parent, mut prompt_parent, mut answered) = (String::new(), String::new(), true);
    for d in all.iter().filter(|d| d["ev"] == "line") {
        let s = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        let uuid = format!("line-{}", out.len());
        let on = |k: &str| d[k] == true;
        let blocks: Vec<String> =
            d["blocks"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_string)).collect();
        let string = blocks == ["string"];
        let text =
            if on("marker") { "[Request interrupted by user]".into() } else { format!("{}{}", s("tag"), s("text")) };
        let content = if string {
            json!(text)
        } else {
            json!(
                blocks
                    .iter()
                    .map(|b| match b.as_str() {
                        "text" => json!({"type": "text", "text": text}),
                        "tool_result" => json!({"type": "tool_result", "tool_use_id": "t", "content": "x"}),
                        other => json!({"type": other}),
                    })
                    .collect::<Vec<_>>()
            )
        };
        let command = ["<command", "<local-command"].iter().any(|t| s("tag").starts_with(t));
        let prompt =
            on("main") && s("type") == "user" && string && !on("meta") && !on("summary") && !command && !on("marker");
        let item = on("main")
            && (prompt
                || s("type") == "assistant"
                || s("type") == "user" && (blocks.iter().any(|b| b == "tool_result") || on("marker")));
        if prompt && answered {
            prompt_parent.clone_from(&parent);
        }
        let raw = json!({
            "type": s("type"), "subtype": s("sub"), "uuid": uuid, "isMeta": on("meta"), "isSidechain": on("side"),
            "isApiErrorMessage": on("error"), "isCompactSummary": on("summary"), "durationMs": d["ms"],
            "parentUuid": if prompt { &prompt_parent } else { &parent },
            "message": {"id": d["mid"], "stop_reason": d["stop"], "content": content},
        });
        let did = s("tag").starts_with("<local-command-std").then(|| uuid.clone());
        if on("main") {
            parent = uuid;
            answered = !prompt && (item || answered);
        }
        out.push(Line {
            t: ms(d),
            end: d["end"].as_u64().unwrap(),
            main: on("main"),
            raw: raw.to_string(),
            did,
            prompt,
            item,
        });
    }
    out
}

struct Reader {
    turns: Turns,
    state: ParseState,
    at: u64,
    next: usize,
    /// Each end as it was said, with how far the transcript had been read.
    ends: Vec<(Turn, u64)>,
}

impl Reader {
    fn see(&mut self, bodies: impl IntoIterator<Item = Body>, now: i64) {
        for b in bodies {
            let said = self.turns.see(&b, now, now);
            self.took(said);
        }
    }

    /// The same of a line's facts.
    fn line(&mut self, bodies: impl IntoIterator<Item = Body>, now: i64) {
        for b in bodies {
            if let Body::Mark(m) = b {
                let said = self.turns.read(&m, now, now);
                self.took(said);
            }
        }
    }

    fn took(&mut self, said: Vec<Turn>) {
        self.ends.extend(said.into_iter().filter(|t| t.ended.is_some()).map(|t| (t, self.at)));
    }

    fn wait(&mut self, until: i64) {
        while let Some(due) = self.turns.due().filter(|d| *d <= until) {
            let said = self.turns.tick(due);
            self.took(said);
        }
    }

    /// Reads the lines written by `t` or, for a wake, those within `size`.
    fn read(&mut self, lines: &[Line], until: impl Fn(&Line) -> bool, now: i64) {
        while let Some(l) = lines.get(self.next).filter(|l| until(l)) {
            self.next += 1;
            let facts = Claude
                .records()
                .unwrap()
                .read(&l.raw, l.main)
                .map(|r| Claude.records().unwrap().facts(&r, &mut self.state));
            // What a prompt's own line ends, it ends before the line.
            let (before, after) = facts
                .into_iter()
                .flatten()
                .map(|f| f.body)
                .partition::<Vec<_>, _>(|b| matches!(b, Body::Mark(Mark::Prompt { .. })));
            self.line(before, now);
            if l.main {
                self.at = l.end;
            }
            self.line(after, now);
        }
    }
}

fn replay(all: &[Value], lines: &[Line], spawned: bool, phase: i64) -> Vec<(Turn, u64)> {
    let start = ms(&all[0]) - 10 * REGISTRY;
    let mut r = Reader {
        turns: Turns::new(spawned.then_some(0)),
        state: ParseState::default(),
        at: 0,
        next: 0,
        ends: Vec::new(),
    };
    let mut driver = Claude.driver(&Default::default());
    // Everything that wakes the node, in its order: a poll of the transcript or of the registry, a hook, a result.
    let last = ms(all.last().unwrap()) + 10_000;
    let mut wakes: Vec<(i64, u8, Option<&Value>)> =
        (0..).map(|i| start + phase + i * POLL).take_while(|t| *t < last).map(|t| (t, 1, None)).collect();
    wakes.extend((0..).map(|i| start + 4 * phase + i * REGISTRY).take_while(|t| *t < last).map(|t| (t, 2, None)));
    wakes.extend(all.iter().filter(|d| d["ev"] == "hook" || d["ev"] == "result").map(|d| (ms(d), 0, Some(d))));
    wakes.sort_by_key(|w| (w.0, w.1));
    let mut prompts = 0;
    for (t, what, d) in wakes {
        r.wait(t);
        match (what, d) {
            (1, _) => r.read(lines, |l| l.t <= t, t),
            (2, _) => {
                let now = all.iter().rfind(|d| d["ev"] == "status" && ms(d) <= t).map(|d| match d["status"].as_str() {
                    Some("idle") => Status::Idle,
                    Some("busy") => Status::Busy,
                    _ => Status::Unknown,
                });
                r.see(now.map(Body::Status), t);
            }
            (_, Some(d)) if d["ev"] == "hook" => {
                let size = d["size"].as_u64().unwrap_or(0);
                prompts += u64::from(d["name"] == "UserPromptSubmit");
                let body = json!({"hook_event_name": d["name"], "session_id": "s", "prompt_id": format!("p{prompts}"),
                    "last_assistant_message": d["reply"]});
                let e = Claude.observer().unwrap().hook(&body, &NoFiles).unwrap();
                r.see(e.facts.into_iter().map(|f| f.body), t);
                if e.read_now || e.ended {
                    r.read(lines, |l| l.end <= size || !l.main, t);
                }
                if e.ended {
                    r.see([Body::Mark(Mark::Gone)], t);
                }
            }
            (_, Some(d)) => {
                let size = d["size"].as_u64().unwrap_or(0);
                r.read(lines, |l| l.end <= size || !l.main, t);
                let msg = json!({"type": "result", "subtype": d["sub"], "is_error": d["error"], "result": d["reply"]});
                if d["sub"] == "error_during_execution" {
                    // Each of these the recorder had interrupted, as the node would.
                    driver.encode(Control::Interrupt).unwrap();
                }
                let said = driver.decode(&msg.to_string());
                r.see(said.into_iter().filter_map(|s| if let Signal::Fact(f) = s { Some(f.body) } else { None }), t);
            }
            _ => {}
        }
    }
    r.wait(i64::MAX - 10_000);
    r.ends
}

#[test]
fn each_recorded_turn_ends_once_and_after_its_last_item() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/arrivals");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let (mut turns, mut how, mut wrong) = (0, BTreeMap::<String, u32>::new(), Vec::new());
    for path in files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let all = load(&path);
        let lines = lines(&all);
        let main: Vec<&Line> = lines.iter().filter(|l| l.main).collect();
        let starts: Vec<usize> = (0..main.len()).filter(|i| main[*i].prompt).collect();
        turns += starts.len();
        for phase in (0..POLL).step_by(POLL as usize / 10) {
            let ends = replay(&all, &lines, name.starts_with("spawned"), phase);
            // A command that asked the model nothing is over when it printed something, and named by that line.
            let dids: Vec<_> = lines.iter().filter_map(|l| l.did.as_ref()).collect();
            let (did, ends): (Vec<_>, Vec<_>) = ends.into_iter().partition(|(t, _)| dids.contains(&&t.id));
            if !name.starts_with("spawned") && did.len() != dids.len() {
                wrong.push(format!("{name} phase {phase}: {} of {} commands ended", did.len(), dids.len()));
            }
            let mut placed = 0;
            for (n, i) in starts.iter().enumerate() {
                let until = starts.get(n + 1).copied().unwrap_or(main.len());
                let last = main[*i..until].iter().rfind(|l| l.item).unwrap().end;
                let next = starts.get(n + 1).map_or(u64::MAX, |i| main[*i].end);
                // A guess said again for certain is one end.
                let mine: Vec<_> = ends.iter().filter(|(_, at)| main[*i].end <= *at && *at < next).collect();
                let ids: HashSet<_> = mine.iter().map(|(t, _)| t.id.as_str()).collect();
                placed += mine.len();
                if ids.len() == 1 && mine[0].1 >= last {
                    let e = mine.last().unwrap().0.ended.as_ref().unwrap();
                    let kind = name.split('-').next().unwrap();
                    let guess = if e.maybe_early { ", a guess" } else { "" };
                    *how.entry(format!("{kind}: {:?}{guess}", e.reason)).or_default() += 1;
                } else {
                    wrong.push(format!("{name} turn {n} phase {phase}: {mine:?}, last item at {last}"));
                }
            }
            if placed != ends.len() {
                wrong.push(format!("{name} phase {phase}: {} ends belong to no turn", ends.len() - placed));
            }
        }
    }
    assert_eq!((turns, wrong.as_slice()), (107, [].as_slice()), "{}", wrong.join("\n"));
    let how: Vec<String> = how.iter().map(|(k, n)| format!("{k} {}", n / 10)).collect();
    let as_counted = [
        "hand: Done 31",
        "hand: Error 1",
        "hand: Interrupted 9",
        "spawned: Done 27",
        "spawned: Error 1",
        "spawned: Interrupted 7",
        "wrapped: Done 25",
        "wrapped: Error 1",
        "wrapped: Interrupted 5",
    ];
    assert_eq!(how, as_counted);
}
