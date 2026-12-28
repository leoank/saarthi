use super::super::state::Action;
use super::help::wrapped_rows;
use super::shells::{fold, own_description};
use super::*;

use crate::tui::state::{Key, State};
use saarthi_core::{BackgroundTask, Change, ClaudeTokenInfo, NodeInfo, PendingInfo, SessionInfo};

fn text(s: &State, w: u16, h: u16) -> String {
    shown(s, None, w, h)
}

#[test]
fn a_long_command_folds_and_a_description_that_is_only_the_command_is_not_shown() {
    let (lines, cut) = fold(&"x".repeat(25), 10, 2);
    assert_eq!(lines, vec!["x".repeat(10), format!("{}…", "x".repeat(9))]);
    assert!(cut);
    assert_eq!(fold("a\nb", 10, usize::MAX), (vec!["a".to_string(), "b".to_string()], false));
    let t = |description: &str| BackgroundTask {
        description: description.into(),
        command: "S=/tmp/x && cd y && make".into(),
        ..Default::default()
    };
    assert_eq!(own_description(&t("S=/tmp/x && cd y && make")), None, "the command again");
    assert_eq!(own_description(&t("S=/tmp/x && cd…")), None, "its start");
    assert_eq!(own_description(&t("")), None);
    assert_eq!(own_description(&t("Build it")), Some("Build it"));
}

