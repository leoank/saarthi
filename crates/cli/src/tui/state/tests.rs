use std::time::Instant;

use saarthi_core::lists::pending_line;
use saarthi_core::models::ModelList;
use saarthi_core::{BackgroundTask, Caps, ClaudeTokenInfo, HistoryItem, HistoryPage, NodeInfo, PendingInfo};

use super::history::Listed;
use super::input::parse_labels;
use super::screen::SETTLES;
use super::*;

fn node(id: &str, connected: bool) -> NodeInfo {
    NodeInfo {
        id: id.into(),
        name: format!("{id}-name"),
        connected,
        spawn_roots: vec!["/w".into()],
        ..Default::default()
    }
}

fn session(node: &str, id: &str, started_ms: i64) -> SessionInfo {
    SessionInfo {
        id: id.into(),
        node_id: node.into(),
        cwd: format!("/w/{id}"),
        started_ms,
        caps: caps(true),
        ..Default::default()
    }
}

/// What a session at a terminal can do, under `saarthi run` or not.
fn caps(wrapped: bool) -> Caps {
    let modes = ["default", "acceptEdits", "plan", "auto", "bypassPermissions"].map(String::from).to_vec();
    let all = Caps { interrupt: true, modes, models: true, dialogs: true, resume: true, fork: true, agents: true };
    if wrapped { all } else { Caps { resume: true, fork: true, agents: true, ..Default::default() } }
}

fn pending(id: &str, input: &str) -> PendingInfo {
    let questions = saarthi_core::lists::questions_of(input);
    let command = serde_json::from_str::<serde_json::Value>(input).unwrap()["command"].as_str().map(String::from);
    PendingInfo {
        node_id: "a".into(),
        id: id.into(),
        session_id: "s1".into(),
        tool_name: "Bash".into(),
        kind: saarthi_core::ToolKind::Shell,
        summary: command.unwrap_or_default(),
        tool_input_json: input.into(),
        question: !questions.is_empty(),
        questions,
        created_ms: 1,
        ..Default::default()
    }
}

impl State {
    fn told(&mut self, sessions: impl IntoIterator<Item = SessionInfo>) {
        sessions.into_iter().for_each(|session| self.apply(Change::Session { session }));
    }

    fn live(&mut self, session: &str) -> &mut SessionInfo {
        self.live.sessions.get_mut(session).unwrap()
    }
}

fn state() -> State {
    let mut s = State::new("http://hub");
    [node("a", true), node("b", false)].into_iter().for_each(|node| s.apply(Change::Node { node }));
    s.told([session("a", "s1", 1), session("a", "s2", 2), session("b", "s3", 3)]);
    s
}

/// The person moves the cursor there.
fn goes_to(s: &mut State, row: usize) {
    (s.row, s.slipped) = (row, None);
}

/// A draft of a session on `a`, or with none of the new-session form.
fn typed(session: &str, text: &str, updated_ms: i64) -> saarthi_core::DraftInfo {
    let node_id = if session.is_empty() { String::new() } else { "a".into() };
    let (text, by) = (text.into(), "client:phone".into());
    saarthi_core::DraftInfo { node_id, session_id: session.into(), text, updated_ms, by }
}

#[test]
fn the_agents_list_has_what_waits_first_then_working_then_ready_and_tabs_switch() {
    let mut s = state();
    let mut working = session("a", "s1", 1);
    working.busy = true;
    s.told([working]);
    assert_eq!(
        s.rows(),
        [
            Row::Section("working", 1),
            Row::Session("a".into(), "s1".into()),
            Row::Section("ready", 2),
            Row::Session("b".into(), "s3".into()),
            Row::Session("a".into(), "s2".into()),
        ]
    );
    assert_eq!(s.row, 1, "never on a heading");
    s.key(Key::Down);
    assert_eq!(s.row, 3, "over the heading");
    s.apply(Change::PendingOpened { pending: pending("p1", r#"{"command":"ls"}"#) });
    assert_eq!(s.rows()[..2], [Row::Section("waiting for you", 1), Row::Waiting("a".into(), "p1".into())]);
    s.row = 1;
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Open { node: "a".into(), session: "s1".into() }),
        "a request opens its session"
    );
    s.key(Key::Char('3'));
    assert_eq!(s.tab, Tab::Machines);
    s.key(Key::Tab);
    assert_eq!(s.tab, Tab::Accounts);
    s.key(Key::Tab);
    assert_eq!(s.tab, Tab::Stats);
    s.key(Key::Tab);
    assert_eq!(s.tab, Tab::Agents);
}

#[test]
fn updates_add_end_and_close() {
    let mut s = state();
    let mut ended = session("a", "s1", 1);
    ended.ended_ms = Some(5);
    s.told([ended]);
    assert!(!s.live.sessions.contains_key("s1"));
    s.apply(Change::PendingOpened { pending: pending("p1", r#"{"command":"ls -la\nmore"}"#) });
    assert_eq!(s.waiting_for("s1"), 1);
    assert_eq!(pending_line(&s.live.pending[0]), "Bash, 2 lines  ls -la");
    s.apply(Change::PendingClosed { pending_id: "p1".into() });
    assert!(s.live.pending.is_empty());
}

#[test]
fn a_session_takes_a_prompt_an_interrupt_and_a_confirmed_kill() {
    let mut s = state();
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), Some(Action::Open { node: "a".into(), session: "s2".into() }));
    assert_eq!(s.key(Key::Char('p')), None);
    for c in "go on".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Prompt { node: "a".into(), session: "s2".into(), text: "go on".into() })
    );
    assert_eq!(s.key(Key::Char('i')), Some(Action::Interrupt { node: "a".into(), session: "s2".into() }));
    assert_eq!(s.key(Key::Char('x')), None);
    assert_eq!(s.key(Key::Char('n')), None, "anything but y cancels");
    assert_eq!(s.mode(), &Mode::Normal);
    s.key(Key::Char('x'));
    assert_eq!(s.key(Key::Char('y')), Some(Action::Kill { node: "a".into(), session: "s2".into() }));
}

