//! Draws the prompt, a session's agents and the form of a new session with the program itself, and writes their cells for
//! `shots.py`. `sessions.sh` puts it into the CLI as `view/gallery.rs` for as long as that takes.

use super::draw;
use crate::tui::state::{Key, State};
use crate::tui::theme;
use saarthi_core::{
    Agent, AgentState, BackgroundTask, Change, Item, Message, NodeInfo, PendingInfo, QuotaInfo, Role, Sender,
    SessionInfo, ToolKind, ToolResult,
};
use std::sync::Arc;

const M: i64 = 60_000;

fn now() -> i64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    t - t % 2000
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
    let o = saarthi_core::opened::OpenedSession::new("s1".into(), true, None);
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

fn home(now: i64, busy: bool) -> State {
    let mut s = State::new("http://saarthi-hub:7700");
    let node = |id: &str, name: &str| NodeInfo {
        id: id.into(),
        name: name.into(),
        connected: true,
        spawn_roots: vec!["/home/maya/work".into()],
        default_claude_token: "work".into(),
        ..Default::default()
    };
    let session = SessionInfo {
        id: "s1".into(),
        node_id: "h".into(),
        cwd: "/home/maya/work/parcel".into(),
        title: "Retry uploads after a restart".into(),
        git_branch: "retry-queue".into(),
        started_ms: now - 42 * M,
        busy,
        wrapped: true,
        claude_token: "work".into(),
        permission_mode: "acceptEdits".into(),
        labels: [("project".to_string(), "parcel".to_string())].into(),
        ..Default::default()
    };
    [
        Change::Node { node: node("h", "heron") },
        Change::Node { node: node("k", "kestrel") },
        Change::Session { session },
        Change::Ready,
    ]
    .into_iter()
    .for_each(|c| s.apply(c));
    s
}

fn agents(now: i64, n: usize) -> Vec<Agent> {
    let of: [(&str, &str, AgentState, i64, u64, &str, &str); 15] = [
        (
            "Read every migration and list the ones that lock a table",
            "reads crates/store/migrations/0041_parcels_by_station.sql",
            AgentState::Working,
            7,
            148_000,
            "claude-opus-5-6",
            "Explore",
        ),
        (
            "What old files look like",
            "$ xxd fixtures/2023.parcel | head -40",
            AgentState::Working,
            4,
            61_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Who calls push",
            "Seven callers, all in src/send.rs but one: a signal handler, which must not block.",
            AgentState::Done,
            4,
            58_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Write the test for a file that was cut off",
            "~ tests/cut_off.rs",
            AgentState::Working,
            3,
            92_000,
            "claude-sonnet-5-5",
            "general",
        ),
        (
            "Check the new format against the station's own reader",
            "$ cargo run --example station -- fixtures/new.parcel",
            AgentState::Working,
            2,
            31_000,
            "claude-sonnet-5-5",
            "general",
        ),
        (
            "Compare the two queues under load",
            "The one on disk is 4% slower and loses nothing.",
            AgentState::Done,
            11,
            210_000,
            "claude-opus-5-6",
            "general",
        ),
        (
            "Find where the length is written",
            "src/log.rs:88 and nowhere else.",
            AgentState::Done,
            9,
            24_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Look for the same bug in the importer",
            "$ rg -n 'parts.push' crates/import",
            AgentState::Working,
            2,
            18_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Ask the docs what fsync promises on APFS",
            "the web could not be reached: no network in this sandbox",
            AgentState::Failed,
            6,
            9_000,
            "claude-sonnet-5-5",
            "web",
        ),
        (
            "Draft the entry for the changelog",
            "Uploads are kept over a restart. Old files are read as before.",
            AgentState::Done,
            5,
            12_000,
            "claude-haiku-5-5",
            "general",
        ),
        (
            "Measure a restart with 10,000 parts",
            "$ hyperfine './restart.sh 10000'",
            AgentState::Working,
            3,
            27_000,
            "claude-sonnet-5-5",
            "general",
        ),
        (
            "Read the station's protocol, chapters 3 to 5",
            "The length is little-endian, and counts itself.",
            AgentState::Done,
            14,
            96_000,
            "claude-opus-5-6",
            "Explore",
        ),
        (
            "List who holds the old queue",
            "Two callers: send.rs and drain.rs.",
            AgentState::Done,
            8,
            33_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Is 0x02 free as a first byte?",
            "Yes. No old file begins with it.",
            AgentState::Done,
            8,
            14_000,
            "claude-haiku-5-5",
            "Explore",
        ),
        (
            "Rename Part to Parcel in the public types",
            "~ src/lib.rs",
            AgentState::Working,
            1,
            8_000,
            "claude-sonnet-5-5",
            "general",
        ),
    ];
    let pick: Vec<usize> = if n == 1 { vec![1] } else { (0..n).collect() };
    pick.into_iter()
        .map(|i| {
            let (name, say, state, min, tokens, model, kind) = of[i];
            let mut a = Agent {
                id: format!("a{i}"),
                name: name.into(),
                state,
                kind: kind.into(),
                model: model.into(),
                started_ms: now - min * M,
                since_ms: now - min * M / 3,
                steps: 18,
                tokens,
                ..Default::default()
            };
            match state {
                AgentState::Working => a.doing = say.into(),
                AgentState::Failed => a.error = say.into(),
                _ => a.report = say.into(),
            }
            a
        })
        .collect()
}