fn shown(s: &State, open: Option<&saarthi_core::opened::OpenedSession>, w: u16, h: u16) -> String {
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    t.draw(|f| draw(f, s, open, None, 10 * 60_000)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn sample() -> State {
    let mut s = State::new("http://ghost001:7700");
    let node = |id: &str, name: &str, on: bool| NodeInfo {
        id: id.into(),
        name: name.into(),
        connected: on,
        spawn_roots: vec!["/home/ank/workspace".into()],
        default_claude_token: if on { "work".into() } else { String::new() },
        ..Default::default()
    };
    let sess = |n: &str, id: &str, cwd: &str, busy: bool| SessionInfo {
        id: id.into(),
        node_id: n.into(),
        cwd: cwd.into(),
        started_ms: 0,
        busy,
        wrapped: true,
        claude_token: "work".into(),
        ..Default::default()
    };
    let accounts = vec![ClaudeTokenInfo {
        name: "work".into(),
        usage_ms: 1,
        five_hour_pct: Some(3.0),
        seven_day_pct: Some(37.0),
        expires_ms: 400 * 86_400_000,
        ..Default::default()
    }];
    let pending = PendingInfo {
        node_id: "r".into(),
        id: "p1".into(),
        session_id: "s2".into(),
        tool_name: "Bash".into(),
        summary: "nix flake check".into(),
        ..Default::default()
    };
    let nodes = [node("g", "ghost001", true), node("r", "rogue", true), node("c", "curiosity", false)];
    let sessions = [
        sess("g", "s1", "/home/ank/workspace/saarthi", true),
        sess("r", "s2", "/Users/ank/workspace/hub/leoank/neusis", false),
    ];
    let all = nodes.map(|node| Change::Node { node }).into_iter();
    let all = all.chain(sessions.map(|session| Change::Session { session }));
    all.chain([Change::Accounts { accounts }, Change::PendingOpened { pending }, Change::Ready])
        .for_each(|c| s.apply(c));
    s
}

/// An account of another's (ADR-0113): whose it is, one's own part full at one's limit, and nobody else's by name.
#[test]
fn an_account_that_is_shared_says_whose_it_is_and_what_of_it_is_mine() {
    use saarthi_core::{QuotaInfo, WeekInfo};
    let mut s = sample();
    let own = s.live.accounts[0].clone();
    s.live.accounts = vec![
        ClaudeTokenInfo { person: "maya".into(), ..own.clone() },
        ClaudeTokenInfo { name: "studio".into(), person: "ines".into(), yours: true, can_set: true, ..own },
    ];
    let mine = QuotaInfo {
        account: "work".into(),
        person: "ines".into(),
        mine: true,
        used: 9.0,
        most: 20.0,
        ..Default::default()
    };
    s.live.quotas = vec![mine];
    s.live.weeks = vec![WeekInfo { account: "work".into(), used: 38.0, others: 29.0, ..Default::default() }];
    s.key(Key::Char('4'));
    let screen = text(&s, 120, 30);
    for want in [
        "work  maya's, shared with you",
        "yours    ━━━━━━━━━━━─────────────  9%, may use 20%",
        "38% of it is used, 29% by others",
        "studio  yours",
    ] {
        assert!(screen.contains(want), "{want:?} missing\n{screen}");
    }
    assert!(!screen.contains("quotas, 7 days"), "it is not told twice\n{screen}");
    s.key(Key::Char('e'));
    assert_eq!(s.mode(), &Mode::Normal);
    assert!(s.status.as_ref().unwrap().0.contains("it is maya's"));
    s.key(Key::Down);
    s.key(Key::Char('m'));
    assert!(matches!(s.mode(), Mode::AccountModel { .. }));
}

/// The form of an agent that is not Claude says what is different, below a directory of any length; and its sessions say what
/// they are.
#[test]
fn another_agent_is_said_in_the_form_and_in_the_list() {
    use saarthi_core::HarnessInfo;
    let mut s = sample();
    let has = |name: &str, own_login| HarnessInfo { name: name.into(), own_login, ..Default::default() };
    let mut node = s.live.nodes["g"].clone();
    node.harnesses = vec![has("claude-code", false), has("pi", true)];
    node.spawn_roots = vec![format!("/home/ank/{}", "a-long-folder/".repeat(9))];
    s.apply(Change::Node { node });
    let mut of_pi = s.live.sessions["s1"].clone();
    (of_pi.harness, of_pi.claude_token) = ("pi".into(), String::new());
    s.apply(Change::Session { session: of_pi });
    let screen = text(&s, 140, 30);
    assert!(screen.contains("no project: P  pi "), "{screen}");
    s.key(Key::Char('n'));
    let screen = text(&s, 140, 40);
    for want in [
        "agent        pi",
        "folder       /home/ank/a-long-folder/",
        "ghost001's own login",
        "model        pi's",
        "before every command and every change",
        "│   under",
    ] {
        assert!(screen.contains(want), "{want:?} missing\n{screen}");
    }
}

/// What a session started stands under it; the one that asks is with what needs a person, says whom it is from, and has all that
/// its session's row had.
#[test]
fn a_family_stands_together_in_the_list() {
    let mut s = sample();
    let of = |id: &str, by: &str, title: &str, started_ms| SessionInfo {
        id: id.into(),
        launched_by: by.into(),
        title: title.into(),
        started_ms,
        ..s.live.sessions["s1"].clone()
    };
    let release = of("s1", "client:phone", "Prepare release 2.4", 1);
    let notes = of("n", "session:s1", "Write the notes", 2);
    let queue = SessionInfo { busy: false, ..of("q", "session:n", "Count the old queue", 3) };
    let asks = of("l", "session:s1", "Test it on Linux", 4);
    let report = of("r", "app:notes.3f9c21ab", "The report of the week", 0);
    for session in [release, notes, queue, asks, report] {
        s.apply(Change::Session { session });
    }
    let node = saarthi_core::PendingInfo {
        node_id: "g".into(),
        id: "p2".into(),
        session_id: "l".into(),
        tool_name: "Bash".into(),
        created_ms: 1,
        ..s.waiting()[0].clone()
    };
    s.apply(Change::PendingOpened { pending: node });
    s.key(Key::Char('v'));
    let screen = text(&s, 120, 40);
    let at = |what: &str| screen.lines().position(|l| l.contains(what)).unwrap_or_else(|| panic!("{what:?}\n{screen}"));
    let column = |what: &str| screen.lines().nth(at(what)).unwrap().find(what).unwrap();
    let order = [
        "needs you",
        "Test it on Linux",
        "── working",
        "⊕ Prepare release 2.4",
        "⊕ Write the notes",
        "Count the old",
        "The report",
    ];
    assert!(order.map(at).is_sorted(), "{:?}\n{screen}", order.map(at));
    let [first, second, third] = ["⊕ Prepare release 2.4", "⊕ Write the notes", "▹ Count the old queue"].map(column);
    assert_eq!((second - first, third - second), (2, 2), "{screen}");
    let (l, r) =
        (screen.lines().nth(at("Test it on Linux") + 2).unwrap(), screen.lines().nth(at("The report") + 1).unwrap());
    assert!(l.contains("from Prepare release 2.4") && r.contains("by notes  "), "{l}\n{r}");
    assert_eq!(screen.matches("Test it on Linux").count(), 1, "in one place\n{screen}");
    // The row of a request ends its session too, which has no other.
    s.key(Key::Down);
    assert_eq!(s.selected_session().map(|x| x.1).as_deref(), Some("l"));
    s.key(Key::Char('x'));
    assert_eq!(s.mode(), &Mode::ConfirmKill { node: "g".into(), session: "l".into() });
}

#[test]
fn rows_are_counted_as_words_wrap() {
    assert_eq!(wrapped_rows("", 10), 1);
    assert_eq!(wrapped_rows("one two three", 20), 1);
    // "aaaa bbbb " fills a row of 10; "cccc" goes to the next
    assert_eq!(wrapped_rows("aaaa bbbb cccc", 10), 2);
    assert_eq!(wrapped_rows("aaaaaa bbbbbb", 10), 2, "a word that does not fit moves down whole");
    assert_eq!(wrapped_rows(&"x".repeat(25), 10), 3, "a word longer than a row is broken");
}

#[test]
fn the_dashboard_shows_nodes_sessions_requests_and_accounts() {
    let mut s = sample();
    // the preview of the session under the cursor, beside the list (item 5)
    let screen = text(&s, 140, 30);
    for want in
        ["→ preview", "v hide the preview", "machine   rogue, at a terminal", "account", "▸ Bash  nix flake check"]
    {
        assert!(screen.contains(want), "{want:?} missing from the preview\n{screen}");
    }
    // its conversation, the end of it, once followed (item 12); tab gives it the keys
    let (_, id) = s.selected_session().unwrap();
    let o = saarthi_core::opened::OpenedSession::new(id, false, None);
    let line = |seq: u64, role: saarthi_core::Role, text: &str| saarthi_core::Item {
        id: seq.to_string(),
        seq,
        time_ms: seq as i64,
        role,
        text: text.into(),
        ..Default::default()
    };
    let mut items = vec![line(1, saarthi_core::Role::User, "first prompt")];
    items.extend((2..60).map(|k| line(k, saarthi_core::Role::Assistant, &format!("reply {k}"))));
    o.view().push(items);
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(140, 30)).unwrap();
    let draw_it = |t: &mut ratatui::Terminal<ratatui::backend::TestBackend>, s: &State| {
        t.draw(|f| draw(f, s, None, Some(&o), 10 * 60_000)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..30u16).map(|y| (0..140u16).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let screen = draw_it(&mut t, &s);
    assert!(screen.contains("reply 59") && !screen.contains("first prompt"), "the end\n{screen}");
    assert_eq!(s.key(Key::Right), None);
    assert!(s.preview_focus && s.tab == Tab::Agents, "→ moved to the preview");
    s.key(Key::Home);
    let screen = draw_it(&mut t, &s);
    assert!(screen.contains("first prompt") && !screen.contains("reply 59"), "its top\n{screen}");
    assert!(screen.contains("← back"), "{screen}");
    // Home then PgUp stays at the top, no overflow (T12); the top is kept as drawn
    s.key(Key::PageUp);
    draw_it(&mut t, &s);
    assert_eq!(s.preview_back.get(), s.preview_max.get());
    assert_eq!(s.key(Key::Char('y')), Some(Action::CopyPreview), "item 13");
    assert_eq!(s.key(Key::Char('V')), Some(Action::SelectPreview));
    let (lines, starts) = crate::tui::session::conversation_text(&o);
    assert_eq!(lines.first().map(String::as_str), Some("❯ first prompt"));
    assert!(
        starts.iter().all(|&k| k >= lines.len() || !lines[k].is_empty()),
        "a row starts on its text, not the blank before it (T16)"
    );
    assert_eq!(lines.last().map(String::as_str), Some("reply 59"));
    assert_eq!(starts.len(), o.view().len() as usize);
    s.select("the conversation", lines, usize::MAX);
    let screen = draw_it(&mut t, &s);
    assert!(screen.contains("select from the conversation, 1 line") && screen.contains("▐reply 59"), "{screen}");
    s.key(Key::Up);
    s.key(Key::Up);
    let screen = draw_it(&mut t, &s);
    assert!(screen.contains(", 3 lines"), "{screen}");
    assert!(matches!(s.key(Key::Char('y')), Some(Action::Copy { ref what, .. }) if what == "3 lines"));
    assert_eq!(s.mode(), &Mode::Normal);
    s.key(Key::End);
    s.key(Key::Esc);
    assert!(!s.preview_focus && s.mode() == &Mode::Normal);
    assert_eq!(s.preview_back.get(), 0);
    // another tab takes the focus away (T14)
    s.key(Key::Char('l'));
    assert!(s.preview_focus);
    s.key(Key::Char('3'));
    s.key(Key::Char('1'));
    assert!(!s.preview_focus);
    // a window too small for the preview follows none, and → is not given to it (T13)
    text(&s, 80, 20);
    assert_eq!(s.preview_wanted(), None);
    text(&s, 140, 30);
    assert!(s.preview_wanted().is_some());
    // Tab changes tabs again, preview or not (the owner, 2026-12-16)
    s.key(Key::BackTab);
    assert_eq!(s.tab, Tab::Stats);
    s.key(Key::Tab);
    assert_eq!(s.tab, Tab::Agents);
    // every key, where the person is first, scrolling (item 6)
    s.key(Key::Char('?'));
    let screen = text(&s, 110, 22);
    assert!(screen.contains("Agents  (here)") && screen.contains("v  "), "{screen}");
    s.key(Key::End);
    let screen = text(&s, 110, 22);
    assert!(
        screen.contains("Forms and filters") && !screen.contains("Agents  (here)"),
        "the end of the list\n{screen}"
    );
    // kept within the list: ↑ answers at once after End (pre-review T11)
    let max = s.help_max.get();
    assert!(max > 0 && s.mode() == &Mode::Help { scroll: max }, "{:?} {max}", s.mode());
    s.key(Key::PageDown);
    s.key(Key::Up);
    assert_eq!(s.mode(), &Mode::Help { scroll: max - 1 });
    // in a narrow window too, the last key is reachable
    text(&s, 50, 22);
    s.key(Key::End);
    let narrow = text(&s, 50, 22);
    assert!(narrow.contains("cancel"), "the last key\n{narrow}");
    s.key(Key::Esc);
    s.no_preview = true;
    let screen = text(&s, 110, 22);
    for want in [
        "⢎⡱ saarthi",
        "▸1 agents",
        "4 accounts",
        "2/3 machines up · 2 live sessions · 1 waiting for you",
        "── needs you ─",
        "allow Bash  nix flake check",
        "⏎ open   a allow, answer   d deny",
        "── working ─",
        "⢎⡱ saarthi",
        " ghost001 10 min ago",
        "no project: P",
        "work 5h 3% · 7d 37%",
    ] {
        assert!(screen.contains(want), "{want:?} missing from\n{screen}");
    }
    // the accounts keep their line while something is said, with when each window resets;
    // what was said gives the keys their line back once it is old
    s.live.accounts[0].five_hour_resets_s = Some((10 * 60_000 + 2 * 3_600_000) / 1000);
    s.say("labelled", false);
    s.status_ms = 10 * 60_000;
    let screen = text(&s, 110, 22);
    assert!(screen.contains("labelled") && screen.contains("work 5h 3% ↻2h00m · 7d 37%"), "{screen}");
    s.status_ms = 0;
    let screen = text(&s, 110, 22);
    assert!(!screen.contains("labelled") && screen.contains("→ preview"), "{screen}");
    assert_eq!((until(45 * 60_000), until(26 * 3_600_000 + 60_000)), ("45m".to_string(), "1d2h".to_string()));
    // a session's running background shells, on its card and in the counts
    let shell = |status: &str| BackgroundTask { id: "b".into(), status: status.into(), ..Default::default() };
    s.live.sessions.values_mut().next().unwrap().background_tasks =
        vec![shell("running"), shell("running"), shell("completed")];
    let screen = text(&s, 110, 22);
    assert!(screen.contains("· 2 shells in the background") && screen.contains("2 shells"), "{screen}");
    s.key(Key::Char('3'));
    let screen = text(&s, 110, 22);
    for want in ["▸3 machines", "● ghost001", "○ curiosity", "offline", "account work", "⏎ its health"] {
        assert!(screen.contains(want), "{want:?} missing from the machines\n{screen}");
    }
    s.key(Key::Char('4'));
    let screen = text(&s, 110, 22);
    for want in ["work", "5 hours", "7 days", "3%", "e token expiry"] {
        assert!(screen.contains(want), "{want:?} missing from the accounts\n{screen}");
    }
    assert_eq!(s.key(Key::Char('2')), Some(Action::HistoryLoad { more: false }), "the first page, once");
    let screen = text(&s, 110, 22);
    assert!(
        screen.contains("── every session ─") && screen.contains("all machines") && screen.contains("No sessions yet."),
        "{screen}"
    );
    s.key(Key::Char('1'));
    s.key(Key::Char('n'));
    let form = text(&s, 110, 24);
    assert!(
        form.contains("new session")
            && form.contains("machine      ghost001")
            && form.contains("/home/ank/workspace█")
            && form.contains("the machine's (work)"),
        "{form}"
    );
}

#[test]
fn an_open_session_shows_its_conversation_folded_with_the_cursor_on_the_last_row() {
    use saarthi_core::{Item, Role, ToolKind, ToolResult};
    let mut s = sample();
    let item = |seq: u64, role: Role, text: &str| Item {
        id: seq.to_string(),
        seq,
        time_ms: 60_000 + seq as i64 * 1000,
        role,
        text: text.into(),
        ..Default::default()
    };
    let o = saarthi_core::opened::OpenedSession::new("s1".into(), false, None);
    let rows = o.view().push(vec![
        item(1, Role::User, "fix the test"),
        Item {
            kind: ToolKind::Shell,
            tool: "Bash".into(),
            result: Some(ToolResult { text: "ok\nok".into(), ..Default::default() }),
            ..item(2, Role::Tool, "cargo test")
        },
        item(4, Role::Assistant, "It **passes** now."),
        item(5, Role::Turn, "4 s · $0.01"),
    ]);
    s.open("r", "s2", rows as usize);
    {
        let sc = s.screen.as_mut().unwrap();
        sc.model = Some(("Opus 5.5".into(), "high".into()));
        sc.context = Some((42_000, 100_000));
        sc.cost = 1.5;
        sc.queued = vec![("q1".into(), "and then the docs".into())];
    }
    let screen = shown(&s, Some(&o), 100, 30);
    assert!(screen.contains("Opus 5.5 high   42% context   $1.50"), "{screen}");
    assert!(
        screen.contains("Allow Bash?") && screen.contains("  nix flake check") && screen.contains("▐ 1  Yes"),
        "the request's box: {screen}"
    );
    assert!(screen.contains("▹ and then the docs") && screen.contains("and then the docs"), "{screen}");
    assert!(screen.contains("❯ fix the test"), "{screen}");
    assert!(screen.contains("› 4s, 1 command"), "{screen}");
    assert!(screen.contains("  It passes now."), "{screen}");
    assert!(!screen.contains("cargo test"), "the tool call folds with its turn: {screen}");
    assert!(screen.contains("▐") && screen.contains("4 s · $0.01"), "{screen}");
    // without the request the prompt box is there
    s.live.pending.clear();
    let screen = shown(&s, Some(&o), 100, 30);
    assert!(screen.contains("❯ █type a prompt for Claude"), "{screen}");
    // the turn opened, the call shows with the first lines of its output
    o.view().set_open(1, true);
    s.rows_changed(o.view().len() as usize, 0);
    let screen = shown(&s, Some(&o), 100, 30);
    assert!(
        screen.contains("▾ 4s, 1 command") && screen.contains("$ Ran cargo test\n   ") && screen.contains("  ok"),
        "{screen}"
    );
}

#[test]
fn a_session_with_no_project_says_so_and_the_box_asks_which() {
    let mut s = sample();
    s.key(Key::Down);
    let screen = text(&s, 110, 30);
    assert!(screen.contains("no project: P") && screen.contains("none yet · P files it"), "{screen}");
    s.projects.known = vec!["atlas".into()];
    s.key(Key::Char('P'));
    let screen = text(&s, 110, 30);
    for want in ["which project is this session of?", "new, as its folder is called", " atlas", "esc leave it"] {
        assert!(screen.contains(want), "{want:?} missing from\n{screen}");
    }
    s.key(Key::Esc);
    s.key(Key::Char('n'));
    let screen = text(&s, 110, 30);
    assert!(screen.contains("project      (none)"), "{screen}");
}

/// The story of the design's page: one agent reported and was asked again, one works and started another, one
/// met a limit, and Claude's own turn is over.
/// However many models there are and however long their names, the effort is in view.
#[test]
fn the_effort_stands_under_any_number_of_models() {
    let (mut s, o) = with_agents();
    let models = (0..30).map(|i| saarthi_core::models::ModelInfo {
        id: format!("claude-opus-{i}-20261201"),
        display_name: format!("Claude Opus {i} with a million tokens of context and more of it"),
        line: "opus".into(),
        efforts: vec!["low".into(), "high".into()],
        context: 0,
    });
    s.live.models.insert("work".into(), models.collect());
    for (w, h) in [(80, 24), (60, 16)] {
        for at in [0, 15, 31] {
            s.mode = Some(Mode::Model { node: "r".into(), session: "s2".into(), at, effort: 0 });
            let said = shown(&s, Some(&o), w, h);
            assert!(said.contains(" effort "), "{w}x{h}, {at}:\n{said}");
        }
    }
}

fn with_agents() -> (State, std::sync::Arc<saarthi_core::opened::OpenedSession>) {
    use saarthi_core::{Agent, AgentState::*, Item, Message, Role, Sender, ToolKind};
    let mut s = sample();
    let item = |seq: u64, role: Role, text: &str| Item {
        id: seq.to_string(),
        seq,
        time_ms: 60_000 + seq as i64 * 1000,
        role,
        text: text.into(),
        ..Default::default()
    };
    let start = |seq: u64, id: &str, text: &str| Item {
        id: id.into(),
        kind: ToolKind::Agent,
        tool: "Agent".into(),
        ..item(seq, Role::Tool, text)
    };
    let told = |seq: u64, from: Sender, report: bool, within: bool, text: &str| Item {
        message: Some(Message { from, agent: "a1".into(), report }),
        within,
        ..item(seq, Role::Message, text)
    };
    let o = saarthi_core::opened::OpenedSession::new("s2".into(), true, None);
    let rows = o.view().push(vec![
        item(1, Role::User, "Uploads must survive a restart."),
        item(2, Role::Assistant, "Three things to find out first."),
        start(3, "t1", "Who calls push"),
        start(4, "t2", "How servers answer"),
        start(5, "t3", "What old files look like"),
        told(
            6,
            Sender::Agent,
            true,
            true,
            "Seven callers.\n\nAll of them push.\n\nNone reads it back.\n\nOne is in a signal handler.",
        ),
        told(7, Sender::Parent, false, true, "Does anything push before the folder exists?"),
        item(8, Role::Assistant, "The queue is on disk."),
    ]);
    s.live.pending.clear();
    s.open("r", "s2", rows as usize);
    let agent = |id: &str, name: &str, call: &str, parent: &str, state| Agent {
        id: id.into(),
        name: name.into(),
        call: call.into(),
        parent: parent.into(),
        state,
        kind: "Explore".into(),
        model: "claude-haiku-5-5".into(),
        started_ms: 60_000,
        since_ms: 162_000,
        steps: 18,
        tokens: 61_000,
        ..Default::default()
    };
    s.heard_of(vec![
        Agent { report: "Seven callers. All of them push.".into(), ..agent("a1", "Who calls push", "t1", "", Done) },
        Agent { doing: "reads docs/tus.md".into(), ..agent("a2", "How servers answer", "t2", "", Working) },
        Agent { error: "You've hit your limit".into(), ..agent("a3", "What old files look like", "t3", "", Limit) },
        Agent { doing: "runs ls".into(), ..agent("a4", "Read the notes", "t9", "a2", Working) },
    ]);
    (s, o)
}

#[test]
fn a_session_s_agents_are_in_its_talk_and_beside_it_while_they_work() {
    let (mut s, o) = with_agents();
    let screen = shown(&s, Some(&o), 120, 44);
    // The talk's half of a line.
    let line = |what: &str| {
        let mut talk = screen.lines().map(|l| l.split('│').next().unwrap_or_default());
        talk.find(|l| l.contains(what)).unwrap_or_else(|| panic!("no {what:?} in\n{screen}")).to_string()
    };
    assert!(line("◦ Who calls push").contains("reported"));
    assert!(line("⊕ How servers answer").contains("works") && line("× What old files").contains("limit reached"));
    assert!(screen.contains("← Who calls push") && screen.contains("→ Who calls push"), "{screen}");
    assert!(screen.contains("Seven callers.") && screen.contains("… 1 more line"), "folded: {screen}");
    assert!(!screen.contains("signal handler"), "{screen}");
    for want in [
        "2 at work",
        "reads docs/tus.md",
        "  ⊕ Read the notes",
        "You've hit your limit",
        "61k tokens",
        "2 agents at work ctrl-a",
        "Seven callers. All of them push.",
    ] {
        assert!(screen.contains(want), "{want:?} missing from\n{screen}");
    }
    // One that has said nothing for long may be over, and is not counted on.
    for a in &mut s.screen.as_mut().unwrap().agents {
        a.silent = true;
    }
    let silent = shown(&s, Some(&o), 120, 44);
    for want in ["2 not heard of", "not heard of since: reads", "2 agents not heard of ctrl-a"] {
        assert!(silent.contains(want), "{want:?} missing from\n{silent}");
    }
    s.screen.as_mut().unwrap().agents.iter_mut().for_each(|a| a.silent = false);
    // Too narrow for the two, the list is a sheet that is asked for.
    let narrow = shown(&s, Some(&o), 80, 40);
    assert!(!narrow.contains("reads docs/tus.md") && narrow.contains("2 agents at work"), "{narrow}");
    s.key(Key::Ctrl('a'));
    let narrow = shown(&s, Some(&o), 80, 40);
    assert!(narrow.contains("── agents ─") && narrow.contains("reads docs/tus.md"), "{narrow}");
}

#[test]
fn a_prompt_that_was_not_taken_has_its_reason_over_it() {
    let (mut s, _) = with_agents();
    let o = saarthi_core::opened::OpenedSession::new("s2".into(), false, None);
    s.paste("fix it");
    let sent = s.key(Key::Enter).unwrap();
    let screen = shown(&s, Some(&o), 100, 24);
    assert!(screen.contains("sending: fix it") && !screen.contains("type a prompt"), "{screen}");
    s.went(&sent, Err("it waits for an answer".into()));
    let screen = shown(&s, Some(&o), 100, 24);
    assert!(screen.contains("not sent: it waits for an answer") && screen.contains("❯ fix it"), "{screen}");
}

#[test]
fn an_agent_s_conversation_is_read_and_the_next_is_a_key_away() {
    let (mut s, _) = with_agents();
    s.paste("and the");
    s.key(Key::Ctrl('a'));
    s.key(Key::Down);
    s.key(Key::Down);
    // Those at work first, the one an agent started under it, then the latest to end.
    let open = s.key(Key::Enter);
    assert!(matches!(&open, Some(Action::OpenAgent { id }) if id == "a1" || id == "a3"), "{open:?}");
    s.open_agent("a2");
    let o = saarthi_core::opened::OpenedSession::of_agent("s2".into(), "a2".into(), false);
    let told = |seq: u64, from, report, text: &str| saarthi_core::Item {
        id: seq.to_string(),
        seq,
        role: saarthi_core::Role::Message,
        text: text.into(),
        message: Some(saarthi_core::Message { from, agent: "a2".into(), report }),
        ..Default::default()
    };
    use saarthi_core::Sender;
    let rows = o.view().push(vec![
        told(1, Sender::Parent, false, "Read the docs first."),
        told(2, Sender::Agent, false, "Two so far."),
        told(3, Sender::Agent, true, "It answers 308."),
    ]);
    s.screen.as_mut().unwrap().rows = rows as usize;
    let screen = shown(&s, Some(&o), 100, 24);
    for want in
        ["How servers answer", "agent of", "Explore · haiku-5-5", "⊕ works", "18 steps", "[ ] the agent before, after"]
    {
        assert!(screen.contains(want), "{want:?} missing from\n{screen}");
    }
    assert!(!screen.contains("type a prompt"), "{screen}");
    // The arrows are the talk's: to the agent, and from it.
    for want in ["→ Claude asked", "← It wrote", "← Its report"] {
        assert!(screen.contains(want), "{want:?} missing from\n{screen}");
    }
    assert_eq!(s.key(Key::Char('x')), None);
    assert_eq!(s.boxed().text, "and the", "nobody writes in it");
    assert_eq!(s.key(Key::Char(']')), Some(Action::OpenAgent { id: "a4".into() }));
    assert_eq!(s.key(Key::Char('[')), None, "it is the first");
    assert_eq!(s.key(Key::Esc), Some(Action::Close));
    s.close_agent();
    assert_eq!(s.boxed().text, "and the", "as it was left");
}

#[test]
fn a_session_whose_agents_work_is_not_called_ready() {
    let (mut s, _) = with_agents();
    s.screen = None;
    let idle = s.live.sessions.values_mut().find(|s| !s.busy).unwrap();
    idle.agents = vec![Default::default(); 2];
    let screen = text(&s, 110, 30);
    assert!(screen.contains("2 agents at work"), "{screen}");
}

/// Every screen the app has, one after the other.
fn each_screen(w: u16, h: u16, mut see: impl FnMut(&ratatui::buffer::Buffer)) {
    let mut look = |s: &State, open: Option<&saarthi_core::opened::OpenedSession>| {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, s, open, None, 10 * 60_000)).unwrap();
        see(t.backend().buffer());
    };
    let mut s = sample();
    for tab in "12345".chars() {
        s.key(Key::Char(tab));
        look(&s, None);
    }
    s.key(Key::Char('1'));
    for sheet in ['a', 'P', 'n', 'f', '?', 'p', 'x'] {
        s.key(Key::Char(sheet));
        look(&s, None);
        s.key(Key::Esc);
    }
    let (mut s, o) = with_agents();
    look(&s, Some(&o));
    s.key(Key::Ctrl('a'));
    look(&s, Some(&o));
}

#[test]
fn no_screen_has_a_colour_the_terminal_has_not_and_the_page_has_no_ground_until_a_theme_is_asked_for() {
    use crate::tui::ask::Told;
    use crate::tui::theme::{Depth, Look, set};
    use ratatui::style::Color;
    let look = |theme: Option<&str>, depth| set(Look::of(theme, true, depth, Told::default()).unwrap());
    let none = |c: Color| c == Color::Reset;
    look(Some("dusk"), Depth::None);
    each_screen(100, 30, |b| assert!(b.content.iter().all(|c| none(c.fg) && none(c.bg)), "NO_COLOR"));
    look(None, Depth::Sixteen);
    let named = |c: Color| !matches!(c, Color::Rgb(..) | Color::Indexed(_));
    each_screen(100, 30, |b| assert!(b.content.iter().all(|c| named(c.fg) && none(c.bg)), "16 colours"));
    look(Some("lac"), Depth::Many);
    let indexed = |c: Color| none(c) || matches!(c, Color::Indexed(16..));
    each_screen(100, 30, |b| assert!(b.content.iter().all(|c| indexed(c.fg) && indexed(c.bg)), "256 colours"));
    look(None, Depth::Full);
    // What is chosen has one; the terminal did not say what its own is.
    each_screen(100, 30, |b| {
        let grounds: std::collections::HashSet<Color> = b.content.iter().map(|c| c.bg).filter(|c| !none(*c)).collect();
        assert!(grounds.len() <= 1, "{grounds:?}");
    });
    look(Some("day"), Depth::Full);
    each_screen(100, 30, |b| assert!(b.content.iter().all(|c| !none(c.bg)), "a theme's ground is under everything"));
}

#[test]
fn a_window_of_any_size_is_drawn_and_the_head_and_the_keys_say_what_matters_most() {
    for (w, h) in [(20, 8), (40, 12), (60, 20), (99, 30), (240, 70)] {
        each_screen(w, h, |_| {});
    }
    let mut s = sample();
    let screen = text(&s, 80, 24);
    let (head, keys) = (screen.lines().next().unwrap(), screen.lines().last().unwrap());
    assert!(head.contains("5 stats") && !head.contains("7700"), "the hub goes first: {head}");
    assert!(keys.contains("⏎ open   a allow, answer   d deny") && keys.ends_with("? keys"), "{keys}");
    s.live.linked = false;
    let screen = text(&s, 60, 24);
    let head = screen.lines().next().unwrap();
    assert!(head.contains("▸1 agents") && head.contains("reconnecting") && !head.contains("history"), "{head}");
    let (s, o) = with_agents();
    let screen = shown(&s, Some(&o), 60, 24);
    let keys = screen.lines().last().unwrap();
    assert!(keys.contains("⏎ send") && keys.contains("? keys") && keys.contains("2 agents at work"), "{keys}");
}

#[test]
fn the_hindi_hangs_from_the_headings_only_where_the_terminal_draws_it() {
    use crate::tui::ask::Told;
    use crate::tui::theme::{Depth, Look, set};
    let hung = |hindi, told| {
        set(Look::of(None, hindi, Depth::Full, Told { hindi: told, ground: None }).unwrap());
        let mut n = 0;
        each_screen(100, 40, |b| {
            n += b.content.iter().filter(|c| c.symbol().starts_with("\x1b]66;")).count();
            let private = |c: &ratatui::buffer::Cell| c.symbol().chars().any(|c| ('\u{e000}'..'\u{f8ff}').contains(&c));
            assert!(!b.content.iter().any(private), "no hook is left");
        });
        n
    };
    assert!(hung(true, true) > 8);
    assert_eq!((hung(false, true), hung(true, false)), (0, 0));
}

/// While the hub is away the machine has no accounts and no statistics to tell of, which is not that there are none.
#[test]
fn what_only_the_hub_has_is_said_to_be_there_while_it_is_away() {
    let mut s = State::new("this machine's node");
    assert!(text(&s, 100, 24).contains("No Claude accounts on the hub"));
    let why = "the hub is away: accounts are its own";
    s.no_accounts = Some(why.into());
    s.stats.error = Some("the hub is away: statistics are its own".into());
    for (tab, says) in [(Tab::Agents, why), (Tab::Accounts, why), (Tab::Stats, "statistics are its own")] {
        s.tab = tab;
        let screen = text(&s, 100, 24);
        assert!(screen.contains(says) && !screen.contains("No Claude accounts"), "{screen}");
    }
}

fn tally(trust: saarthi_core::FolderTrust, hooks: usize) -> saarthi_core::FolderInfo {
    use saarthi_core::{FolderProgram, FolderRuns, RunsKind};
    let set = ".claude/settings.json".to_string();
    let hook = |n: usize| FolderRuns {
        kind: RunsKind::Hook,
        name: "PreToolUse".into(),
        what: if n == 0 { "bin/check".into() } else { format!("bin/hook{n}") },
        file: set.clone(),
        programs: if n == 0 { vec!["bin/check".into()] } else { vec![] },
        new: false,
    };
    saarthi_core::FolderInfo {
        folder: "/home/ank/work/tally".into(),
        trust,
        runs: (0..hooks).map(hook).collect(),
        seen: format!("word{hooks}"),
        programs: vec![FolderProgram {
            path: "bin/check".into(),
            text: "#!/bin/sh\nexit 0 \u{202e}\n".into(),
            lines: 2,
            changed: trust == saarthi_core::FolderTrust::Changed,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A folder is trusted by the word of what was shown, once its end was in view; until then a yes goes on to it. A no never waits.
#[test]
fn a_folder_is_trusted_once_all_of_it_was_in_view() {
    use crate::tui::state::{Action, SETTLES};
    use saarthi_core::{FolderTrust, Unfollowed};
    let mut s = sample();
    let mut node = s.live.nodes["g"].clone();
    node.may_trust = true;
    s.apply(Change::Node { node });
    let u = Unfollowed { folder: "/home/ank/work/tally".into(), changed: false, lacks: vec!["1 hook".into()] };
    let session = SessionInfo { unfollowed: Some(u), ..s.live.sessions["s1"].clone() };
    s.apply(Change::Session { session: session.clone() });
    while s.selected_session().map(|x| x.1).as_deref() != Some("s1") {
        s.key(Key::Down);
    }
    let Some(Action::LookAtFolder { at }) = s.key(Key::Char('T')) else { panic!("{:?}", s.mode()) };
    assert_eq!((&*at.node, &at.cwd), ("g", &session.cwd));
    assert!(text(&s, 100, 30).contains("One moment."));

    // Forty hooks are more than there is room for.
    s.folder_arrived(at.clone(), Ok((tally(FolderTrust::Nobody, 40), false)), None);
    let screen = text(&s, 100, 30);
    for want in [
        "They run as",
        "A hook may also answer",
        "before each call",
        "bin/check",
        "Trust it, once the rest was seen",
        "more lines",
    ] {
        assert!(screen.contains(want), "{want:?} missing\n{screen}");
    }
    assert_eq!(screen.matches("before each call").count(), 1, "said once\n{screen}");
    for _ in 0..12 {
        assert_eq!(s.key(Key::Char('2')), None);
        text(&s, 100, 30);
    }
    assert!(text(&s, 100, 30).contains("Trust it, from the next start"));
    std::thread::sleep(SETTLES);
    assert_eq!(s.key(Key::Char('2')), Some(Action::TrustFolder { at: at.clone(), seen: "word40".into() }));

    // It was another by then: that is shown, nothing of it counts as seen, and nothing was trusted.
    s.folder_arrived(at.clone(), Ok((tally(FolderTrust::Nobody, 41), true)), Some(true));
    let screen = text(&s, 100, 30);
    assert!(screen.contains("It changed while you looked") && screen.contains("once the rest was seen"), "{screen}");
    assert!(!s.is_trusted("s1"));
    // Taken, it is over, and what runs says that it goes on as it began.
    s.folder_arrived(at.clone(), Ok((tally(FolderTrust::Given, 41), false)), Some(true));
    assert_eq!(s.mode(), &Mode::Normal);
    assert!(s.is_trusted("s1") && text(&s, 160, 40).contains("trusted, from its next start"));

    // Taking it back asks once more, and a no leaves it.
    s.key(Key::Char('T'));
    s.folder_arrived(at.clone(), Ok((tally(FolderTrust::Given, 1), false)), None);
    text(&s, 100, 30);
    assert_eq!(s.key(Key::Char('2')), None);
    assert!(text(&s, 100, 30).contains("once more does it"));
    assert_eq!(s.key(Key::Char('2')), Some(Action::TrustFolder { at, seen: String::new() }));
    s.key(Key::Esc);
    assert_eq!(s.mode(), &Mode::Normal);
}

#[test]
fn what_changed_is_first_and_its_program_can_be_read() {
    use saarthi_core::FolderTrust;
    let mut s = sample();
    let mut node = s.live.nodes["g"].clone();
    (node.may_trust, node.spawn_roots) = (true, vec!["/home/ank/work".into()]);
    s.apply(Change::Node { node });
    // From the form of a new session, to which it goes back.
    let Some(crate::tui::state::Action::LookAtFolder { at }) = s.key(Key::Char('n')) else { panic!("{:?}", s.mode()) };
    let none = saarthi_core::FolderInfo { trust: FolderTrust::Nobody, ..Default::default() };
    s.folder_arrived(at.clone(), Ok((none, false)), None);
    assert!(!text(&s, 100, 40).contains("settings"), "a folder that brings nothing is not spoken of");
    s.folder_arrived(at.clone(), Ok((tally(FolderTrust::Changed, 3), false)), None);
    let screen = text(&s, 100, 40);
    assert!(screen.contains("its settings changed: left out · ctrl-s shows them"), "{screen}");
    s.key(Key::Ctrl('s'));
    s.folder_arrived(at, Ok((tally(FolderTrust::Changed, 3), false)), None);
    let screen = text(&s, 100, 40);
    for want in [
        "has changed. Trust it?",
        "r reads bin/check: changed, 2 lines",
        "the rest, as it was trusted: 2, o shows them",
    ] {
        assert!(screen.contains(want), "{want:?} missing\n{screen}");
    }
    assert!(!screen.contains("bin/hook1"));
    s.key(Key::Char('o'));
    assert!(text(&s, 100, 40).contains("bin/hook1"));
    s.key(Key::Char('r'));
    let screen = text(&s, 100, 40);
    assert!(screen.contains("1 #!/bin/sh") && screen.contains("2 exit 0 \\u{202e}"), "{screen}");
    assert!(screen.contains("What it calls in its turn is not shown."), "{screen}");
    s.key(Key::Esc);
    s.key(Key::Esc);
    assert!(matches!(s.mode(), Mode::New(_)), "{:?}", s.mode());
}

/// Of a file whose path is too long for the row its end is there, and the row does not have all of it.
#[test]
fn a_request_for_a_long_path_shows_its_end() {
    let mut s = sample();
    let edit = saarthi_core::PendingInfo {
        id: "e".into(),
        tool_name: "Edit".into(),
        kind: saarthi_core::ToolKind::Edit,
        summary: format!("/home/ank/{}queue.rs", "deep/".repeat(30)),
        change: Some("- a\n+ b".into()),
        ..s.live.pending[0].clone()
    };
    s.apply(Change::PendingOpened { pending: edit });
    let screen = text(&s, 100, 40);
    let row = screen.lines().find(|l| l.contains("allow Edit, 2 lines")).unwrap_or_else(|| panic!("{screen}"));
    assert!(row.contains("…") && row.contains("deep/queue.rs"), "{row}");
}

/// Of a folder that nobody can trust it is said why, and no key trusts it.
#[test]
fn a_folder_that_nobody_can_trust_is_only_left_out() {
    use crate::tui::state::Action;
    let mut s = sample();
    while s.selected_session().map(|x| x.1).as_deref() != Some("s1") {
        s.key(Key::Down);
    }
    let Some(Action::LookAtFolder { at }) = s.key(Key::Char('T')) else { panic!("{:?}", s.mode()) };
    let why = saarthi_core::FolderRuns {
        kind: saarthi_core::RunsKind::File,
        name: "more in it than can be looked through".into(),
        ..Default::default()
    };
    let folder = saarthi_core::FolderInfo {
        folder: "/home/ank/work/tally".into(),
        trust: saarthi_core::FolderTrust::Nobody,
        runs: vec![why],
        ..Default::default()
    };
    s.folder_arrived(at, Ok((folder, false)), None);
    let screen = text(&s, 100, 30);
    assert!(screen.contains("Nobody can trust this folder: there is more in it"), "{screen}");
    assert!(screen.contains("Leave it out") && !screen.contains("Trust it"), "{screen}");
    assert_eq!((s.key(Key::Down), s.key(Key::Char('2'))), (None, None));
    assert_eq!((s.key(Key::Enter), s.mode()), (None, &Mode::Normal));
}

/// Why a folder cannot be seen stands in its place: that this client may not, or that the hub is older.
#[test]
fn who_may_not_trust_a_folder_is_told() {
    use crate::tui::state::Action;
    let mut s = sample();
    while s.selected_session().map(|x| x.1).as_deref() != Some("s1") {
        s.key(Key::Down);
    }
    let Some(Action::LookAtFolder { at }) = s.key(Key::Char('T')) else { panic!("{:?}", s.mode()) };
    s.folder_arrived(at, Err(saarthi_core::folders::MAY_NOT_TRUST.into()), None);
    let screen = text(&s, 100, 30);
    assert!(screen.contains("machine's own client never may") && screen.contains("on your phone"), "{screen}");
    s.key(Key::Esc);
    assert_eq!(s.mode(), &Mode::Normal);
}