#[test]
fn an_open_session_follows_its_end_scrolls_back_and_keeps_its_row_as_older_rows_come() {
    let mut s = state();
    s.open("a", "s2", 30);
    assert_eq!(s.screen.as_ref().map(|sc| (sc.cursor, sc.follow)), Some((29, true)));
    s.rows_changed(32, 0);
    assert_eq!(s.screen.as_ref().unwrap().cursor, 31, "following the end");
    s.key(Key::Up);
    s.key(Key::PageUp);
    let sc = s.screen.as_ref().unwrap();
    assert_eq!((sc.cursor, sc.follow), (20, false));
    // a row taller than the window scrolls line by line before the cursor moves on
    sc.below.set(true);
    s.key(Key::Down);
    let sc = s.screen.as_ref().unwrap();
    assert_eq!((sc.cursor, sc.scroll.get()), (20, 1));
    sc.below.set(false);
    sc.above.set(true);
    s.key(Key::Up);
    assert_eq!(s.screen.as_ref().unwrap().scroll.get(), 0);
    s.screen.as_ref().unwrap().above.set(false);
    // older rows come in above: the cursor stays on its row
    s.rows_changed(42, 10);
    assert_eq!(s.screen.as_ref().unwrap().cursor, 30);
    // with the box empty Enter folds or opens the row; typed, it sends
    assert_eq!(s.key(Key::Enter), Some(Action::Activate { row: 30 }));
    assert_eq!(s.key(Key::Ctrl('n')), Some(Action::JumpPrompt { forward: true }));
    assert_eq!(s.key(Key::Home), Some(Action::Older));
    // drafts (item 7): what is typed is kept on the hub once typing pauses; a change made
    // elsewhere replaces the box, but not just after typing here; ctrl-e edits in $EDITOR
    s.key(Key::Char('d'));
    let edited = now_ms();
    let key: DraftKey = ("a".into(), "s2".into());
    assert_eq!(s.draft_to_save(edited + 100), None, "still typing");
    assert_eq!(s.draft_to_save(edited + 600), Some((key.clone(), "d".into())));
    assert_eq!(s.draft_to_save(edited + 5_000), None, "on its way");
    s.draft(&key).saved(Some(5), edited);
    assert_eq!(s.draft_to_save(edited + 5_000), None, "kept already");
    let elsewhere = |text: &str, updated_ms| typed("s2", text, updated_ms);
    s.apply_draft(elsewhere("from before", 4), None);
    assert_eq!(s.boxed().text, "d", "an older word");
    s.apply_draft(elsewhere("from the phone", 6), None);
    assert_eq!(s.boxed().text, "from the phone");
    assert_eq!(s.draft_to_save(edited + 10_000), None, "what the hub has");
    assert_eq!(s.key(Key::Ctrl('e')), Some(Action::EditDraft));
    // copying takes ctrl here: letters go into the box (item 13)
    let row = s.screen.as_ref().unwrap().cursor;
    assert_eq!(s.key(Key::Ctrl('y')), Some(Action::CopyRow { row }));
    assert_eq!(s.key(Key::Ctrl('v')), Some(Action::ViewRow { row }));
    s.key(Key::Ctrl('l'));
    assert!(s.boxed().text.is_empty());
    assert_eq!(s.draft_to_save(now_ms() + 600), Some((key.clone(), String::new())));
    s.draft(&key).saved(Some(7), edited);
    // ? with the box empty shows the keys (item 6); scrolls; esc closes
    assert_eq!(s.key(Key::Char('?')), None);
    assert_eq!(s.mode(), &Mode::Help { scroll: 0 });
    s.key(Key::Down);
    s.key(Key::PageDown);
    assert_eq!(s.mode(), &Mode::Help { scroll: 1 + PAGE_ROWS as u16 });
    s.key(Key::Esc);
    assert_eq!(s.mode(), &Mode::Normal);
    for k in [Key::Char('h'), Key::Char('i'), Key::Ctrl('j'), Key::Char('x')] {
        assert_eq!(s.key(k), None, "typing");
    }
    // with text in the box, ? is typed
    s.key(Key::Char('?'));
    assert_eq!(s.mode(), &Mode::Normal);
    s.key(Key::Backspace);
    assert_eq!(s.boxed().text, "hi\nx");
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Prompt { node: "a".into(), session: "s2".into(), text: "hi\nx".into() })
    );
    s.draft(&key).taken();
    assert!(s.screen.as_ref().unwrap().follow, "sending goes back to the end");
    // the model, picked from a list starting at the one in use
    s.screen.as_mut().unwrap().model = Some(("Sonnet 5.5".into(), "high".into()));
    let sheet = |at, effort| Mode::Model {
        node: "a".into(),
        session: "s2".into(),
        at,
        effort,
        typed: String::new(),
        modes: None,
    };
    s.key(Key::Ctrl('o'));
    models_come(&mut s, Vec::new());
    assert_eq!(s.mode(), &sheet(2, 2));
    s.key(Key::Up);
    // and its effort, ←→ (item 29)
    s.key(Key::Right);
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::SetModel { node: "a".into(), session: "s2".into(), model: "opus".into(), effort: "xhigh".into() })
    );
    // with the account's list from the hub (ADR-0093): the aliases, then each model,
    // starting at the one in use, and only the efforts it takes
    let m = |id: &str, name: &str, line: &str, efforts: &[&str]| saarthi_core::models::ModelInfo {
        id: id.into(),
        display_name: name.into(),
        line: line.into(),
        efforts: efforts.iter().map(|e| e.to_string()).collect(),
        context: 0,
    };
    let all = ["low", "medium", "high", "xhigh", "max"];
    let list = vec![
        m("claude-opus-5-6", "Claude Opus 5.6", "opus", &all),
        m("claude-sonnet-5-6", "Claude Sonnet 5.6", "sonnet", &all),
        m("claude-sonnet-4-6", "Claude Sonnet 4.6", "sonnet", &["low", "medium", "high", "max"]),
    ];
    s.screen.as_mut().unwrap().model = Some(("Sonnet 5.6".into(), "max".into()));
    assert_eq!(s.models_to_ask(), None);
    s.key(Key::Ctrl('o'));
    models_come(&mut s, list);
    // opus, sonnet, then Opus 5.6, Sonnet 5.6, Sonnet 4.6
    assert_eq!(s.mode(), &sheet(3, 4));
    s.key(Key::Down);
    assert_eq!(s.mode(), &sheet(4, 3), "the effort within those it takes");
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::SetModel {
            node: "a".into(),
            session: "s2".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "max".into()
        })
    );
    // another of the hub's accounts, starting at the one it runs under (ADR-0086)
    assert_eq!(s.key(Key::Ctrl('t')), None);
    assert!(s.status.as_ref().unwrap().0.contains("own login"), "{:?}", s.status);
    s.live("s2").claude_token = "work".into();
    s.live.accounts = ["personal", "work"].map(|n| ClaudeTokenInfo { name: n.into(), ..Default::default() }).to_vec();
    s.key(Key::Ctrl('t'));
    assert_eq!(s.mode(), &Mode::Account { node: "a".into(), session: "s2".into(), at: 1 });
    s.key(Key::Up);
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::SwitchAccount { node: "a".into(), session: "s2".into(), account: "personal".into() })
    );
    // a queued prompt sent now or dropped
    assert_eq!(s.key(Key::Ctrl('u')), None, "nothing queued");
    s.screen.as_mut().unwrap().queued = vec![("q1".into(), "later".into())];
    assert_eq!(
        s.key(Key::Ctrl('k')),
        Some(Action::Unqueue { node: "a".into(), session: "s2".into(), id: "q1".into(), send: false })
    );
    assert_eq!(s.key(Key::Ctrl('c')), Some(Action::Interrupt { node: "a".into(), session: "s2".into() }));
    // Tab takes the suggested next prompt into the empty box
    s.live("s2").prompt_suggestion = "commit this".into();
    assert_eq!(s.key(Key::Tab), None);
    assert_eq!(s.boxed().text, "commit this");
    s.key(Key::Esc);
    // Shift+Tab: the next mode in Claude Code's cycle, once the session's mode is known
    assert_eq!(s.key(Key::BackTab), None, "not known yet");
    s.live("s2").permission_mode = "plan".into();
    assert_eq!(
        s.key(Key::BackTab),
        Some(Action::SetPermissionMode { node: "a".into(), session: "s2".into(), mode: "auto".into() })
    );
    // ctrl-o has under the models each mode that it can be switched to; bypass, where it can, is asked for once more, and
    // shift+tab leaves it out
    assert_eq!(s.models_to_ask(), None);
    s.key(Key::Ctrl('o'));
    models_come(&mut s, Vec::new());
    let modes = |s: &State| match s.mode() {
        Mode::Model { modes, .. } => *modes,
        m => panic!("{m:?}"),
    };
    assert_eq!(modes(&s), None, "at the model");
    for _ in 0..9 {
        s.key(Key::Down);
    }
    assert!(modes(&s).is_some_and(|m| m.0 > 0));
    for _ in 0..9 {
        s.key(Key::Up);
    }
    assert_eq!(modes(&s), None);
    s.key(Key::Esc);
    let before = s.live("s2").caps.modes.clone();
    s.live("s2").caps.modes = ["default", "acceptEdits", "bypassPermissions"].map(String::from).to_vec();
    let bypass = "bypassPermissions".to_string();
    s.live("s2").permission_mode = bypass.clone();
    assert_eq!(s.key(Key::BackTab), None);
    assert_eq!(modes(&s), Some((2, false)), "from bypass one picks where to");
    assert_eq!(s.key(Key::Enter), None);
    assert_eq!(modes(&s), Some((2, true)));
    s.key(Key::Enter);
    assert_eq!(modes(&s), Some((2, false)), "an enter too many does nothing");
    s.key(Key::Enter);
    let set = |mode: &str| Action::SetPermissionMode { node: "a".into(), session: "s2".into(), mode: mode.into() };
    assert_eq!(s.key(Key::Char('y')), Some(set(&bypass)));
    s.key(Key::BackTab);
    s.key(Key::Up);
    assert_eq!(s.key(Key::Enter), Some(set("acceptEdits")));
    // Where only the mode can be changed the sheet is of that; where neither can, it says so.
    s.live("s2").caps.models = false;
    s.key(Key::Ctrl('o'));
    assert!(modes(&s).is_some());
    assert_eq!(s.models_to_ask(), None);
    s.key(Key::Esc);
    s.live("s2").caps.modes.clear();
    s.key(Key::Ctrl('o'));
    assert_eq!(s.mode(), &Mode::Normal);
    s.live("s2").caps.models = true;
    for key in ['d', 'z'] {
        assert_eq!(s.key(Key::Ctrl(key)), None, "nothing in a session");
        assert_eq!(s.mode(), &Mode::Normal);
    }
    s.live("s2").caps.modes = before;
    s.live("s2").permission_mode = "plan".into();
    // ctrl-b: its background shells, one's output fetched and shown, a running one stopped
    assert_eq!(s.key(Key::Ctrl('b')), None, "none");
    assert_eq!(s.mode(), &Mode::Normal);
    let shell = |id: &str, status: &str| BackgroundTask {
        id: id.into(),
        status: status.into(),
        kind: "shell".into(),
        ..Default::default()
    };
    s.live("s2").background_tasks = vec![shell("b1", "completed"), shell("b2", "running")];
    s.key(Key::Ctrl('b'));
    // the running one first (item 8); it is stopped after a y alone
    let (a, s2, b2) = ("a".to_string(), "s2".to_string(), "b2".to_string());
    s.key(Key::Char('s'));
    assert!(matches!(s.mode(), Mode::StopShell { .. }));
    assert_eq!(s.key(Key::Enter), None);
    let list = |at| Mode::Tasks { node: "a".into(), session: "s2".into(), at };
    assert_eq!(s.mode(), &list(0));
    s.key(Key::Char('s'));
    assert_eq!(
        s.key(Key::Char('y')),
        Some(Action::StopTask { node: a.clone(), session: s2.clone(), task: b2.clone() })
    );
    s.key(Key::Down);
    s.key(Key::Char('s'));
    assert_eq!(s.mode(), &list(1), "an ended one is not stopped");
    s.key(Key::Esc);
    // ctrl-l clears what is typed; esc goes back with it kept, sent to the hub at once
    s.key(Key::Char('z'));
    assert_eq!(s.key(Key::Ctrl('l')), None);
    assert!(s.boxed().text.is_empty());
    s.key(Key::Char('y'));
    assert_eq!(s.key(Key::Esc), Some(Action::Close));
    assert_eq!(s.boxed().text, "y");
    s.screen = None;
    assert_eq!(s.draft_to_save(now_ms() + 600).expect("not yet on the hub").1, "y");
}

#[test]
fn stats_load_on_first_showing_and_change_grouping_and_period_and_labels_are_typed() {
    let mut s = state();
    assert_eq!(s.key(Key::Char('5')), Some(Action::StatsLoad));
    assert_eq!((s.stats.by, s.stats.range), (0, 1), "by project over 30 days");
    assert_eq!(s.key(Key::Char('4')), None);
    assert_eq!(s.key(Key::Char('5')), None, "asked once");
    assert_eq!(s.key(Key::Char('g')), Some(Action::StatsLoad));
    assert_eq!(s.key(Key::Char('t')), Some(Action::StatsLoad));
    assert_eq!((STATS_BY[s.stats.by], STATS_RANGE[s.stats.range].0), ("account", "90 days"));
    assert_eq!(s.key(Key::Char('r')), Some(Action::StatsLoad));
    // labels on a session of the Agents tab
    s.key(Key::Char('1'));
    let (at, session) = s.selected_session().unwrap();
    assert_eq!(s.key(Key::Char('L')), None);
    for c in "project=app -job".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::SetLabels {
            node: at,
            session,
            set: vec![("project".into(), "app".into())],
            remove: vec!["job".into()]
        })
    );
    assert!(parse_labels("oops").is_err());
    // the new-session form starts from this person's draft, and keeps what is typed
    s.live.nodes.insert("a".into(), node("a", true));
    s.apply_draft(typed("", "plan the release", 1), None);
    s.key(Key::Char('n'));
    let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
    assert_eq!(f.prompt, "plan the release");
    s.key(Key::Down);
    s.key(Key::Char('!'));
    assert_eq!(s.draft_to_save(now_ms() + 600), Some((DraftKey::default(), "plan the release!".into())));
    s.key(Key::Esc);
    // v hides the preview pane, and shows it again (item 5)
    assert!(!s.no_preview);
    assert_eq!(s.key(Key::Char('v')), None);
    assert!(s.no_preview);
    s.key(Key::Char('v'));
    assert!(!s.no_preview);
}