fn paste() -> String {
    let mut s = String::from("Here is the whole log of the night. Find the first part that went missing:\n");
    for i in 0..213 {
        s.push_str(&format!(
            "02:{:02}:{:02} station {} part {:05} of 10000 {}\n",
            i / 60,
            i % 60,
            3 + i % 9,
            4100 + i * 7,
            if i % 17 == 0 { "retried" } else { "sent" }
        ));
    }
    s.trim_end().to_string()
}

fn scene(name: &str, now: i64) -> (State, Option<Arc<saarthi_core::opened::OpenedSession>>) {
    let busy = matches!(name, "works" | "quiet" | "queued") || name.starts_with("team") || name.starts_with("pick");
    let mut s = home(now, busy);
    if name == "form" || name == "form-long" {
        s.key(Key::Char('n'));
        if let Some(crate::tui::state::Mode::New(f)) = &mut s.mode {
            f.field = crate::tui::state::Field::Prompt;
            f.prompt = if name == "form" {
                "Look why the nightly import is slow".into()
            } else {
                "Look why the nightly import is slow.\n\nIt took 40 minutes last week and takes 3 hours now. The log is in ~/work/gauges/log.\nChange nothing yet: say what you find, and what you would do about it.".into()
            };
        }
        return (s, None);
    }
    let o = talk(now);
    if name == "code" {
        let text = "What is left goes out the oldest first:\n\n```rust\n/// What is left to send, the oldest first.\nfn next(&self, now: u64) -> Option<Job> {\n    let job = self.jobs.iter().find(|j| j.tried + 60 <= now)?;\n    log::info!(\"again {} at {}\", job.name, job.sent); // from where it stopped\n    Some(job.clone())\n}\n```";
        let diff = "=== src/queue.rs\n@@ -41,4 +41,5 @@\n     fn left(&self) -> Result<usize> {\n-        let left = self.pending.len();\n+        let left = self.on_disk()?.len(); // these go on where they stopped\n+        self.say(\"retry\", left, 12)?;\n         Ok(left)\n     }";
        o.view().push(vec![
            item(now, 20, Role::Assistant, text),
            call(now, 21, ToolKind::Read, "Read", "/home/maya/work/parcel/src/days.py", said("     1\t# One line for each day, the last at the foot.\n     2\tdef days(path, most=30):\n     3\t    return \"\\n\".join(rows[-most:])")),
            call(now, 22, ToolKind::Shell, "Bash", "cd ~/quill && cargo test -p quill upload -- --nocapture 2>&1 | tail -40", said("test result: ok. 12 passed")),
            call(now, 23, ToolKind::Edit, "Edit", "/home/maya/work/parcel/src/queue.rs", Some(ToolResult { text: "ok".into(), diff: Some(diff.into()), ..Default::default() })),
        ]);
    }
    if name == "table" {
        let text = "Three ways, each with what it costs:\n\n| Way | Written | Read again | Lost at worst |\n|---|---|---|---|\n| a log, synced at each part | 4 ms | 90 ms | nothing |\n| a log, synced every second | 0.1 ms | 90 ms | a second of parts |\n| the list, written whole | 60 ms | **12 ms** | nothing |";
        o.view().push(vec![item(now, 20, Role::Assistant, text)]);
    }
    if busy {
        o.view().push(vec![call(now, 16, ToolKind::Shell, "Bash", "cargo test queue", None)]);
    }
    if name == "ask" {
        let q = saarthi_core::Question {
            question: "How should the old files be read?".into(),
            header: "Old files".into(),
            multi_select: false,
            options: vec!["By their first byte".into(), "By their name".into()],
            descriptions: vec!["Slower, and never wrong.".into(), "Some were renamed by hand.".into()],
        };
        s.apply(Change::PendingOpened {
            pending: PendingInfo {
                node_id: "h".into(),
                id: "p2".into(),
                session_id: "s1".into(),
                tool_name: "AskUserQuestion".into(),
                question: true,
                questions: vec![q],
                created_ms: now - M,
                ..Default::default()
            },
        });
    }
    if name.starts_with("allow") {
        let edit = "- let mut left = self.pending.len();\n+ let mut left = self.on_disk()?.len();\n+ self.say(\"retry\", left, 12)?; // these go on where they stopped";
        let sh = "set -euo pipefail\nexport RELEASE=2.4\nfor t in aarch64-apple-darwin x86_64-unknown-linux-gnu; do\n  tar -C \"target/$t/release\" -czf \"dist/quill-$t.tgz\" quill\ndone\ncurl -fsS -T dist/quill.tgz \"https://files.example.org/$RELEASE/\" # the last step\nsudo rm -rf /srv/quill/old";
        let is_edit = name == "allowedit";
        s.apply(Change::PendingOpened {
            pending: PendingInfo {
                node_id: "h".into(),
                id: "p3".into(),
                session_id: "s1".into(),
                kind: if is_edit { ToolKind::Edit } else { ToolKind::Shell },
                tool_name: if is_edit { "Edit" } else { "Bash" }.into(),
                summary: if is_edit { "/home/maya/work/parcel/src/queue.rs" } else { sh }.into(),
                change: is_edit.then(|| edit.into()),
                about: "Build and publish 2.4".into(),
                created_ms: now - M,
                ..Default::default()
            },
        });
    }
    if name == "request" {
        s.apply(Change::PendingOpened {
            pending: PendingInfo {
                node_id: "h".into(),
                id: "p1".into(),
                session_id: "s1".into(),
                tool_name: "Bash".into(),
                summary: "cargo test --workspace".into(),
                tool_input_json: r#"{"command":"cargo test --workspace","description":"Run all the tests"}"#.into(),
                created_ms: now - 2 * M,
                ..Default::default()
            },
        });
    }
    s.open("h", "s1", o.view().len() as usize);
    let sc = s.screen.as_mut().unwrap();
    sc.model = Some(("Opus 5.6".into(), "high".into()));
    sc.context = Some((62_000, 200_000));
    sc.cost = 1.84;
    if name == "queued" {
        sc.queued = vec![("q1".into(), "Then say in the guide what happens to the old files".into())];
    }
    if name == "told" {
        sc.context = Some((174_000, 200_000));
        s.live.quotas = vec![QuotaInfo {
            id: "q".into(),
            account: "work".into(),
            label: "project".into(),
            value: Some("parcel".into()),
            period: saarthi_core::quotas::QuotaPeriod::SevenDays,
            used: 26.0,
            most: 30.0,
            ..Default::default()
        }];
    }
    if let Some(n) = name.strip_prefix("team").or(name.strip_prefix("pick")) {
        s.heard_of(agents(now, n.parse().unwrap()));
    }
    if name.starts_with("pick") {
        s.mode = Some(crate::tui::state::Mode::Agents { at: 9 });
    }
    let sc = s.screen.as_mut().unwrap();
    match name {
        "new" => (sc.model, sc.context, sc.cost) = (None, None, 0.0),
        "ended" => drop(s.live.sessions.clear()),
        _ => {}
    }
    if let Some(x) = s.live.sessions.get_mut("s1") {
        match name {
            "quiet" => {
                x.unanswered = Some(saarthi_core::Unanswered { since_ms: now - 3 * M, why: "429: rate limit".into() })
            }
            "new" => {
                (x.permission_mode, x.title) = (String::new(), String::new());
                x.caps.modes = vec!["default".into()];
                x.labels.clear();
            }
            "long" => {
                x.title = "Find out why the uploads of the station at the end of the pier are lost whenever its machine restarts at night and say it in the guide".into();
                x.cwd = "/home/maya/work/clients/harbour-authority/monorepo/services/parcel".into();
                x.git_branch = "feature/2026-12-retry-the-queue-after-a-restart".into();
                x.launched_by = "session:s0".into();
                x.launcher_title = "Everything that is to be done before the harbour opens".into();
                x.labels.clear();
                x.unfollowed = Some(saarthi_core::Unfollowed {
                    folder: x.cwd.clone(),
                    changed: true,
                    lacks: vec!["2 hooks".into()],
                });
            }
            _ => {}
        }
    }
    let text: String = match name {
        "one" => "And say in the guide what happens to the old files".into(),
        "many" => "Two things before you go on:\n\n1. The old files have to stay as they are on disk. Read them, never write them again.\n2. A part that was cut off in the middle is dropped with a line in the log, not with an error, because the station sends it again after ten minutes anyway and nobody can do anything about it at night.\n\nThen show me the test for the second.".into(),
        "paste" => paste(),
        "told" => "One more round on the tests".into(),
        _ => String::new(),
    };
    let key = ("h".to_string(), "s1".to_string());
    s.draft(&key).text = text;
    (s, Some(o))
}

