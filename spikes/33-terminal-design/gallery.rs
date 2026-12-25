//! Draws the TUI's real screens with invented sessions and writes their cells as JSON, for `page.py`. It is put into a
//! copy of the CLI as `view/gallery.rs` by `gallery.sh`, never into the CLI itself: the same file draws the TUI as it
//! was, the one that is built and the other answer, as `view::draw` takes the same in all three. Lines that end in
//! `// NEW` are left out of the copy that has no themes.

use super::draw;
use crate::tui::state::{Key, State, Tab};
use crate::tui::theme; // NEW
use saarthi_core::{Agent, AgentState, Item, Message, Role, Sender, ToolKind, ToolResult};
use saarthi_proto::control::v1::{ClaudeToken, Node, PendingOnNode, update};
use saarthi_proto::event::v1::{BackgroundTask, PendingKind, PendingRequest, Session, SessionStatus};

const M: i64 = 60_000;
const H: i64 = 60 * M;
const D: i64 = 24 * H;

fn now() -> i64 {
    // The wheel stands the same in every picture.
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    t - t % 2000
}

struct Sess(&'static str, &'static str, &'static str, &'static str, bool, i64, &'static str, &'static str);

fn sessions(now: i64) -> Vec<Session> {
    [
        Sess("h", "s1", "Retry uploads after a restart", "parcel:retry-queue", true, 42 * M, "parcel",
             "The queue is on disk now; two callers still hold the old one."),
        Sess("l", "s2", "Colour ramps for the tide map", "tidemap:main", false, 65 * M, "tidemap",
             "Both ramps are in the preview. The second reads better at night."),
        Sess("k", "s3", "Nightly import of the gauges", "gauges:main", true, 3 * H, "tidemap",
             "Importing 2024. 11 of 14 stations are in."),
        Sess("h", "s4", "Move the parser off regex", "parcel:parser", false, 26 * H, "parcel",
             "Done: 212 tests pass, and the parser is a third of its size."),
        Sess("k", "s5", "What a sensor sends when its clock is wrong", "gauges:clock", false, 2 * H, "",
             "It sends 1970 until the first sync, so the import has to hold those rows back."),
        Sess("l", "s6", "Letters to the harbour office", "letters:main", false, 5 * D, "",
             "I shortened the second paragraph and left the date for you."),
    ]
    .into_iter()
    .map(|Sess(node, id, title, place, busy, age, project, reply)| {
        let (repo, branch) = place.split_once(':').unwrap();
        Session {
            id: id.into(),
            node_id: node.into(),
            title: title.into(),
            cwd: format!("/home/maya/work/{repo}"),
            git_branch: branch.into(),
            started_ms: now - age,
            status: if busy { SessionStatus::Busy } else { SessionStatus::Idle }.into(),
            launch: saarthi_proto::event::v1::Launch::Wrapper.into(),
            claude_token: "work".into(),
            permission_mode: "acceptEdits".into(),
            last_reply: reply.into(),
            caps: Some(saarthi_proto::event::v2::Caps { models: true, interrupt: true, dialogs: true, ..Default::default() }),
            labels: (!project.is_empty()).then(|| ("project".to_string(), project.to_string())).into_iter().collect(),
            ..Default::default()
        }
    })
    .collect()
}