/// What a choice in the history's filter would give is the hub's number, and none where it did not say it.
#[test]
fn the_history_s_filter_says_what_each_choice_would_give() {
    let mut s = state();
    s.key(Key::Char('2'));
    let kept = |s: &State, field, value: &str| s.history_kept(field, value);
    assert_eq!(kept(&s, 0, "a"), None, "a hub that does not count");
    let of = |value: &str, sessions| saarthi_core::LabelValue { value: value.into(), sessions };
    let projects = saarthi_core::LabelCounts { key: "project".into(), values: vec![of("quill", 4)], without: 3 };
    s.history.counts = Some(saarthi_core::SessionCounts {
        total: 7,
        nodes: vec![of("a", 7), of("b", 2)],
        launchers: vec![of("client:phone", 4), of("client:desk", 2), of("node:a", 1)],
        labels: vec![projects],
        ..Default::default()
    });
    let said =
        [(0, "", 9), (0, "b", 2), (0, "gone", 0), (1, "", 7), (1, "client:", 6), (3, "", 7), (3, "project=quill", 4)];
    for (field, value, n) in said {
        assert_eq!(kept(&s, field, value), Some(n), "{field} {value}");
    }
    assert_eq!(kept(&s, 2, "quill"), None, "the hub knows no repository as it is kept here");
    assert_eq!(kept(&s, 3, "job=1"), None, "a key that was not asked for");
    // Another label would take this one's place, and the hub counted with it.
    s.history.filter.labels = [("job".to_string(), "1".to_string())].into();
    assert_eq!(kept(&s, 3, "project=quill"), None);
    s.history.filter = SessionsFilter { repo: "quill".into(), ..Default::default() };
    assert_eq!(kept(&s, 0, "a"), None, "what is kept here alone is counted by nobody");
    // One that would leave nothing is not set.
    s.history.filter = SessionsFilter::default();
    s.history.counts.as_mut().unwrap().nodes = vec![];
    s.key(Key::Char('f'));
    s.key(Key::Enter);
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), None);
    assert!(s.history.filter.node_id.is_empty());
}

#[test]
fn history_lists_by_day_searches_pages_and_resumes_or_deletes_an_ended_session() {
    let mut s = state();
    assert_eq!(s.key(Key::Char('2')), Some(Action::HistoryLoad { more: false }));
    assert_eq!(s.key(Key::Char('1')), None);
    assert_eq!(s.key(Key::Char('2')), None, "asked once");
    let item = |id: &str, ended: bool, at: i64| {
        let session = saarthi_core::SessionInfo {
            node_id: "a".into(),
            id: id.into(),
            cwd: "/w/repo".into(),
            started_ms: at,
            ended_ms: ended.then_some(at + 1),
            caps: saarthi_core::Caps { resume: true, fork: true, ..Default::default() },
            ..Default::default()
        };
        HistoryItem { session, title: String::new(), input_tokens: 0, output_tokens: 0, cost_usd: 0.0, messages: 0 }
    };
    let items = (0..50).map(|i| item(&format!("s{i}"), i > 0, 1_000_000 - i)).collect();
    s.history_page(HistoryPage { items, next: "more".into() }, false);
    assert_eq!(
        s.listed()[0],
        Listed {
            node: "a".into(),
            session: "s0".into(),
            ended: false,
            cwd: "/w/repo".into(),
            resume: true,
            fork: true
        }
    );
    // the running one is neither resumed nor deleted
    assert_eq!(s.key(Key::Char('R')), None);
    assert_eq!(s.key(Key::Char('D')), None);
    s.key(Key::Down);
    assert_eq!(s.key(Key::Char('R')), None);
    assert!(matches!(s.mode(), Mode::Resume { session, .. } if session == "s1"));
    s.key(Key::Right);
    s.key(Key::Char('g'));
    s.key(Key::Char('o'));
    s.live.accounts = vec![ClaudeTokenInfo { name: "work".into(), ..Default::default() }];
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Resume {
            node: "a".into(),
            session: "s1".into(),
            prompt: "go".into(),
            account: Some("work".into())
        })
    );
    assert_eq!(s.key(Key::Char('D')), None);
    assert_eq!(s.key(Key::Char('y')), Some(Action::DeleteSession { node: "a".into(), session: "s1".into() }));
    assert_eq!(s.key(Key::Enter), Some(Action::Open { node: "a".into(), session: "s1".into() }));
    // F forks it (ADR-0087): onto its own machine in its own directory, or onto another in a
    // directory of the same name under that machine's root; it runs as it ran
    s.live.nodes.insert("a".into(), node("a", true));
    s.live.nodes.insert("b".into(), NodeInfo { spawn_roots: vec!["/home/b".into()], ..node("b", true) });
    assert_eq!(s.key(Key::Char('F')), None);
    let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
    assert_eq!((f.cwd.as_str(), f.fork.as_ref().map(|o| o.session.as_str())), ("/w/repo", Some("s1")));
    s.key(Key::Right);
    let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
    assert_eq!(f.cwd, "/home/b/repo");
    for k in [Key::Tab, Key::Tab, Key::Char('h'), Key::Char('i')] {
        s.key(k);
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Fork {
            node: "a".into(),
            session: "s1".into(),
            to: "b".into(),
            cwd: "/home/b/repo".into(),
            prompt: "hi".into(),
            model: String::new(),
            token: None
        })
    );
    // the History filter (item 9): a machine asks the hub again; a repository keeps to
    // what is loaded, at once
    assert_eq!(s.key(Key::Char('f')), None);
    assert_eq!(s.mode(), &Mode::Filter { field: 0, history: true, pick: None });
    s.key(Key::Enter);
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), Some(Action::HistoryLoad { more: false }));
    assert_eq!(s.history.filter.node_id, "a");
    let before = s.listed().len();
    s.key(Key::Down);
    s.key(Key::Down);
    s.key(Key::Enter);
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), None, "the repository asks nothing");
    assert!(!s.history.filter.repo.is_empty());
    assert!(s.listed().len() <= before);
    assert_eq!(s.key(Key::Char('c')), Some(Action::HistoryLoad { more: false }));
    assert_eq!(s.history.filter, SessionsFilter::default());
    assert_eq!(s.listed().len(), before);
    s.key(Key::Esc);
    // at the end, ↓ asks for the next page
    s.key(Key::End);
    for _ in 0..60 {
        s.key(Key::Down);
    }
    assert_eq!(s.history.row, 49);
    assert_eq!(s.key(Key::Down), Some(Action::HistoryLoad { more: true }));
    // a search, and esc back to the pages
    assert_eq!(s.key(Key::Char('/')), None);
    for c in "fix".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(s.key(Key::Enter), Some(Action::Search { query: "fix".into() }));
    s.history.query = "fix".into();
    s.key(Key::Esc);
    assert!(s.history.query.is_empty());
    // a prompt typed in an open ended session resumes it
    s.open("a", "s9", 4);
    for c in "more".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Resume { node: "a".into(), session: "s9".into(), prompt: "more".into(), account: None })
    );
}

#[test]
fn machines_show_health_switch_keep_awake_and_take_a_default_account_and_accounts_change() {
    let mut s = state();
    s.live.accounts = vec![ClaudeTokenInfo {
        name: "work".into(),
        default_model: "opus".into(),
        can_set: true,
        ..Default::default()
    }];
    s.key(Key::Char('3'));
    assert_eq!(s.key(Key::Enter), Some(Action::Health { node: "a".into() }));
    assert_eq!(s.key(Key::Down), Some(Action::Health { node: "b".into() }), "its health the first time");
    s.health.insert(
        "b".into(),
        vec![HealthPoint {
            time_ms: 1,
            metrics: vec![saarthi_core::MetricValue { name: "node.keep_awake_enabled".into(), value: 1.0 }],
        }],
    );
    assert_eq!(s.key(Key::Char('w')), Some(Action::SetKeepAwake { node: "b".into(), on: false }));
    s.key(Key::Char('a'));
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), Some(Action::SetDefaultAccount { node: "b".into(), name: String::new() }));
    s.key(Key::Char('4'));
    s.key(Key::Char('m'));
    assert_eq!(s.mode(), &Mode::AccountModel { name: "work".into(), at: 2 });
    s.key(Key::Up);
    s.key(Key::Up);
    assert_eq!(s.key(Key::Enter), Some(Action::SetAccountModel { name: "work".into(), model: String::new() }));
    s.key(Key::Char('e'));
    for c in "2027-01-31".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(s.key(Key::Enter), Some(Action::SetExpiry { name: "work".into(), expires_ms: 1_801_353_600_000 }));
    s.key(Key::Char('e'));
    s.key(Key::Char('x'));
    assert_eq!(s.key(Key::Enter), None, "not a day: it stays open");
}

#[test]
fn the_agents_tab_is_filtered_by_machine_launcher_repository_and_label() {
    let mut s = state();
    s.you = "client:ctl".into();
    s.live("s1").launched_by = "client:ctl".into();
    s.live("s2").labels.insert("job".into(), "7".into());
    let shown = |s: &State| {
        s.rows()
            .iter()
            .filter_map(|r| if let Row::Session(_, id) = r { Some(id.clone()) } else { None })
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&s).len(), 3);
    assert_eq!(s.key(Key::Char('f')), None);
    // the machine, picked from its list (item 14): "any" first, then a and b
    s.key(Key::Enter);
    assert!(matches!(s.mode(), Mode::Filter { pick: Some(_), .. }));
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), Some(Action::FilterChanged));
    assert_eq!(shown(&s), ["s2", "s1"]);
    assert_eq!(s.filter_choices(0)[1].2, 2, "a keeps two");
    assert_eq!(s.mode(), &Mode::Filter { field: 0, history: false, pick: None });
    s.key(Key::Backspace);
    assert_eq!(s.filter.node_id, "");
    // launched by you, found by typing
    s.key(Key::Down);
    s.key(Key::Enter);
    for c in "YO".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(s.picked(1, false, "YO")[0].0, saarthi_core::lists::YOU, "you first, then this client's own launcher");
    s.key(Key::Enter);
    assert_eq!(s.filter.launcher, "you");
    assert_eq!(shown(&s), ["s1"]);
    s.key(Key::Char('c'));
    // a label: a typed one nothing has keeps nothing; a listed one keeps s2
    s.key(Key::Down);
    s.key(Key::Down);
    s.key(Key::Enter);
    for c in "nope".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(s.key(Key::Enter), None, "not key=value: stays open");
    assert!(matches!(s.mode(), Mode::Filter { pick: Some(_), .. }));
    s.key(Key::Ctrl('l'));
    for c in "job".chars() {
        s.key(Key::Char(c));
    }
    s.key(Key::Enter);
    assert_eq!(shown(&s), ["s2"]);
    assert_eq!(s.key(Key::Esc), None);
    assert_eq!(s.mode(), &Mode::Normal);
}