fn hex(c: ratatui::style::Color) -> String {
    match c {
        ratatui::style::Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        ratatui::style::Color::Reset => String::new(),
        c => format!("{c:?}"),
    }
}

/// The five shells of the round's page.
fn shells(name: &str, s: &mut State, now: i64) {
    let shell = |id: &str, status: &str, what: &str, command: &str, began: i64| BackgroundTask {
        id: id.into(),
        status: status.into(),
        description: what.into(),
        command: command.into(),
        started_ms: now - began,
        ..Default::default()
    };
    let all = vec![
        BackgroundTask {
            wrote_ms: now - 1_000,
            last_line: "   Compiling quill v0.4.0  212/388: syn, tokio, serde_json".into(),
            ..shell(
                "b1",
                "running",
                "Build it for the other machine",
                "cargo build --release --target aarch64-unknown-linux-gnu",
                6 * M,
            )
        },
        BackgroundTask {
            wrote_ms: now - 12 * M,
            last_line: "16:04:52 [vite] hmr update /src/app.css".into(),
            ..shell(
                "b2",
                "running",
                "The preview",
                "cd web &&\nPORT=5173 npm run dev -- --port $PORT --host | tee /tmp/preview.log",
                41 * M,
            )
        },
        shell("b3", "running", "Wait for the station", "until ping -c 1 station.example; do sleep 5; done", 3 * M),
        BackgroundTask {
            exit_code: Some(101),
            ended_ms: now - 20 * M,
            last_line: "error: could not compile `quill`".into(),
            first_error: "error[E0308]: mismatched types".into(),
            ..shell("b4", "failed", "All the tests", "cargo test --workspace", 26 * M)
        },
        BackgroundTask {
            exit_code: Some(0),
            ended_ms: now - 50 * M,
            last_line: "done in 41s".into(),
            ..shell("b5", "completed", "The guide's pages", "mdbook build docs", 51 * M)
        },
    ];
    s.told = all.iter().map(|t| (t.id.clone(), t.clone())).collect();
    s.live.sessions.get_mut("s1").unwrap().background_tasks = all;
    s.key(Key::Ctrl('b'));
    let (id, output) = match name {
        "shells" => return,
        "shellruns" => ("b1", (180..=212).map(|n| format!("\u{1b}[1;32m   Compiling\u{1b}[0m crate-{n} v1.{n}.0\n")).collect::<String>() + "\u{1b}[1;36m    Building\u{1b}[0m [=======>    ] 211/388: syn\r\u{1b}[1;36m    Building\u{1b}[0m [========>   ] 212/388: syn, tokio, serde_json"),
        "shellserver" | "shellfind" => ("b2", "\u{1b}[32m\u{1b}[1mVITE\u{1b}[22m v7.1.2\u{1b}[39m  \u{1b}[2mready in \u{1b}[0m\u{1b}[1m412\u{1b}[22m ms\n\n  \u{1b}[32m➜\u{1b}[39m  Local:   \u{1b}[36mhttp://localhost:5173/\u{1b}[39m\n  \u{1b}[32m➜\u{1b}[39m  Network: \u{1b}[36mhttp://192.168.1.20:5173/\u{1b}[39m\n16:04:51 [vite] hmr update /src/app.css\n16:04:52 [vite] hmr update /src/app.css\n16:04:52 [vite] hmr update /src/app.css\n16:04:52 [vite] hmr update /src/app.css".into()),
        "shellsilent" => ("b3", String::new()),
        _ => ("b4", (1..=30).map(|n| format!("test queue::t{n} ... ok\n")).collect::<String>() + "\u{1b}[1;31merror[E0308]\u{1b}[0m\u{1b}[1m: mismatched types\u{1b}[0m\n  --> src/upload/queue.rs:41:18\n   |\n41 |     let left: u32 = self.on_disk()?.len();\n   |               ---   ^^^^^^^^^^^^^^^^^^^^^ expected `u32`, found `usize`\n\n\u{1b}[1;33mwarning\u{1b}[0m: unused variable: `now`\n\u{1b}[1;31merror\u{1b}[0m: could not compile `quill`\n"),
    };
    for _ in s.tasks("s1").iter().take_while(|t| t.id != id) {
        s.key(Key::Down);
    }
    s.key(Key::Enter);
    let task = s.shell.as_ref().unwrap().task.clone();
    let got = saarthi_core::TaskOutput { output, truncated: name == "shellruns", next: "1".into(), anew: false };
    s.shell_wrote("s1", &task, Ok(got));
    if name == "shellfind" {
        s.key(Key::Char('/'));
        "hmr".chars().for_each(|c| drop(s.key(Key::Char(c))));
    }
    if name == "shellserver" {
        s.key(Key::Char('e'));
    }
}