fn home(now: i64) -> State {
    let mut s = State::new("http://saarthi-hub:7700");
    let node = |id: &str, name: &str, on: bool| Node {
        id: id.into(),
        name: name.into(),
        connected: on,
        last_seen_ms: now - 9 * H,
        spawn_roots: vec!["/home/maya/work".into()],
        default_claude_token: "work".into(),
        ..Default::default()
    };
    let account = |name: &str, five, seven, days: i64| ClaudeToken {
        name: name.into(),
        usage_ms: now - 2 * M,
        five_hour_pct: Some(five),
        seven_day_pct: Some(seven),
        five_hour_resets_s: Some((now + 134 * M) / 1000),
        seven_day_resets_s: Some((now + 3 * D) / 1000),
        expires_ms: now + days * D + H,
        ..Default::default()
    };
    s.load(
        vec![node("h", "heron", true), node("l", "laptop", true), node("k", "kestrel", true), node("o", "otter", false)],
        sessions(now),
        vec![],
        vec![account("work", 31.0, 58.0, 212), account("lab", 92.0, 71.0, 19)],
    );
    for (node, session, id, kind, tool, input, ago) in [
        ("h", "s1", "p1", PendingKind::Permission, "Bash", r#"{"command":"cargo test --workspace"}"#, 2 * M),
        ("l", "s2", "p2", PendingKind::Question, "AskUserQuestion",
         r#"{"questions":[{"question":"Which ramp should the map start with?","header":"Ramp","multiSelect":false,"options":[{"label":"Slate to rust","description":"calm, and the shallows stand out"},{"label":"Blue to white","description":"what charts use"}]}]}"#, 9 * M),
    ] {
        s.apply(update::Body::Pending(PendingOnNode {
            node_id: node.into(),
            request: Some(PendingRequest {
                id: id.into(),
                session_id: session.into(),
                kind: kind.into(),
                tool_name: tool.into(),
                tool_input_json: input.into(),
                created_ms: now - ago,
            }),
        }));
    }
    let run = s.sessions.values_mut().find(|x| x.id == "s3").unwrap();
    run.background_tasks = vec![BackgroundTask {
        id: "b1".into(),
        status: "running".into(),
        command: "just import --from 2024".into(),
        description: "Import the gauges".into(),
        started_ms: now - 31 * M,
        ..Default::default()
    }];
    run.agents = vec![Default::default(); 1];
    s
}

fn item(now: i64, seq: u64, role: Role, text: &str) -> Item {
    Item {
        id: seq.to_string(),
        seq,
        time_ms: now - 5 * M + seq as i64 * 4000,
        role,
        text: text.into(),
        ..Default::default()
    }
}

fn call(now: i64, seq: u64, kind: ToolKind, tool: &str, text: &str, result: Option<ToolResult>) -> Item {
    Item { kind, tool: tool.into(), result, ..item(now, seq, Role::Tool, text) }
}

fn said(text: &str) -> Option<ToolResult> {
    Some(ToolResult { text: text.into(), ..Default::default() })
}

/// The conversation of the first session: a turn that is over, then one with its steps, its agents and an edit.
fn talk(now: i64) -> std::sync::Arc<saarthi_core::opened::OpenedSession> {
    let o = saarthi_core::opened::OpenedSession::new("h".into(), "s1".into(), true, None);
    let edit = "=== src/queue.rs\n@@ -41,4 +41,6 @@\n     fn push(&mut self, part: Part) {\n-        self.parts.push(part);\n+        self.log.append(&part)?;\n+        self.log.sync()?;\n+        self.parts.push(part);\n     }";
    let long = item(now, 1, Role::User, "Uploads are lost when the machine restarts. Find out why.");
    o.view().push(vec![
        Item { time_ms: now - 40 * M, ..long },
        Item { time_ms: now - 39 * M, ..call(now, 2, ToolKind::Read, "Read", "src/queue.rs", said("ok")) },
        Item { time_ms: now - 38 * M, ..call(now, 3, ToolKind::Search, "Grep", "push(", said("ok")) },
        Item { time_ms: now - 37 * M, ..item(now, 4, Role::Assistant, "The queue is only in memory: `push` keeps a part in a list, and nothing writes that list down.") },
        Item { time_ms: now - 37 * M, ..item(now, 5, Role::Turn, "2 min 58 s · $0.21") },
        item(now, 6, Role::User, "Keep it on disk, then. The old file format has to go on working."),
        item(now, 7, Role::Assistant, "Three things to do:\n\n- **write** each part down before it is taken as sent\n- read the file again at the start\n- take the old format as it is"),
        Item { id: "t1".into(), ..call(now, 8, ToolKind::Agent, "Agent", "Who calls push", None) },
        Item { id: "t2".into(), ..call(now, 9, ToolKind::Agent, "Agent", "What old files look like", None) },
        call(now, 10, ToolKind::Read, "Read", "/home/maya/work/parcel/src/queue.rs", said("mod log;\n\npub struct Queue {\n    parts: Vec<Part>,\n    log: Log,\n}")),
        call(now, 11, ToolKind::Edit, "Edit", "/home/maya/work/parcel/src/queue.rs", Some(ToolResult { text: "ok".into(), diff: Some(edit.into()), ..Default::default() })),
        call(now, 12, ToolKind::Shell, "Bash", "cargo test queue", Some(ToolResult { text: "test queue::keeps_its_parts ... ok\ntest queue::reads_the_old_file ... FAILED\n\nfailures:\n    queue::reads_the_old_file\n\ntest result: FAILED. 11 passed; 1 failed".into(), error: true, ..Default::default() })),
        Item { message: Some(Message { from: Sender::Agent, agent: "a1".into(), report: true }), within: true,
               ..item(now, 13, Role::Message, "Seven callers, all in `src/send.rs` but one.\n\nThe last is in a signal handler: it must not block.") },
        item(now, 14, Role::Assistant, "One test fails: the old files have no length before each part. I read them with the old rule when the first byte is not `0x02`."),
        call(now, 15, ToolKind::Write, "Write", "/home/maya/work/parcel/src/old.rs", Some(ToolResult { text: "ok".into(), diff: Some("=== src/old.rs\n@@ -0,0 +1,3 @@\n+pub fn read(bytes: &[u8]) -> Vec<Part> {\n+    bytes.split(|b| *b == 0).map(Part::from).collect()\n+}".into()), ..Default::default() })),
    ]);
    o
}

fn open(now: i64, waiting: bool) -> (State, std::sync::Arc<saarthi_core::opened::OpenedSession>) {
    let (mut s, o) = (home(now), talk(now));
    if !waiting {
        s.pending.clear();
    }
    s.open("h", "s1", o.view().len() as usize);
    let sc = s.screen.as_mut().unwrap();
    sc.model = Some(("Opus 5.5".into(), "high".into()));
    sc.context = Some((62_000, 200_000));
    sc.cost = 1.84;
    if !waiting {
        sc.draft = "And say in the guide what happens to the old files".into();
    }
    let agent = |id: &str, name: &str, call: &str, state, from: i64| Agent {
        id: id.into(),
        name: name.into(),
        call: call.into(),
        state,
        kind: "Explore".into(),
        model: "claude-haiku-5-5".into(),
        started_ms: now - from,
        since_ms: now - from / 2,
        steps: 18,
        tokens: 61_000,
        ..Default::default()
    };
    s.heard_of(vec![
        agent("a1", "Who calls push", "t1", AgentState::Done, 4 * M),
        Agent { doing: "reads fixtures/2023.parcel".into(), ..agent("a2", "What old files look like", "t2", AgentState::Working, 4 * M) },
    ]);
    s.sessions.values_mut().find(|x| x.id == "s1").unwrap().background_tasks =
        vec![BackgroundTask { id: "b".into(), status: "running".into(), command: "cargo watch -x 'test queue'".into(), description: "Test the queue at each change".into(), started_ms: now - 3 * M, ..Default::default() }];
    (s, o)
}

fn history(now: i64) -> State {
    let mut s = home(now);
    s.key(Key::Char('2'));
    let base = saarthi_core::session_info(sessions(now).remove(0));
    let page = [
        ("h", "Retry uploads after a restart", "parcel", "retry-queue", 42 * M, None, "parcel", 1.84),
        ("l", "Colour ramps for the tide map", "tidemap", "main", 65 * M, None, "tidemap", 0.62),
        ("k", "Is the harbour clock an hour off?", "gauges", "main", 5 * H, Some(12 * M), "", 0.08),
        ("h", "Move the parser off regex", "parcel", "parser", 26 * H, Some(3 * H), "parcel", 6.4),
        ("h", "A test for the empty parcel", "parcel", "main", 28 * H, Some(9 * M), "parcel", 0.11),
        ("l", "Read the survey and list what is missing", "letters", "main", 30 * H, Some(24 * M), "", 0.35),
        ("k", "Hold back rows from before the first sync", "gauges", "clock", 52 * H, Some(2 * H), "tidemap", 2.2),
        ("l", "Letters to the harbour office", "letters", "main", 54 * H, Some(40 * M), "", 0.47),
    ];
    let items = page.iter().enumerate().map(|(k, (node, title, repo, branch, ago, ran, project, cost))| {
        let mut x = base.clone();
        x.id = format!("h{k}");
        x.node_id = node.to_string();
        x.title = title.to_string();
        x.cwd = format!("/home/maya/work/{repo}");
        x.git_branch = branch.to_string();
        x.started_ms = now - ago;
        x.ended_ms = ran.map(|r: i64| now - ago + r);
        x.busy = k == 0;
        x.labels = (!project.is_empty()).then(|| ("project".to_string(), project.to_string())).into_iter().collect();
        saarthi_core::HistoryItem { session: x, title: title.to_string(), input_tokens: 0, output_tokens: 0, cost_usd: *cost, messages: 0 }
    });
    s.history_page(items.collect(), false);
    s.key(Key::Down);
    s.key(Key::Down);
    s
}

fn stats(now: i64) -> State {
    let mut s = home(now);
    s.key(Key::Char('5'));
    let split = |key: &str, output: u64| saarthi_core::StatsSplitInfo { key: key.into(), messages: 9, input: 9, output };
    let group = |key: &str, sessions: u32, turns: u32, active: i64, output: u64| saarthi_core::StatsGroupInfo {
        key: key.into(),
        sessions,
        messages: 9,
        input: output * 2,
        output,
        cache_read: output * 90,
        cache_write: output * 6,
        subagent_output: output / 5,
        by_account: vec![split("work", output * 3 / 4), split("lab", output / 4)],
        by_model: vec![split("claude-opus-5-5", output * 4 / 5), split("claude-haiku-5-5", output / 5)],
        by_effort: vec![split("high", output * 2 / 3), split("medium", output / 3)],
        turns,
        active_ms: active,
        wall_ms: active * 3 / 2,
        turn_ms_p50: 95_000,
        turn_ms_p90: 11 * M,
        turn_ms_max: 48 * M,
        turn_messages_p90: 31,
        turn_tool_uses_p90: 44,
        turn_output_p90: 21_000,
        tool_uses: 1840,
    };
    s.stats.loading = false;
    s.stats.range = 1;
    s.stats.data = Some(saarthi_core::StatsInfo {
        groups: vec![
            group("parcel", 31, 214, 19 * H, 1_840_000),
            group("tidemap", 18, 96, 8 * H, 730_000),
            group("", 12, 40, 3 * H, 210_000),
            group("letters", 6, 22, H, 64_000),
        ],
        total: group("total", 67, 372, 31 * H, 2_844_000),
        group_by: "project".into(),
    });
    s
}

fn project(now: i64) -> State {
    let mut s = home(now);
    s.projects.known = vec!["parcel".into(), "tidemap".into(), "harbour".into()];
    let rows = s.rows();
    s.row = rows.iter().position(|r| matches!(r, crate::tui::state::Row::Session(_, id) if id == "s5")).unwrap();
    s.key(Key::Char('P'));
    s
}

fn hex(c: ratatui::style::Color) -> String {
    match c {
        ratatui::style::Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        ratatui::style::Color::Reset => String::new(),
        c => format!("{c:?}"),
    }
}

#[test]
fn write_the_cells() {
    let Ok(dir) = std::env::var("GALLERY_OUT") else { return };
    let now = now();
    // The theme as `day` and so on paints it, or `terminal:101418` for the terminal's own ground.
    let looks = std::env::var("GALLERY_LOOKS").unwrap_or("dusk,day".into());
    for look in looks.split(',') {
        use theme::{Depth, Look}; // NEW
        let (name, ground) = look.split_once(':').unwrap_or((look, "")); // NEW
        let of = |i: usize| u8::from_str_radix(ground.get(i..i + 2)?, 16).ok(); // NEW
        let told = crate::tui::ask::Told { ground: (|| Some((of(0)?, of(2)?, of(4)?)))(), hindi: true }; // NEW
        let depth = theme::depth(|v| std::env::var(format!("GALLERY_{v}")).ok()); // NEW
        let depth = if std::env::var("GALLERY_TERM").is_ok() { depth } else { Depth::Full }; // NEW
        theme::set(Look::of(Some(name), std::env::var("GALLERY_HINDI").is_err(), depth, told).unwrap()); // NEW
        for (w, h) in [(80u16, 24u16), (120, 40), (200, 50)] {
            let (s1, o) = open(now, false);
            let (mut s2, o2) = open(now, true);
            if w == 120 {
                // Its question too, at one of the widths.
                s2 = open(now, true).0;
            }
            let mut screens: Vec<(&str, State, Option<std::sync::Arc<saarthi_core::opened::OpenedSession>>)> = vec![
                ("list", home(now), None),
                ("session", s1, Some(o.clone())),
                ("request", s2, Some(o2)),
                ("history", history(now), None),
                ("stats", stats(now), None),
                ("project", project(now), None),
            ];
            let mut machines = home(now);
            machines.tab = Tab::Machines;
            let mut accounts = home(now);
            accounts.tab = Tab::Accounts;
            let mut form = home(now);
            form.key(Key::Char('n'));
            let mut question = home(now);
            question.key(Key::Down);
            question.key(Key::Char('a'));
            let mut agents = open(now, false).0;
            agents.key(Key::Ctrl('a'));
            let mut help = home(now);
            help.key(Key::Char('?'));
            let mut model = open(now, false).0;
            model.key(Key::Ctrl('o'));
            let mut shells = open(now, false).0;
            shells.key(Key::Ctrl('b'));
            let mut lost = home(now);
            lost.linked = false;
            screens.extend([
                ("machines", machines, None),
                ("accounts", accounts, None),
                ("form", form, None),
                ("question", question, None),
                ("agents", agents, Some(o.clone())),
                ("help", help, None),
                ("model", model, Some(o.clone())),
                ("shells", shells, Some(o.clone())),
                ("lost", lost, None),
            ]);
            for (name, s, talk) in screens {
                let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                let preview = o.clone();
                let previewed = (talk.is_none() && name != "lost").then_some(&*preview);
                // Drawn twice, as the first drawing says how much room there is.
                t.draw(|f| draw(f, &s, talk.as_deref(), previewed, now)).unwrap();
                t.draw(|f| draw(f, &s, talk.as_deref(), previewed, now)).unwrap();
                let buf = t.backend().buffer();
                let rows: Vec<Vec<serde_json::Value>> = (0..h)
                    .map(|y| {
                        (0..w)
                            .map(|x| {
                                let c = &buf[(x, y)];
                                serde_json::json!([c.symbol(), hex(c.fg), hex(c.bg), c.modifier.bits()])
                            })
                            .collect()
                    })
                    .collect();
                let file = format!("{dir}/{name}-{}-{w}.json", look.replace(':', "_"));
                std::fs::write(file, serde_json::to_string(&serde_json::json!({ "w": w, "h": h, "rows": rows })).unwrap()).unwrap();
            }
        }
    }
}