/// A question the transcript shows open and the hub does not hold (items 26 and 27): its
/// keys answer it in the box, the answer going as `AnswerQuestion` for a session under
/// saarthi run; one not under it is the terminal's.
#[test]
fn an_open_question_without_a_hold_is_answered_from_the_box() {
    let mut s = state();
    s.open("a", "s2", 5);
    let qs = saarthi_core::lists::questions_of(
        r#"{"questions":[{"question":"Fruit?","options":[{"label":"Apple"},{"label":"Banana"}]}]}"#,
    );
    s.screen.as_mut().unwrap().open_question = Some(qs.clone());
    s.live("s2").caps = caps(false);
    // not under saarthi run: said, nothing typed
    assert_eq!(s.key(Key::Char('2')), None);
    assert!(s.status.as_ref().is_some_and(|(t, e)| *e && t.contains("at its terminal")), "{:?}", s.status);
    assert_eq!(s.boxed().text, "", "not typed into the box either");
    // under saarthi run: 2 picks Banana and sends it
    s.live("s2").caps = caps(true);
    assert_eq!(
        s.key(Key::Char('2')),
        Some(Action::AnswerQuestion {
            node: "a".into(),
            session: "s2".into(),
            answers: vec![("Fruit?".into(), vec!["Banana".into()])]
        })
    );
}

#[test]
fn a_request_is_allowed_denied_with_a_message_or_answered() {
    let mut s = state();
    let q = r#"{"questions":[{"question":"Which?","multiSelect":false,"options":[{"label":"A"},{"label":"B"}]},
                             {"question":"Also?","multiSelect":true,"options":[{"label":"X"},{"label":"Y"},{"label":"Z"}]}]}"#;
    s.apply(Change::PendingOpened { pending: pending("p1", r#"{"command":"ls"}"#) });
    goes_to(&mut s, 1);
    // Its row had not all of it, or none was drawn yet: it is read first.
    let opened = Some(Action::Open { node: "a".into(), session: "s1".into() });
    assert_eq!(s.key(Key::Char('a')), opened);
    s.shown_whole.borrow_mut().insert("p1".into());
    assert_eq!(s.key(Key::Char('a')), Some(Action::Allow { node: "a".into(), pending: "p1".into() }));
    s.key(Key::Char('d'));
    for c in "not that".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Deny { node: "a".into(), pending: "p1".into(), message: "not that".into() })
    );

    let mut question = pending("p2", q);
    question.created_ms = 0;
    s.apply(Change::PendingOpened { pending: question });
    goes_to(&mut s, 1);
    assert_eq!(s.key(Key::Char('a')), None, "a question is answered, not allowed");
    assert!(matches!(s.mode(), Mode::Answer { .. }));
    s.key(Key::Down);
    s.key(Key::Enter); // B
    s.key(Key::Char(' ')); // X
    s.key(Key::Down);
    s.key(Key::Down);
    s.key(Key::Char(' ')); // Z
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Answer {
            node: "a".into(),
            pending: "p2".into(),
            answers: vec![("Which?".into(), vec!["B".into()]), ("Also?".into(), vec!["X".into(), "Z".into()]),]
        })
    );
}

#[test]
fn a_question_takes_a_number_or_the_persons_own_answer_and_is_asked_in_an_open_sessions_box() {
    let mut s = state();
    let q = r#"{"questions":[{"question":"Which?","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B"}]},
                             {"question":"Why?","multiSelect":false,"options":[{"label":"X"}]}]}"#;
    s.apply(Change::PendingOpened { pending: pending("p3", q) });
    s.open("a", "s1", 3);
    // in the session's box: a number picks, then the own answer is typed
    assert_eq!(s.key(Key::Char('2')), None);
    assert!(matches!(s.mode(), Mode::Answer { at: 1, .. }), "{:?}", s.mode());
    s.key(Key::Down);
    for c in "because".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Answer {
            node: "a".into(),
            pending: "p3".into(),
            answers: vec![("Which?".into(), vec!["B".into()]), ("Why?".into(), vec!["because".into()])],
        })
    );
}

#[test]
fn the_new_session_form_starts_on_a_spawnable_node_under_a_chosen_account() {
    let mut s = state();
    s.live.accounts = vec![ClaudeTokenInfo { name: "work".into(), ..Default::default() }];
    s.key(Key::Char('n'));
    models_come(&mut s, Vec::new());
    let Mode::New(f) = s.mode() else { panic!("{:?}", s.mode()) };
    assert_eq!((f.cwd.as_str(), f.field), ("/w", Field::Directory));
    for c in "/x".chars() {
        s.key(Key::Char(c));
    }
    s.key(Key::Tab);
    for c in "fix it".chars() {
        s.key(Key::Char(c));
    }
    s.key(Key::Tab);
    s.key(Key::Right); // fable
    s.key(Key::Right); // opus
    s.key(Key::Tab);
    s.key(Key::Left); // bypass
    s.key(Key::Tab);
    s.key(Key::Right); // work
    models_come(&mut s, Vec::new());
    assert_eq!(
        s.key(Key::Enter),
        Some(Action::Spawn {
            node: "a".into(),
            cwd: "/w/x".into(),
            prompt: "fix it".into(),
            model: "opus".into(),
            mode: "bypassPermissions".into(),
            token: Some("work".into()),
            project: String::new(),
            harness: String::new(),
            profile: String::new(),
        })
    );
}

/// A session with two shells, of which one runs, and the page of that open.
fn shells_open() -> State {
    let mut s = state();
    let shell = |id: &str, status: &str| BackgroundTask {
        id: id.into(),
        status: status.into(),
        command: format!("make {id}"),
        ..Default::default()
    };
    s.live("s2").background_tasks = vec![shell("b1", "completed"), shell("b2", "running")];
    s.open("a", "s2", 0);
    s.key(Key::Ctrl('b'));
    s.key(Key::Enter);
    assert!(matches!(s.mode(), Mode::Shell { task, .. } if task == "b2"), "{:?}", s.mode());
    s
}

fn wrote(output: &str, next: &str) -> Result<saarthi_core::TaskOutput, String> {
    Ok(saarthi_core::TaskOutput { output: output.into(), truncated: false, next: next.into(), anew: false })
}

fn lines_of(s: &State) -> Vec<String> {
    let line = |l: &&Wrote| if l.times > 1 { format!("{} x{}", l.text, l.times) } else { l.text.clone() };
    s.shell.as_ref().unwrap().shown().iter().map(line).collect()
}

#[test]
fn what_a_shell_writes_is_asked_for_since_the_last_and_only_while_somebody_looks() {
    let mut s = shells_open();
    let list = ShellsAsk::List { session: "s2".into() };
    let since = |from: &str| ShellsAsk::Wrote { session: "s2".into(), task: "b2".into(), from: from.into() };
    assert_eq!(s.shells_to_ask(10_000), [list.clone(), since("")]);
    assert_eq!(s.shells_to_ask(20_000), [], "one of each at a time");
    s.shell_wrote("s2", "b2", wrote("one\n10%", "7"));
    s.shell_wrote("s2", "b1", wrote("another's", "9"));
    let told = |status: &str| BackgroundTask {
        id: "b2".into(),
        status: status.into(),
        last_line: "10%".into(),
        ..Default::default()
    };
    s.shells_told(Ok(vec![told("running")]));
    assert_eq!((&*s.tasks("s2")[0].last_line, &*s.tasks("s2")[0].command), ("10%", "make b2"));
    assert_eq!(s.shells_to_ask(11_000), [], "it was just asked");
    assert_eq!(s.shells_to_ask(12_000), [since("7")]);
    s.shell_wrote("s2", "b2", wrote("\r100%\nbeat\nbeat\nbeat\n", "30"));
    assert_eq!(lines_of(&s), ["one", "100%", "beat x3"]);
    assert_eq!(s.shells_to_ask(13_000), [list]);
    s.shells_told(Err("the machine does not answer".into()));
    // It ends: what the list said of it is older than that. It is read once more, and no more.
    s.live("s2").background_tasks[1].status = "failed".into();
    assert_eq!(s.tasks("s2").iter().find(|t| t.id == "b2").unwrap().last_line, "");
    assert_eq!(s.shells_to_ask(13_100), [since("30")]);
    s.shell_wrote("s2", "b2", Err("cut off".into()));
    assert_eq!(s.shell.as_ref().unwrap().error.as_deref(), Some("cut off"));
    assert_eq!(lines_of(&s).len(), 3, "what was read stays");
    assert_eq!(s.shells_to_ask(15_500), []);
    s.key(Key::Char('r'));
    assert_eq!(s.shells_to_ask(15_600), [since("30")], "but when it is asked for");
    // It began anew.
    let anew = saarthi_core::TaskOutput { output: "again".into(), truncated: false, next: "5".into(), anew: true };
    s.shell_wrote("s2", "b2", Ok(anew));
    assert_eq!(lines_of(&s), ["again"]);
    // Nobody looks.
    s.key(Key::Esc);
    s.key(Key::Esc);
    assert_eq!(s.mode(), &Mode::Normal);
    assert_eq!(s.shells_to_ask(60_000), []);
    s.shell_wrote("s2", "b2", wrote("late", "9"));
    assert!(s.shell.is_none() && s.told.is_empty());
}

#[test]
fn a_shell_s_page_finds_copies_and_goes_to_the_next() {
    let mut s = shells_open();
    s.shells_to_ask(1);
    s.shell_wrote("s2", "b2", wrote("one\ntwo\nerror: three\nTwo more", "1"));
    s.key(Key::Char('/'));
    "tWo".chars().for_each(|c| drop(s.key(Key::Char(c))));
    assert_eq!(lines_of(&s), ["two", "Two more"]);
    s.key(Key::Enter);
    let copy = |text: &str, what: &str| Some(Action::Copy { text: text.into(), what: what.into() });
    assert_eq!(s.key(Key::Char('y')), copy("one\ntwo\nerror: three\nTwo more", "its 4 lines"));
    s.key(Key::Esc);
    assert_eq!(lines_of(&s).len(), 4, "first what is looked for goes");
    assert_eq!(s.key(Key::Char('Y')), copy("make b2", "its command"));
    s.key(Key::Char('!'));
    assert_eq!(s.shell.as_ref().unwrap().top.get(), Some(1), "with the line before it");
    s.key(Key::End);
    assert_eq!(s.shell.as_ref().unwrap().top.get(), None);
    let whole = "one\ntwo\nerror: three\nTwo more".to_string();
    assert_eq!(s.key(Key::Char('V')), Some(Action::View { text: whole }));
    s.key(Key::Char(']'));
    assert!(matches!(s.mode(), Mode::Shell { task, .. } if task == "b1"));
    assert!(s.shell.as_ref().unwrap().lines.is_none());
    assert_eq!(s.key(Key::Char('s')), None);
    assert!(matches!(s.mode(), Mode::Shell { .. }), "one that ended is not stopped");
    s.key(Key::Char(']'));
    s.key(Key::Char('s'));
    assert!(matches!(s.mode(), Mode::StopShell { .. }));
    let stop = Action::StopTask { node: "a".into(), session: "s2".into(), task: "b2".into() };
    assert_eq!(s.key(Key::Char('y')), Some(stop));
    s.key(Key::Esc);
    assert_eq!(s.mode(), &Mode::Tasks { node: "a".into(), session: "s2".into(), at: 0 });
}