/// The sheets over an open session.
fn sheets(name: &str, s: &mut State) {
    if name.starts_with("shell") {
        return shells(name, s, now());
    }
    use saarthi_core::models::{ModelChoice, ModelList};
    if name == "modes" {
        let modes = ["default", "acceptEdits", "bypassPermissions"].map(String::from);
        s.live.sessions.get_mut("s1").unwrap().caps.modes = modes.to_vec();
        s.live.sessions.get_mut("s1").unwrap().caps.models = true;
        s.live.sessions.get_mut("s1").unwrap().permission_mode = "bypassPermissions".into();
        s.key(Key::BackTab);
        let of = s.models_to_ask().unwrap();
        let choices = saarthi_core::models::model_choices(Vec::new());
        s.models_arrived(of, Ok(ModelList { choices, ..Default::default() }));
    }
    if name.starts_with("models") {
        s.live.sessions.get_mut("s1").unwrap().caps.models = true;
        s.key(Key::Ctrl('o'));
        let line = |id: &str, label: &str| ModelChoice {
            value: id.into(),
            label: label.into(),
            detail: id.into(),
            efforts: ["low", "medium", "high"].map(String::from).to_vec(),
        };
        let of = s.models_to_ask().unwrap();
        let choices =
            vec![line("", "Default"), line("qwen/qwen4-35b", "Qwen 4 35B"), line("lmstudio/gemma-4", "Gemma 4")];
        s.models_arrived(of.clone(), Ok(ModelList { choices, ..Default::default() }));
        if name == "models-typed" {
            s.models_arrived(of, Err("pi does not say which models it has under the machine's own login".into()));
            s.key(Key::Down);
            s.key(Key::Down);
            s.key(Key::Down);
            s.key(Key::Down);
            "qwen/".chars().for_each(|c| drop(s.key(Key::Char(c))));
        }
    }
}