#[test]
fn a_shell_s_words_say_no_more_than_is_known() {
    let m = 60_000;
    let of = |status: &str, exit_code, ended_ms, wrote_ms| BackgroundTask {
        status: status.into(),
        started_ms: m,
        ended_ms,
        exit_code,
        wrote_ms,
        ..Default::default()
    };
    let says = |t: &BackgroundTask| shell_says(t, 42 * m);
    assert_eq!(says(&of("running", None, 0, 0)), "running 41m");
    assert_eq!(says(&of("running", None, 0, 42 * m - 5_000)), "running 41m, writes");
    assert_eq!(says(&of("running", None, 0, 30 * m)), "running 41m, quiet for 12m");
    assert_eq!(says(&of("completed", Some(0), 3 * m, 0)), "ended well after 2m");
    assert_eq!(says(&of("completed", None, 3 * m, 0)), "ended after 2m");
    assert_eq!(says(&of("failed", Some(101), 7 * m, 0)), "failed with 101 after 6m");
    assert_eq!(says(&of("failed", None, 7 * m, 0)), "failed after 6m");
    assert_eq!(says(&of("stopped", None, 3 * m, 0)), "stopped after 2m");
    assert_eq!(says(&of("ended", None, 0, 0)), "ended, nobody said how");
}

/// The list that a form or a sheet asks for has come.
fn models_come(s: &mut State, models: Vec<saarthi_core::models::ModelInfo>) -> ModelsOf {
    let of = s.models_to_ask().expect("asked");
    assert_eq!(s.models_to_ask(), None, "once");
    let choices = saarthi_core::models::model_choices(models);
    s.models_arrived(of.clone(), Ok(ModelList { choices, ..Default::default() }));
    of
}

/// Each agent is offered its own models: of the machine, the agent and the account that the form names, and nothing until they
/// are known. A name can be typed where nobody can say them.
#[test]
fn the_models_offered_are_of_whom_they_are_for() {
    use saarthi_core::models::ModelChoice;
    let mut s = state();
    let has = |name: &str| saarthi_core::HarnessInfo { name: name.into(), ..Default::default() };
    s.live.accounts = vec![ClaudeTokenInfo { name: "home".into(), harnesses: vec!["pi".into()], ..Default::default() }];
    s.apply(Change::Node { node: NodeInfo { harnesses: vec![has("claude-code"), has("pi")], ..node("a", true) } });
    let line =
        |value: &str| ModelChoice { value: value.into(), label: value.into(), detail: String::new(), efforts: vec![] };
    let model = |s: &mut State| match s.key(Key::Enter) {
        Some(Action::Spawn { model, .. }) => {
            s.drafts.clear();
            model
        }
        a => panic!("{a:?}"),
    };
    let start = |harness: &str, account: Option<&str>| ModelsOf::Start {
        node: "a".into(),
        harness: harness.into(),
        account: account.map(Into::into),
    };
    s.key(Key::Char('n'));
    let claude = s.models_to_ask();
    assert_eq!(claude, Some(start("claude-code", None)));
    s.key(Key::BackTab);
    s.key(Key::Right);
    let pi = s.models_to_ask().unwrap();
    assert_eq!(pi, start("pi", None));
    // Claude's come late, and are not Pi's.
    s.models_arrived(claude.unwrap(), Ok(ModelList { choices: vec![line(""), line("opus")], ..Default::default() }));
    for _ in 0..3 {
        s.key(Key::Tab);
    }
    s.key(Key::Right);
    s.models_arrived(pi, Ok(ModelList { choices: vec![line(""), line("qwen"), line("gemma")], ..Default::default() }));
    s.key(Key::Right);
    // The account at a server has one of them too: what was picked stays.
    s.key(Key::Tab);
    s.key(Key::Tab);
    s.key(Key::Right);
    let home = s.models_to_ask().unwrap();
    assert_eq!(home, start("pi", Some("home")));
    s.models_arrived(home.clone(), Ok(ModelList { choices: vec![line(""), line("qwen")], ..Default::default() }));
    let form = s.mode.clone();
    assert_eq!(model(&mut s), "qwen");
    // Another has not.
    s.mode = form.clone();
    s.models_arrived(home.clone(), Ok(ModelList { choices: vec![line(""), line("other")], ..Default::default() }));
    assert_eq!(model(&mut s), "");
    // Nobody can say: a name is typed, and goes as it is.
    s.mode = form;
    s.models_arrived(home, Err("the machine does not answer".into()));
    s.key(Key::BackTab);
    s.key(Key::BackTab);
    for _ in 0.."qwen".len() {
        s.key(Key::Backspace);
    }
    for c in "a/b:7".chars() {
        s.key(Key::Char(c));
    }
    assert_eq!(model(&mut s), "a/b:7");

    // In an open session of Pi's its own, and a name under them.
    let mut of_pi = session("a", "s9", 9_000);
    (of_pi.harness, of_pi.caps.models) = ("pi".into(), true);
    s.apply(Change::Session { session: of_pi });
    assert_eq!(s.models_to_ask(), None);
    s.open("a", "s9", 0);
    s.key(Key::Ctrl('o'));
    let of = s.models_to_ask().unwrap();
    assert_eq!(of, ModelsOf::Session { id: "s9".into(), harness: "pi".into() });
    s.key(Key::Enter);
    assert!(matches!(s.mode(), Mode::Model { .. }), "nothing to pick yet");
    let list = ModelList { choices: vec![line(""), line("qwen")], unlisted: "not all".into(), ..Default::default() };
    s.models_arrived(of, Ok(list));
    s.key(Key::Down);
    for c in "jk".chars() {
        s.key(Key::Char(c));
    }
    let set = Action::SetModel { node: "a".into(), session: "s9".into(), model: "jk".into(), effort: String::new() };
    assert_eq!(s.key(Key::Enter), Some(set));
}

/// A machine that has another agent beside Claude: the form has a line for it, and what does not fit that agent is not there.
#[test]
fn a_new_session_is_of_the_agent_that_is_picked() {
    use saarthi_core::HarnessInfo;
    let mut s = state();
    s.live.accounts = vec![ClaudeTokenInfo { name: "work".into(), ..Default::default() }];
    let has = |name: &str, modes: &[&str], own_login| HarnessInfo {
        name: name.into(),
        modes: modes.iter().map(|m| m.to_string()).collect(),
        own_login,
        ..Default::default()
    };
    let pi = has("pi", &["default", "acceptEdits", "bypassPermissions"], true);
    let harnesses = vec![has("claude-code", &[], false), pi];
    s.apply(Change::Node { node: NodeInfo { harnesses, ..node("a", true) } });
    let new = |s: &State| match s.mode() {
        Mode::New(f) => f.clone(),
        m => panic!("{m:?}"),
    };
    s.key(Key::Char('n'));
    s.key(Key::BackTab);
    assert_eq!(new(&s).field, Field::Agent);
    s.key(Key::Right);
    let (f, node) = (new(&s), s.live.nodes["a"].clone());
    assert_eq!(s.form_accounts(&node, &f), [(format!("{}'s own login", node.name), Some(String::new()))]);
    let word = |f: &NewForm| s.form_modes(&node, f).iter().map(|m| m.word).collect::<Vec<_>>();
    assert_eq!(word(&f), ["ask", "accept edits", "bypass"]);
    for _ in 0..4 {
        s.key(Key::Tab);
    }
    assert_eq!(new(&s).field, Field::Permissions);
    s.key(Key::Right);
    let started = s.key(Key::Enter);
    let Some(Action::Spawn { harness, mode, token, model, .. }) = started else { panic!("{started:?}") };
    assert_eq!((&*harness, &*mode, token.as_deref(), &*model), ("pi", "acceptEdits", Some(""), ""));

    // Where Pi is the only one it is named all the same: a start that names none means Claude.
    let mut only = state();
    let harnesses = vec![has("pi", &["default"], true)];
    only.apply(Change::Node { node: NodeInfo { harnesses, ..self::node("a", true) } });
    only.key(Key::Char('n'));
    let started = only.key(Key::Enter);
    assert!(matches!(&started, Some(Action::Spawn { harness, .. }) if harness == "pi"), "{started:?}");

    // The next begins with the agent of the last one there; and where there is Claude alone there is no such line.
    let of_pi = SessionInfo { harness: "pi".into(), ..session("a", "s9", 9_000) };
    s.told([of_pi]);
    s.draft(&DraftKey::default()).taken();
    s.key(Key::Char('n'));
    assert_eq!(new(&s).agent, 1);
    let alone = NodeInfo { harnesses: vec![has("claude-code", &[], false)], ..node };
    assert!(!s.form_fields(&alone, &new(&s)).contains(&Field::Agent));
}

/// Codex runs in a sandbox alone: the form has a line for its profile, filled in where the machine has one, and without one it
/// starts nothing and says why.
#[test]
fn an_agent_that_needs_a_sandbox_is_started_in_one_or_not_at_all() {
    use saarthi_core::{HarnessInfo, ProfileInfo};
    let mut s = state();
    let has = |name: &str, only_boxed| HarnessInfo {
        name: name.into(),
        only_boxed,
        own_login: only_boxed,
        ..Default::default()
    };
    let boxed = |name: &str| ProfileInfo {
        name: name.into(),
        description: String::new(),
        sandboxed: true,
        reaches: String::new(),
    };
    let with = |profiles: Vec<ProfileInfo>| NodeInfo {
        harnesses: vec![has("claude-code", false), has("codex", true)],
        profiles,
        ..node("a", true)
    };
    let begin = |s: &mut State, profiles: Vec<ProfileInfo>| {
        s.apply(Change::Node { node: with(profiles) });
        s.key(Key::Char('n'));
        s.key(Key::BackTab);
        s.key(Key::Right);
    };
    let fields = |s: &State| match s.mode() {
        Mode::New(f) => s.form_fields(&s.live.nodes["a"], f),
        m => panic!("{m:?}"),
    };
    begin(&mut s, vec![]);
    assert!(fields(&s).contains(&Field::RunsAs));
    assert_eq!(s.key(Key::Enter), None);
    assert!(s.status.as_ref().unwrap().0.contains("no sandboxed profile"), "{:?}", s.status);
    s.key(Key::Left);
    assert!(!fields(&s).contains(&Field::RunsAs), "claude is asked for none");
    s.key(Key::Esc);

    begin(&mut s, vec![boxed("sandbox")]);
    let started = s.key(Key::Enter);
    assert!(
        matches!(&started, Some(Action::Spawn { profile, harness, .. }) if profile == "sandbox" && harness == "codex"),
        "{started:?}"
    );
    s.draft(&DraftKey::default()).taken();

    begin(&mut s, vec![boxed("sandbox"), boxed("strict")]);
    assert_eq!(s.key(Key::Enter), None, "of two a person picks");
    s.key(Key::Tab);
    (0..2).for_each(|_| drop(s.key(Key::Right)));
    let started = s.key(Key::Enter);
    assert!(matches!(&started, Some(Action::Spawn { profile, .. }) if profile == "strict"), "{started:?}");
}

fn filed(mut s: SessionInfo, project: &str) -> SessionInfo {
    s.labels.insert("project".into(), project.into());
    s
}

#[test]
fn a_session_with_no_project_is_filed_from_the_box_and_corrected_there() {
    let mut s = state();
    s.told([filed(session("a", "s0", 0), "atlas")]);
    s.projects.known = vec!["zebra".into()];
    assert!(s.unfiled("a", "s2") && !s.unfiled("a", "s0") && !s.unfiled("a", "nobody"));
    assert_eq!(s.selected_session(), Some(("b".into(), "s3".into())));
    s.key(Key::Char('P'));
    let of = |s: &State| -> Vec<(String, &'static str)> {
        let Mode::Project { sessions, query, .. } = s.mode() else { panic!("{:?}", s.mode()) };
        s.project_rows(sessions, query).into_iter().map(|r| (r.name, r.note)).collect()
    };
    let row = |name: &str, note| (name.to_string(), note);
    assert_eq!(of(&s), [row("s3", "new, as its folder is called"), row("atlas", ""), row("zebra", "")]);
    // narrowed, and a name none has
    "at".chars().for_each(|c| drop(s.key(Key::Char(c))));
    assert_eq!(of(&s), [row("atlas", ""), row("at", "new")]);
    let to = |id: &str, project: &str| {
        Some(Action::SetProject { sessions: vec![("b".into(), id.into())], project: project.into() })
    };
    assert_eq!(s.key(Key::Enter), to("s3", "atlas"));
    // the hub took it: no line asks any more, and the box says what it has
    s.relabel("b", "s3", &[("project".into(), "atlas".into())], &[]);
    assert!(!s.unfiled("b", "s3"));
    s.key(Key::Char('P'));
    assert_eq!(of(&s), [row("atlas", "now"), row("zebra", ""), row("", "")]);
    s.key(Key::End);
    s.key(Key::PageDown);
    assert_eq!(s.key(Key::Enter), to("s3", ""), "none again");
    // left as it is
    s.key(Key::Char('P'));
    assert_eq!((s.key(Key::Esc), s.mode()), (None, &Mode::Normal));
}

#[test]
fn a_project_is_asked_for_in_an_open_session_by_its_key_alone() {
    let mut s = state();
    s.open("a", "s1", 3);
    "Plan".chars().for_each(|c| drop(s.key(Key::Char(c))));
    assert_eq!(s.mode(), &Mode::Normal, "typing never opens it");
    s.key(Key::Ctrl('g'));
    assert!(matches!(s.mode(), Mode::Project { .. }));
    s.key(Key::Esc);
    assert_eq!(s.boxed().text, "Plan");
}

#[test]
fn sessions_marked_in_history_are_filed_together() {
    let mut s = state();
    s.key(Key::Char('2'));
    let item = |id: &str, at| {
        let (node_id, id, cwd) = ("a".into(), id.to_string(), format!("/w/{id}"));
        let session =
            saarthi_core::SessionInfo { node_id, id, cwd, started_ms: at, ended_ms: Some(1), ..Default::default() };
        HistoryItem { session, title: String::new(), input_tokens: 0, output_tokens: 0, cost_usd: 0.0, messages: 0 }
    };
    let items = vec![item("x", 3), item("y", 2), item("z", 1)];
    s.history_page(HistoryPage { items, next: String::new() }, false);
    s.key(Key::Char(' '));
    s.key(Key::Char(' '));
    s.key(Key::Char('P'));
    "one".chars().for_each(|c| drop(s.key(Key::Char(c))));
    let both = vec![("a".to_string(), "x".to_string()), ("a".into(), "y".into())];
    assert_eq!(s.key(Key::Enter), Some(Action::SetProject { sessions: both, project: "one".into() }));
    assert!(s.history.marked.is_empty());
    s.relabel("a", "x", &[("project".into(), "one".into())], &[]);
    assert!(!s.unfiled("a", "x") && s.unfiled("a", "y"));
    assert_eq!(s.history.days[0].groups[0].item.session.labels["project"], "one", "in the list as drawn");
}

#[test]
fn a_new_session_starts_under_its_folders_project_until_another_is_named() {
    let mut s = state();
    s.told([filed(SessionInfo { cwd: "/w".into(), ..session("a", "s0", 0) }, "atlas")]);
    let started = |s: &mut State| match s.key(Key::Enter) {
        Some(Action::Spawn { project, .. }) => {
            s.draft(&DraftKey::default()).taken();
            project
        }
        a => panic!("{a:?} {:?}", s.status),
    };
    s.key(Key::Char('n'));
    assert_eq!(started(&mut s), "atlas");
    s.key(Key::Char('n'));
    "/new".chars().for_each(|c| drop(s.key(Key::Char(c))));
    assert_eq!(started(&mut s), "", "no session was there: nothing is made up");
    s.key(Key::Char('n'));
    s.key(Key::BackTab);
    s.key(Key::BackTab);
    s.key(Key::Char('2'));
    assert_eq!(started(&mut s), "atlas2");
}

/// Its line ends are no Enter: a text of several lines went out as several prompts.
#[test]
fn a_paste_is_one_text_in_the_box_and_a_command_nowhere() {
    let mut s = state();
    s.open("a", "s1", 1);
    s.key(Key::Char('>'));
    s.paste("one\r\n\ttwo\rthree\u{1b}\n");
    assert_eq!(s.boxed().text, ">one\n    two\nthree");
    assert!(matches!(s.key(Key::Enter), Some(Action::Prompt { text, .. }) if text == ">one\n    two\nthree"));

    // In the list, where `a` allows what waits, `x` asks to end a session and `q` leaves.
    let mut s = state();
    s.apply(Change::PendingOpened { pending: pending("p1", "{}") });
    let before = (s.tab, s.row, s.mode().clone());
    s.paste("ax qy\n");
    assert_eq!((s.tab, s.row, s.mode().clone()), before);

    // A new session's prompt has its lines too, and a box of one line has none.
    s.key(Key::Char('n'));
    let Mode::New(f) = s.mode() else { panic!() };
    assert_eq!(f.field, Field::Directory);
    s.key(Key::Tab);
    s.paste("first\nsecond");
    assert!(matches!(s.mode(), Mode::New(f) if f.prompt.ends_with("first\nsecond")), "{:?}", s.mode());
}

/// An older word of the hub's, late over a slow link, takes the place of nothing typed since, and a prompt that was
/// sent does not come back.
#[test]
fn a_late_word_of_the_hub_s_takes_nothing_back() {
    let mut s = state();
    s.open("a", "s1", 1);
    let word = |text: &str, updated_ms| typed("s1", text, updated_ms);
    let key: DraftKey = ("a".into(), "s1".into());
    let at = now_ms();
    s.paste("first");
    assert!(s.draft_to_save(at + 700).is_some());
    s.draft(&key).saved(Some(10), at);
    s.paste(" and more");
    s.apply_draft(word("first", 10), None);
    assert_eq!(s.boxed().text, "first and more");
    assert!(s.draft_to_save(at + 10_000).is_some());
    let sent = s.key(Key::Enter).unwrap();
    s.apply_draft(word("first and more", 20), None);
    s.apply_draft(word("", 21), None);
    s.went(&sent, Ok("sent".into()));
    s.apply_draft(word("first and more", 20), None);
    assert_eq!(s.boxed().text, "");
    assert_eq!(s.draft_to_save(at + 30_000), None);
    s.draft(&key).saved(Some(20), at);
    // Typed on the phone, and sent there while this one heard nothing.
    s.apply_draft(word("from the phone", 30), None);
    assert_eq!(s.boxed().text, "from the phone");
    s.apply_draft(word("", 0), None);
    assert_eq!(s.boxed().text, "");
}

/// What the new-session form had is there again when the hub does not start it, and the next prompt from the list waits.
#[test]
fn a_form_or_a_sheet_that_was_not_taken_opens_again_as_it_was() {
    let mut s = state();
    s.key(Key::Char('n'));
    s.paste("/deep");
    s.key(Key::Tab);
    s.paste("plan it");
    let Mode::New(was) = s.mode().clone() else { panic!() };
    let sent = s.key(Key::Enter).unwrap();
    assert_eq!(s.mode(), &Mode::Normal);
    s.went(&sent, Err("no such directory".into()));
    let why = Some("no such directory".to_string());
    assert_eq!(s.mode(), &Mode::New(NewForm { why: why.clone(), ..was.clone() }));

    // With a key pressed since, the form does not come between; `n` has the text again, before what was typed since.
    let sent = s.key(Key::Enter).unwrap();
    s.key(Key::Char('n'));
    s.key(Key::Tab);
    s.paste("and the docs");
    assert_eq!(s.key(Key::Enter), None, "one at a time");
    s.went(&sent, Err("no such directory".into()));
    assert!(matches!(s.mode(), Mode::New(f) if f.prompt == "plan it\nand the docs" && f.why == why), "{:?}", s.mode());
    s.key(Key::Esc);

    // A fork is of its session: its form is there again when that is forked again.
    s.open("a", "s1", 1);
    s.key(Key::Ctrl('f'));
    s.key(Key::Tab);
    s.key(Key::Tab);
    s.paste("the other way");
    let sent = s.key(Key::Enter).unwrap();
    s.key(Key::Char('x'));
    s.went(&sent, Err("the machine went away".into()));
    assert_eq!((s.mode(), s.boxed().text.as_str()), (&Mode::Normal, "x"));
    s.key(Key::Ctrl('f'));
    assert!(matches!(s.mode(), Mode::New(f) if f.prompt == "the other way" && f.why.is_some()), "{:?}", s.mode());

    // The sheet over the list that prompts one.
    let mut s = state();
    s.key(Key::Char('p'));
    s.paste("go on");
    let sent = s.key(Key::Enter).unwrap();
    s.went(&sent, Err("it is gone".into()));
    assert!(matches!(s.mode(), Mode::Input { text, .. } if text == "go on"), "{:?}", s.mode());
}