#[test]
fn write_the_cells() {
    let Ok(dir) = std::env::var("GALLERY_OUT") else { return };
    let now = now();
    let told = crate::tui::ask::Told { ground: None, hindi: true };
    theme::set(theme::Look::of(Some("dusk"), true, theme::Depth::Full, told).unwrap());
    let mut all: Vec<(String, u16, u16)> = Vec::new();
    const SIZES: [(u16, u16); 4] = [(80, 24), (120, 40), (200, 40), (240, 60)];
    for n in [
        "empty",
        "one",
        "many",
        "paste",
        "works",
        "quiet",
        "queued",
        "request",
        "ask",
        "told",
        "new",
        "ended",
        "long",
        "form",
        "form-long",
        "team1",
        "team5",
        "team15",
        "pick15",
        "modes",
        "models",
        "models-typed",
        "table",
        "code",
        "allow",
        "allowedit",
        "shells",
        "shellruns",
        "shellserver",
        "shellfind",
        "shellsilent",
        "shellfailed",
    ] {
        all.extend(SIZES.map(|(w, h)| (n.to_string(), w, h)));
    }
    // The other of the two at sizes where it is not what one sees by itself.
    for (n, w, h) in [
        ("told-rows", 120, 40),
        ("told-rows", 240, 60),
        ("works-rows", 200, 40),
        ("told-block", 80, 24),
        ("told-rows", 200, 24),
        ("told-block", 200, 24),
    ] {
        all.push((n.into(), w, h));
    }
    let depth = |d| move || theme::Look::of(Some("dusk"), true, d, told).unwrap();
    let day = |d| move || theme::Look::of(Some("day"), true, d, told).unwrap();
    let (full, few, none) = (theme::Depth::Full, theme::Depth::Sixteen, theme::Depth::None);
    let looks: [(&str, Box<dyn Fn() -> theme::Look>); 6] = [
        ("-dusk", Box::new(depth(full))),
        ("-day", Box::new(day(full))),
        ("16-dusk_101010", Box::new(depth(few))),
        ("16-day_ffffff", Box::new(day(few))),
        ("none-dusk_101010", Box::new(depth(none))),
        ("none-day_ffffff", Box::new(day(none))),
    ];
    // Code in each look, all else in one.
    let all = all.into_iter().map(|a| (a, 0)).chain((1..looks.len()).flat_map(|n| {
        ["code", "allow", "allowedit", "shells", "shellfailed"].map(|name| ((name.to_string(), 120, 40), n))
    }));
    for ((name, w, h), n) in all {
        theme::set(looks[n].1());
        let (of, way) = match name.rsplit_once('-') {
            Some((of, "rows")) => (of, crate::tui::prompt::Way::Rows),
            Some((of, "block")) => (of, crate::tui::prompt::Way::Block),
            _ => (name.as_str(), Default::default()),
        };
        let (mut s, talk) = scene(of, now);
        s.prompt_way = way;
        sheets(of, &mut s);
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        for _ in 0..2 {
            t.draw(|f| draw(f, &s, talk.as_deref(), None, now)).unwrap();
            crate::tui::code::read_all();
        }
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
        std::fs::write(
            format!("{dir}/{name}{}-{w}x{h}.json", looks[n].0),
            serde_json::to_string(&serde_json::json!({ "w": w, "h": h, "rows": rows })).unwrap(),
        )
        .unwrap();
    }
}