#[test]
fn an_answer_or_a_denial_that_was_not_taken_stands_where_it_was_given() {
    let mut s = state();
    let q = r#"{"questions":[{"question":"Which?","options":[{"label":"A"},{"label":"B"}]},
                             {"question":"Why?","options":[{"label":"X"}]}]}"#;
    s.apply(Change::PendingOpened { pending: pending("p1", q) });
    s.open("a", "s1", 3);
    s.key(Key::Char('2'));
    s.key(Key::Down);
    s.paste("because");
    let sent = s.key(Key::Enter).unwrap();
    assert_eq!(s.mode(), &Mode::Normal);
    s.not_taken(&sent, "the node is away".into());
    let picked = |s: &State| match s.mode() {
        Mode::Answer { at, picks, own, .. } => (*at, picks[0].clone(), own[1].clone()),
        m => panic!("{m:?}"),
    };
    let was = (1, BTreeSet::from([1]), "because".to_string());
    assert_eq!(picked(&s), was);
    // Sent again, and something else is open when that fails too: it is there when the question is gone to again.
    assert_eq!(s.key(Key::Enter), Some(sent.clone()));
    s.key(Key::Ctrl('x'));
    s.not_taken(&sent, "the node is away".into());
    s.key(Key::Esc);
    assert_eq!(s.key(Key::Down), None);
    assert_eq!(picked(&s), was, "and that key did nothing to it");
    s.key(Key::Esc);
    s.apply(Change::PendingClosed { pending_id: "p1".into() });

    s.screen = None;
    s.apply(Change::PendingOpened { pending: pending("p2", r#"{"command":"ls"}"#) });
    goes_to(&mut s, 1);
    s.key(Key::Char('d'));
    s.paste("not that");
    let sent = s.key(Key::Enter).unwrap();
    s.not_taken(&sent, "the node is away".into());
    assert!(matches!(s.mode(), Mode::Input { text, .. } if text == "not that"), "{:?}", s.mode());
}

#[test]
fn what_was_not_in_view_is_not_allowed_from_the_session_either() {
    let mut s = state();
    s.apply(Change::PendingOpened { pending: pending("p1", r#"{"command":"ls"}"#) });
    s.open("a", "s1", 3);
    let allow = Some(Action::Allow { node: "a".into(), pending: "p1".into() });
    let read = |s: &State| s.screen.as_ref().unwrap().asked.borrow().clone();
    let asked = Asked { id: "p1".into(), page: 10, ..Default::default() };
    // What the drawing does with four pages of ten lines.
    let draw = |s: &State| {
        let mut asked = s.screen.as_ref().unwrap().asked.borrow_mut();
        (asked.top, asked.drawn) = (asked.top.min(27), true);
        if asked.top == 27 {
            asked.seen.get_or_insert_with(Instant::now);
        }
    };
    // Nothing of it was drawn yet, or another was.
    assert_eq!(s.key(Key::Enter), None);
    s.screen.as_ref().unwrap().asked.replace(asked.clone());
    // Keys that come at once go on by one page, whichever they are, and none before it is drawn.
    let yes = [Key::Enter, Key::Char('1'), Key::Char('y'), Key::PageDown];
    for _ in 0..3 {
        yes.iter().for_each(|key| assert_eq!(s.key(*key), None));
    }
    assert_eq!(read(&s).top, 0);
    for page in 1..=2 {
        draw(&s);
        yes.iter().for_each(|key| assert_eq!(s.key(*key), None));
        assert_eq!((read(&s).top, read(&s).seen), (page * 9, None));
    }
    s.key(Key::PageUp);
    assert_eq!(read(&s).top, 9);
    // A key held down, drawn after each press, stops at the end and allows nothing, however long.
    let began = Instant::now();
    while began.elapsed() < SETTLES * 2 {
        draw(&s);
        assert_eq!(s.key(Key::Enter), None);
        std::thread::sleep(SETTLES / 20);
    }
    assert_eq!(read(&s).top, 27);
    // To deny waits for nothing.
    s.key(Key::Char('2'));
    assert!(matches!(s.mode(), Mode::Input { purpose: Purpose::Deny { .. }, .. }));
    s.key(Key::Esc);
    let end = |ago| Asked { drawn: true, seen: Instant::now().checked_sub(ago), ..asked.clone() };
    s.screen.as_ref().unwrap().asked.replace(end(SETTLES / 2));
    assert_eq!(s.key(Key::Enter), None, "its end came into view just now");
    s.screen.as_ref().unwrap().asked.replace(end(SETTLES));
    assert_eq!(s.key(Key::Enter), allow);
}

#[test]
fn a_request_that_moves_under_the_cursor_is_not_answered_by_a_key_meant_for_another() {
    let mut s = state();
    let ask = |id: &str, created_ms| PendingInfo { created_ms, ..pending(id, r#"{"command":"ls"}"#) };
    let allow = |id: &str| Some(Action::Allow { node: "a".into(), pending: id.into() });
    s.shown_whole.replace(["old", "mine", "more"].map(String::from).into());
    s.apply(Change::PendingOpened { pending: ask("mine", 5) });
    s.row = 1;
    std::thread::sleep(SETTLES);
    // One that waited longer comes in above it, where the cursor is.
    s.apply(Change::PendingOpened { pending: ask("old", 1) });
    assert_eq!(s.key(Key::Char('a')), None);
    assert_eq!((s.key(Key::Char('d')), s.mode()), (None, &Mode::Normal));
    // Each key too early begins the moment anew.
    std::thread::sleep(SETTLES / 2);
    assert_eq!(s.key(Key::Char('a')), None);
    std::thread::sleep(SETTLES / 2);
    assert_eq!(s.key(Key::Char('a')), None);
    std::thread::sleep(SETTLES);
    assert_eq!(s.key(Key::Char('a')), allow("old"));
    // It is answered and goes: the next is where it was.
    s.apply(Change::PendingClosed { pending_id: "old".into() });
    assert_eq!(s.key(Key::Char('a')), None);
    // Whoever goes there does not wait, and what changes nothing under the cursor changes nothing.
    s.apply(Change::PendingOpened { pending: ask("more", 9) });
    s.key(Key::Down);
    assert_eq!(s.key(Key::Char('a')), allow("more"));
    s.apply(Change::Node { node: node("c", true) });
    assert_eq!(s.key(Key::Char('a')), allow("more"));
}

#[test]
fn a_turn_refused_at_a_quota_goes_on_as_the_person_picks() {
    use saarthi_core::{QuotaInfo, RefusedTurn};
    let mut s = state();
    let turn = RefusedTurn { quota: "q".into(), account: "work".into(), ended_ms: 7 };
    let refused = SessionInfo {
        claude_token: "work".into(),
        labels: [("project".to_string(), "demo".to_string())].into(),
        refused: Some(turn.clone()),
        ..session("a", "s1", 1)
    };
    let quota = QuotaInfo {
        id: "q".into(),
        account: "work".into(),
        label: "project".into(),
        value: Some("demo".into()),
        most: 30.0,
        used: 30.0,
        can_set: true,
        ..Default::default()
    };
    s.open("a", "s1", 3);
    s.key(Key::Ctrl('r'));
    assert_eq!(s.mode(), &Mode::Normal, "nothing was refused");
    s.told([refused.clone()]);
    s.apply(Change::Quotas { quotas: vec![quota.clone()], weeks: Vec::new() });
    let account = |name: &str| ClaudeTokenInfo { name: name.into(), seven_day_pct: Some(18.0), ..Default::default() };
    s.live.accounts = ["work", "family"].map(account).to_vec();
    s.screen.as_mut().unwrap().prompt = Some("move it over".into());
    let ways = |s: &mut State| {
        s.key(Key::Ctrl('r'));
        let Mode::GoOn(g) = s.mode() else { panic!("{:?}", s.mode()) };
        g.ways.iter().map(|w| g.says(w)).collect::<Vec<_>>()
    };
    let again = |most, account: Option<&str>| {
        let (session, text) = ("s1".into(), "move it over".into());
        Some(Action::SendAgain { session, refused: turn.clone(), text, most, account: account.map(String::from) })
    };
    let all = [
        "raise it to ‹ 40% › and send the prompt again",
        "send the prompt again, as things are",
        "go on under family, 82% left",
        "only raise it to ‹ 40% ›",
    ];
    assert_eq!(ways(&mut s), all);
    s.key(Key::Right);
    assert_eq!(s.key(Key::Enter), again(Some(50.0), None));
    for (downs, action) in [
        (1, again(None, None)),
        (2, again(None, Some("family"))),
        (3, Some(Action::RaiseQuota { quota: "q".into(), most: 40.0 })),
    ] {
        ways(&mut s);
        (0..downs).for_each(|_| drop(s.key(Key::Down)));
        assert_eq!(s.key(Key::Enter), action);
    }
    // Who may not raise it is not offered to; and of a turn that nobody's prompt began there is nothing to send.
    s.apply(Change::Quotas { quotas: vec![QuotaInfo { can_set: false, ..quota }], weeks: Vec::new() });
    assert_eq!(ways(&mut s), all[1..3]);
    s.key(Key::Esc);
    s.screen.as_mut().unwrap().prompt = None;
    s.key(Key::Ctrl('r'));
    assert_eq!((s.mode(), s.status.as_ref().unwrap().0.as_str()), (&Mode::Normal, "an admin can raise the quota"));
    // Refused the account itself (ADR-0113) there is no sending it again while that is not there, but under another.
    let theirs = RefusedTurn { quota: String::new(), account: "osprey".into(), ended_ms: 9 };
    s.told([SessionInfo { claude_token: "osprey".into(), refused: Some(theirs), ..refused.clone() }]);
    s.screen.as_mut().unwrap().prompt = Some("move it over".into());
    assert_eq!(ways(&mut s), ["go on under family, 82% left"]);
    s.key(Key::Esc);
    s.live.accounts.push(account("osprey"));
    assert_eq!(ways(&mut s)[0], "send the prompt again, as things are", "it is shared again");
    s.key(Key::Esc);
    // Once it works again there is nothing to go on from.
    s.told([SessionInfo { busy: true, ..refused }]);
    s.key(Key::Ctrl('r'));
    assert_eq!(s.mode(), &Mode::Normal);
}

fn command(name: &str, hint: &str, of: saarthi_core::commands::CommandOf) -> saarthi_core::commands::CommandInfo {
    let (name, description, hint) = (name.to_string(), format!("Does {name}"), hint.to_string());
    saarthi_core::commands::CommandInfo { name, description, hint, of }
}

fn some_commands() -> saarthi_core::commands::CommandList {
    use saarthi_core::commands::CommandOf::*;
    let commands = vec![
        command("commit", "[what]", Project),
        command("compose-mail", "", Person),
        command("compact", "<what to keep>", Agent),
        command("context", "", Agent),
    ];
    saarthi_core::commands::CommandList { commands, unlisted: String::new() }
}

/// What is typed in the open session, with the list there as soon as it is asked for.
fn slash(s: &mut State, text: &str) {
    for c in text.chars() {
        assert_eq!(s.key(Key::Char(c)), None);
        if let Some((_, id)) = s.commands_to_ask() {
            s.commands_arrived(id, Ok(some_commands()));
        }
    }
}

fn names(s: &State) -> Option<Vec<String>> {
    s.menu().map(|m| m.hits.iter().map(|c| c.name.clone()).collect())
}

fn at(s: &State) -> Option<String> {
    s.menu().and_then(|m| m.here().map(|c| c.name.clone()))
}

fn with_a_box() -> State {
    let mut s = state();
    s.open("a", "s1", 40);
    s
}

#[test]
fn a_slash_that_begins_a_prompt_brings_the_commands_and_they_are_picked_by_keys() {
    let mut s = with_a_box();
    slash(&mut s, "/");
    assert_eq!(names(&s).unwrap(), ["commit", "compose-mail", "compact", "context"]);
    // Up and down stop at the ends, and the talk stays where it is.
    let cursor = s.screen.as_ref().unwrap().cursor;
    for (key, is) in [
        (Key::Up, "commit"),
        (Key::Down, "compose-mail"),
        (Key::Down, "compact"),
        (Key::PageDown, "context"),
        (Key::Down, "context"),
        (Key::PageUp, "compact"),
    ] {
        assert_eq!(s.key(key), None);
        assert_eq!(at(&s).unwrap(), is, "{key:?}");
    }
    assert_eq!(s.screen.as_ref().unwrap().cursor, cursor);
    // A letter more, and the best is under the cursor again.
    slash(&mut s, "comp");
    assert_eq!((names(&s).unwrap().join(" "), at(&s).unwrap()), ("compose-mail compact".into(), "compose-mail".into()));
    s.key(Key::Down);
    assert_eq!(s.key(Key::Enter), None, "it is put in, and not sent");
    assert_eq!((s.boxed().text.as_str(), names(&s)), ("/compact ", None));
    assert_eq!(s.command_takes().as_deref(), Some("<what to keep>"));
    slash(&mut s, "n");
    assert_eq!((s.command_takes(), names(&s)), (None, None));
    let sent = Some(Action::Prompt { node: "a".into(), session: "s1".into(), text: "/compact n".into() });
    assert_eq!(s.key(Key::Enter), sent);
}

#[test]
fn enter_sends_a_name_that_is_whole_and_tab_puts_one_in() {
    let mut s = with_a_box();
    slash(&mut s, "/context");
    let sent = |text: &str| Some(Action::Prompt { node: "a".into(), session: "s1".into(), text: text.into() });
    assert!(s.menu().unwrap().sends());
    assert_eq!(s.key(Key::Enter), sent("/context"));
    let mut s = with_a_box();
    slash(&mut s, "/cont");
    assert_eq!(s.key(Key::Tab), None);
    // It takes nothing, so no blank says that it is in: the menu goes all the same, and Enter sends.
    assert_eq!((s.boxed().text.as_str(), names(&s)), ("/context", None));
    s.key(Key::Backspace);
    assert_eq!(names(&s).unwrap(), ["context"], "it is looked for again");
    s.key(Key::Tab);
    assert_eq!(s.key(Key::Enter), sent("/context"));
    // One that has it only in the middle of its name is not what Enter means, until somebody goes to it; Tab puts it in.
    let mut s = with_a_box();
    slash(&mut s, "/onte");
    assert_eq!(names(&s).unwrap(), ["context"]);
    assert_eq!(s.key(Key::Enter), sent("/onte"));
    for key in [Key::Down, Key::Tab] {
        let mut s = with_a_box();
        slash(&mut s, "/onte");
        s.key(key);
        s.key(Key::Enter);
        assert!(s.menu().is_none());
        if key == Key::Down {
            assert_eq!(s.boxed().text, "/context");
        }
    }
    let mut s = with_a_box();
    slash(&mut s, "/ont");
    s.key(Key::Down);
    slash(&mut s, "e");
    assert!(s.menu().unwrap().sends(), "a letter more, and nobody went there");
    // What has no command goes as it is, and the talk is scrolled as without a menu.
    let mut s = with_a_box();
    slash(&mut s, "/xyz");
    assert_eq!(names(&s).unwrap(), Vec::<String>::new());
    let cursor = s.screen.as_ref().unwrap().cursor;
    s.key(Key::Up);
    assert_eq!(s.screen.as_ref().unwrap().cursor, cursor - 1);
    assert_eq!(s.key(Key::Enter), sent("/xyz"));
}

#[test]
fn esc_lets_the_menu_go_until_another_slash_begins_a_prompt() {
    let mut s = with_a_box();
    slash(&mut s, "/com");
    assert_eq!(s.key(Key::Esc), None);
    assert_eq!((s.boxed().text.as_str(), names(&s)), ("/com", None));
    slash(&mut s, "p");
    s.key(Key::Backspace);
    assert_eq!(names(&s), None, "it stays away");
    let mut other = with_a_box();
    slash(&mut other, "/com");
    other.key(Key::Esc);
    assert_eq!(other.key(Key::Esc), Some(Action::Close), "as without one");
    for _ in 0..4 {
        s.key(Key::Backspace);
    }
    assert_eq!(s.boxed().text, "");
    slash(&mut s, "/");
    assert_eq!(names(&s).unwrap().len(), 4);
    // It goes with a blank, a second slash and with the slash itself.
    for text in ["/compact ", "/etc/", "say /co"] {
        s.key(Key::Ctrl('l'));
        assert_eq!(names(&s), None);
        slash(&mut s, text);
        assert_eq!(names(&s), None, "{text}");
    }
    s.key(Key::Ctrl('l'));
    s.paste("/compact and keep the numbers");
    assert_eq!((names(&s), s.commands_to_ask()), (None, None));
}

#[test]
fn a_list_that_is_on_its_way_or_that_nobody_has_changes_no_key() {
    use saarthi_core::commands::CommandList;
    let sent = |text: &str| Some(Action::Prompt { node: "a".into(), session: "s1".into(), text: text.into() });
    let mut s = with_a_box();
    s.key(Key::Char('/'));
    let (of, id) = s.commands_to_ask().unwrap();
    assert_eq!((of.as_str(), s.commands_to_ask()), ("s1", None), "asked for once");
    s.key(Key::Char('c'));
    assert!(names(&s).is_none() && s.commands_to_ask().is_none());
    assert_eq!(s.key(Key::Enter), sent("/c"));
    // The answer comes after it went, and to another slash.
    s.commands_arrived(id, Ok(some_commands()));
    s.key(Key::Char('/'));
    s.commands_arrived(id, Ok(some_commands()));
    assert_eq!(names(&s), None);
    let (_, id) = s.commands_to_ask().unwrap();
    s.commands_arrived(id, Ok(some_commands()));
    assert_eq!(names(&s).unwrap().len(), 4);
    // None, and why: nobody is told, and Esc goes back as ever.
    let unlisted = CommandList { unlisted: "a session at a terminal does not say".into(), ..Default::default() };
    for got in [Ok(unlisted), Ok(CommandList::default()), Err("the hub did not answer in time".to_string())] {
        let mut s = with_a_box();
        s.key(Key::Char('/'));
        let (_, id) = s.commands_to_ask().unwrap();
        s.commands_arrived(id, got);
        assert!(names(&s).is_none() && s.status.is_none() && s.commands_to_ask().is_none());
        assert_eq!(s.key(Key::Esc), Some(Action::Close));
    }
    // One that ended is resumed by what is typed, and has nobody to ask.
    let mut s = with_a_box();
    s.live.sessions.remove("s1");
    s.key(Key::Char('/'));
    assert_eq!(s.commands_to_ask(), None);
}

#[test]
fn the_menu_goes_when_something_needs_the_person_and_comes_by_a_key_alone() {
    let mut s = with_a_box();
    slash(&mut s, "/com");
    s.key(Key::Down);
    s.apply(Change::PendingOpened { pending: pending("p1", r#"{"command": "ls"}"#) });
    assert_eq!(names(&s), None);
    let cursor = s.screen.as_ref().unwrap().choice;
    s.key(Key::Down);
    assert_ne!(s.screen.as_ref().unwrap().choice, cursor, "the key is for what is asked");
    s.apply(Change::PendingClosed { pending_id: "p1".into() });
    assert_eq!(
        (s.boxed().text.as_str(), names(&s)),
        ("/com", None),
        "it does not come under a key that was for the answer"
    );
    slash(&mut s, "p");
    assert_eq!(names(&s).unwrap().len(), 2);
    // A prompt that was not taken stands in the box again, and no menu over it.
    let mut s = with_a_box();
    slash(&mut s, "/xyz");
    let action = s.key(Key::Enter).unwrap();
    s.went(&action, Err("the machine is away".into()));
    assert_eq!((s.boxed().text.as_str(), names(&s)), ("/xyz", None));
    // In another session's box there is none of this one's.
    slash(&mut s, "z");
    s.open("a", "s2", 3);
    assert_eq!((names(&s), s.command_takes()), (None, None));
    // Come back to, it has its words and no menu, until one types on; an answer that was late is nobody's.
    let mut s = with_a_box();
    s.key(Key::Char('/'));
    let (_, late) = s.commands_to_ask().unwrap();
    s.open("a", "s1", 40);
    s.commands_arrived(late, Ok(some_commands()));
    assert_eq!((s.boxed().text.as_str(), names(&s)), ("/", None));
    slash(&mut s, "c");
    assert_eq!(names(&s).unwrap().len(), 4);
    // An agent's conversation is only read.
    let mut s = with_a_box();
    slash(&mut s, "/");
    s.screen.as_mut().unwrap().agent = Some("a1".into());
    assert_eq!(names(&s), None);
}
