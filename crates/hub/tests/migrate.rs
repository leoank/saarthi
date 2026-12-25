//! `migrate-v1`: a database as a hub of 0.28.8 to 0.29 made it, read into one of today's. The old
//! migrations make the old file, and what is asked of the new one is asked of the hub's own store.

use std::path::{Path, PathBuf};

use saarthi_hub::db::Db;
use saarthi_hub::migrate;
use saarthi_hub::stats::{GroupBy, Scope, compute};
use saarthi_proto::event::v2::{Reason, RecordKind, fact::Body};
use serde_json::{Value, json};
use sqlx::Connection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode};

struct V1 {
    c: SqliteConnection,
    path: PathBuf,
    seq: i64,
}

/// 2026-12-01T00:00:00Z
const T0: i64 = 1_796_083_200_000;

impl V1 {
    async fn new(dir: &Path) -> Self {
        let path = dir.join("old #1.db");
        let options =
            SqliteConnectOptions::new().filename(&path).create_if_missing(true).journal_mode(SqliteJournalMode::Wal);
        let mut c = SqliteConnection::connect_with(&options).await.unwrap();
        sqlx::migrate!("./migrations-v1").run(&mut c).await.unwrap();
        let mut v1 = Self { c, path, seq: T0 * 1000 };
        v1.sql(&format!(
            "INSERT INTO nodes (id, name, version, first_seen_ms, last_seen_ms) VALUES ('n1', 'mac', '0.29.0', 1, {T0})"
        ))
        .await;
        v1
    }

    async fn sql(&mut self, sql: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&mut self.c).await.unwrap();
    }

    async fn session(&mut self, id: &str, parent: &str) {
        self.sql(&format!(
            "INSERT INTO sessions (node_id, id, harness, cwd, transcript_path, launch, pid, account_label, status, started_ms, ended_ms, title, title_source, git_branch, parent_id, launched_by, labels)
             VALUES ('n1', '{id}', 'claude-code', '/w/{id}', '/t/{id}.jsonl', 'LAUNCH_BARE', 7, '', 'SESSION_STATUS_IDLE', {T0}, {T0} + 9000, 'Title {id}', 'name', 'main', '{parent}', 'node:mac', '{{\"job\":\"7\"}}')"
        ))
        .await;
    }

    async fn event(&mut self, session: &str, source: &str, kind: &str, payload: &Value) {
        self.seq += 1;
        let line = (source == "TRANSCRIPT").then(|| payload["uuid"].as_str().unwrap().to_string());
        sqlx::query("INSERT INTO events (node_id, seq, session_id, time_ms, source, kind, payload, line_id) VALUES ('n1', ?1, ?2, ?3, ?4, ?5, ?6, ?7)")
            .bind(self.seq)
            .bind(session)
            .bind(T0 + self.seq % 1000)
            .bind(format!("EVENT_SOURCE_{source}"))
            .bind(kind)
            .bind(payload.to_string())
            .bind(line)
            .execute(&mut self.c)
            .await
            .unwrap();
    }

    async fn line(&mut self, session: &str, line: Value) {
        let kind = line["type"].as_str().unwrap().to_string();
        self.event(session, "TRANSCRIPT", &kind, &line).await;
    }

    async fn hook(&mut self, session: &str, name: &str, rest: Value) {
        let mut v = json!({"hook_event_name": name, "session_id": session, "cwd": "/w"});
        v.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
        self.event(session, "HOOK", name, &v).await;
    }
}

fn user(uuid: &str, prompt: &str, text: &str) -> Value {
    json!({"type": "user", "uuid": uuid, "promptId": prompt, "parentUuid": format!("before {uuid}"), "timestamp": "2026-12-01T00:00:01Z",
        "message": {"role": "user", "content": text}})
}

fn answer(uuid: &str, message: &str, text: &str) -> Value {
    json!({"type": "assistant", "uuid": uuid, "timestamp": "2026-12-01T00:00:05Z", "requestId": format!("r-{message}"), "message": {"id": message,
        "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}],
        "usage": {"input_tokens": 10, "output_tokens": 5}}})
}

/// A session of each kind there is: worked in, forked from it, thinned, and deleted.
async fn record(dir: &Path) -> V1 {
    let mut v1 = V1::new(dir).await;
    v1.session("one", "").await;
    v1.event(
        "one",
        "DAEMON",
        "meta",
        &json!({"title": "Title one", "title_source": "name", "git_branch": "main", "parent_id": ""}),
    )
    .await;
    v1.hook("one", "UserPromptSubmit", json!({"prompt_id": "p1"})).await;
    v1.line("one", user("u1", "p1", "fix the parser")).await;
    let call = json!({"type": "assistant", "uuid": "a1", "message": {"id": "m1", "model": "claude-opus-5-5", "stop_reason": "tool_use",
        "content": [{"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": "/w/p.rs", "old_string": "a", "new_string": "b"}}],
        "usage": {"input_tokens": 10, "output_tokens": 1}}});
    v1.line("one", call).await;
    v1.hook("one", "PreToolUse", json!({"tool_use_id": "t1", "tool_name": "Edit"})).await;
    v1.hook("one", "PostToolUse", json!({"tool_use_id": "t1", "duration_ms": 12, "permission_mode": "plan", "tool_response": {"originalFile": "old text"}})).await;
    v1.line(
        "one",
        json!({"type": "user", "uuid": "r1", "toolUseResult": {"originalFile": null},
        "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "done"}]}}),
    )
    .await;
    // The Stop is there before the last line of its turn.
    v1.hook("one", "Stop", json!({"prompt_id": "p1", "last_assistant_message": "Fixed."})).await;
    v1.line("one", answer("a2", "m2", "Fixed.")).await;
    v1.event("one", "DAEMON", "usage", &json!({"claude-opus-5-5": {"messages": 2}})).await;
    // Refused by the API: nothing but its line says so.
    v1.hook("one", "UserPromptSubmit", json!({"prompt_id": "p2"})).await;
    v1.line("one", user("u2", "p2", "and the docs")).await;
    v1.line("one", json!({"type": "assistant", "uuid": "a3", "isApiErrorMessage": true,
        "message": {"id": "x", "model": "<synthetic>", "usage": {}, "content": [{"type": "text", "text": "overloaded"}]}})).await;
    let mut summary = user("u3", "p3", "This session is being continued");
    summary["isCompactSummary"] = true.into();
    v1.line("one", summary).await;
    v1.sql(&format!(
        "INSERT INTO pending (node_id, id, session_id, kind, tool_name, tool_input, created_ms, closed_ms, reason, resolution)
         VALUES ('n1', 'q1', 'one', 'PENDING_KIND_PERMISSION', 'Edit', '{{}}', {T0} + 4, {T0} + 5, 'RELEASE_REASON_RESOLVED', '{{\"by\":\"phone\",\"decision\":\"allow\"}}');
         INSERT INTO pending (node_id, id, session_id, kind, tool_name, tool_input, created_ms)
         VALUES ('n1', 'q2', 'one', 'PENDING_KIND_QUESTION', 'AskUserQuestion', '{{}}', {T0} + 6);"
    ))
    .await;

    // A fork: the parent's first turn again, then its own.
    v1.session("fork", "one").await;
    v1.line("fork", user("u1", "p1", "fix the parser")).await;
    v1.line("fork", json!({"type": "assistant", "uuid": "a1", "message": {"id": "m1", "model": "claude-opus-5-5", "content": [], "usage": {"input_tokens": 10, "output_tokens": 1}}})).await;
    v1.hook("fork", "UserPromptSubmit", json!({"prompt_id": "f1"})).await;
    v1.line("fork", user("f1", "f1", "another way")).await;
    v1.line("fork", answer("f2", "mf", "Done.")).await;
    v1.hook("fork", "Stop", json!({"prompt_id": "f1", "last_assistant_message": "Done."})).await;

    // Thinned: its first line is there, and what was counted of the rest.
    v1.session("thin", "").await;
    v1.line("thin", user("t1", "p", "long ago")).await;
    v1.line("thin", user("t2", "p'", "gone")).await;
    v1.line("thin", answer("t3", "mt", "gone")).await;
    v1.event(
        "thin",
        "DAEMON",
        "usage",
        &json!({"claude-opus-5-5": {"messages": 3, "input_tokens": 30}, "<synthetic>": {"messages": 1}}),
    )
    .await;
    v1.sql("DELETE FROM events WHERE session_id = 'thin' AND line_id IN ('t2', 't3')").await;
    v1.sql(&format!(
        "INSERT INTO deleted_sessions (node_id, session_id, deleted_ms) VALUES ('n1', 'gone', 5);
         INSERT INTO session_accounts VALUES ('n1', 'one', 'work', {T0});
         INSERT INTO answer_accounts VALUES ('r-m2', 'n1', 'personal', {T0});
         INSERT INTO drafts VALUES ('n1', 'one', 'half a thought', 5, 'phone'), ('', 'new:me', 'new', 6, 'phone');
         INSERT INTO policies VALUES ('p', 'forbid (principal, action, resource == Saarthi::Session::\"n1/one\");', 1, 'me');
         INSERT INTO people (name, role, created_ms, created_by) VALUES ('ana', 'member', 1, 'me');
         INSERT INTO health VALUES ('n1', {T0} - 8 * 86400000, 'cpu', 1), ('n1', {T0} - 5, 'cpu', 2);"
    ))
    .await;
    v1
}

fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[tokio::test]
async fn an_old_record_is_read_into_a_new_file_whole() {
    let dir = tempfile::tempdir().unwrap();
    let v1 = record(dir.path()).await;
    let (old, new) = (v1.path.clone(), dir.path().join("new.db"));
    v1.c.close().await.unwrap();
    let before = bytes(&old);
    // What a run that was stopped left behind is in nobody's way.
    std::fs::write(dir.path().join("new.db.part"), "half").unwrap();
    let report = migrate::run(&old, &new).await.unwrap();
    assert_eq!(bytes(&old), before, "the old file was written to");
    assert!(!dir.path().join("new.db.part").exists());
    let said = |what| report.get(what);
    assert_eq!((said("sessions"), said("requests"), said("lines of those, stored once now")), (3, 2, 2), "\n{report}");

    // It is there: a second run is refused, and so is a file of today's as the old one.
    let again = migrate::run(&old, &new).await.unwrap_err().to_string();
    assert!(again.contains("there already"), "{again}");
    let db = Db::open(&new).await.unwrap();
    let wrong = migrate::run(&new, &dir.path().join("other.db")).await.unwrap_err().to_string();
    assert!(wrong.contains("not a database of a hub from"), "{wrong}");

    let sessions = db.history("", i64::MAX, 9, &Default::default()).await.unwrap();
    let named = |own: &str| sessions.iter().find(|(s, ..)| s.harness_session == own).unwrap();
    let (one, first, usage) = named("one");
    assert!(one.id.starts_with("s_") && one.node_id == "n1");
    assert_eq!((one.title.as_str(), one.git_branch.as_str(), first.as_str()), ("Title one", "main", "fix the parser"));
    assert_eq!(
        (one.last_reply.as_str(), one.labels["job"].as_str(), one.launched_by.as_str()),
        ("overloaded", "7", "node:mac")
    );
    let usage: Value = serde_json::from_str(usage).unwrap();
    assert_eq!(
        (&usage["claude-opus-5-5"]["messages"], &usage["claude-opus-5-5"]["output_tokens"]),
        (&json!(2), &json!(6))
    );

    // Its turns, each end after its last line; its records; what only a hook had.
    let events = db.session_events(&one.id, 0, 100).await.unwrap();
    let mut told = Vec::new();
    for (e, r) in &events {
        told.extend(r.iter().map(|r| match r.kind() {
            RecordKind::Hook => "hook".to_string(),
            _ => r.id.clone(),
        }));
        for f in &e.facts {
            match f.body.as_ref().unwrap() {
                Body::Turn(t) => told.push(match &t.ended {
                    None => format!("{} begins", t.id),
                    Some(e) => format!("{} {:?} {}{} after {}", t.id, e.reason(), e.reply, e.error, e.last_record),
                }),
                Body::Item(i) if i.tool.as_ref().is_some_and(|t| t.made.is_some()) => {
                    told.push(format!("{} made", i.id))
                }
                Body::Request(r) => told.push(format!("{} asks", r.id)),
                Body::Closed(c) => told.push(format!("{} {} by {}", c.id, c.decision, c.by)),
                _ => {}
            }
        }
    }
    let order = |a: &str, b: &str| {
        let at = |x: &str| told.iter().position(|t| t == x).unwrap_or_else(|| panic!("no {x} in {told:#?}"));
        assert!(at(a) < at(b), "{a} is not before {b} in {told:#?}");
    };
    order("p1 begins", "u1");
    order("a2", "p1 Done Fixed. after a2");
    order("a3", "p2 Error overloaded after a3");
    order("t1 made", "t1");
    order("q1 asks", "q1 allow by phone");
    assert_eq!(told.iter().filter(|t| *t == "hook").count(), 3, "two prompts and a Stop: {told:?}");
    let first_end = db.turn_end_after(&one.id, 0).await.unwrap().unwrap();
    assert_eq!((first_end.1.reason(), first_end.1.reply.as_str()), (Reason::Done, "Fixed."));
    assert_eq!(db.open_pendings().await.unwrap().iter().map(|(_, p)| p.id.as_str()).collect::<Vec<_>>(), ["q2"]);

    // The fork reads the parent's lines through it, and goes on from there.
    let fork = &named("fork").0;
    assert_eq!((fork.parent_id.as_str(), named("fork").1.as_str()), (one.id.as_str(), "fix the parser"));
    let lines: Vec<String> = db
        .transcript(&fork.id, 0, 99)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, l)| serde_json::from_str::<Value>(&l).unwrap()["uuid"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(lines, ["u1", "a1", "f1", "f2"]);
    let end = db.turn_end_after(&fork.id, 0).await.unwrap().unwrap();
    assert_eq!((end.1.reply.as_str(), end.1.last_record.as_str()), ("Done.", "f2"));

    // Counted: what was asked, once, with what was counted of lines that are gone.
    let scope = Scope { until_ms: i64::MAX, ..Default::default() };
    let rows = db.stats_rows(&scope).await.unwrap();
    let prompts = |own: &str| rows.prompts.get(&("n1".into(), named(own).0.id.clone())).map_or(0, Vec::len);
    assert_eq!((prompts("one"), prompts("fork"), prompts("thin")), (2, 1, 2));
    let by = compute(&rows, &GroupBy::Account);
    let mut by: Vec<(&str, u64)> = by.groups.iter().map(|g| (g.key.as_str(), g.messages)).collect();
    by.sort();
    assert_eq!(
        by,
        [("own login", 2), ("personal", 1), ("work", 1)],
        "m1; m2 as the relay saw it; the fork's and the thinned one's"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&named("thin").2).unwrap(),
        json!({"claude-opus-5-5": {"messages": 3, "input_tokens": 30}})
    );
    let found = |q: &'static str| {
        let db = db.clone();
        async move {
            db.search(q, "", 9, T0, &Default::default())
                .await
                .unwrap()
                .into_iter()
                .map(|h| h.session.harness_session)
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(found("parser").await, ["one"], "in the session that wrote it");
    assert_eq!(found("title thin").await, ["thin"]);

    // What is beside the sessions.
    let (text, _) = (db.policies().await.unwrap().remove(0).1, ());
    assert!(text.contains(&format!("n1/{}\"", one.id)), "{text}");
    let draft = |key: (String, String)| {
        let db = db.clone();
        async move { db.draft(&key, "", "").await.unwrap().text }
    };
    assert_eq!(draft(("n1".into(), one.id.clone())).await, "half a thought");
    assert_eq!(draft((String::new(), "new:me".into())).await, "new");
    assert_eq!(db.health_since("n1", 0).await.unwrap().len(), 1);
    assert_eq!(
        db.register_node("mac", "0.30.0", 5).await.unwrap(),
        ("n1".to_string(), v1.seq as u64),
        "what was sent is known"
    );
    // Its node says the session and its lines again: the one it was.
    let mut again = one.clone();
    again.id = "s_the_nodes_own".into();
    assert_eq!(db.session_id("n1", &again).await.unwrap(), one.id);
    again.harness_session = "gone".into();
    let gone = db.session_id("n1", &again).await.unwrap();
    assert!(gone.starts_with("s_") && db.is_deleted("n1", &gone));
}

/// Two sessions with the same answers, and retention dropped the lines of the one they counted for: they
/// still count for it, and its total is what its node last said.
#[tokio::test]
async fn what_a_thinned_session_was_counted_for_stays_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let mut v1 = V1::new(dir.path()).await;
    for id in ["first", "second"] {
        v1.session(id, "").await;
        v1.line(id, user("u", "p", "go")).await;
        v1.line(id, answer("a", "m", "gone")).await;
        v1.event(id, "DAEMON", "usage", &json!({"claude-opus-5-5": {"messages": 1, "output_tokens": 5}})).await;
    }
    // A third that had them too, and was counted for none.
    v1.session("third", "").await;
    v1.event("third", "DAEMON", "usage", &json!({"claude-opus-5-5": {"messages": 1, "output_tokens": 5}})).await;
    v1.line("third", user("u3", "p", "go")).await;
    v1.sql(
        "DELETE FROM events WHERE session_id = 'first' AND source = 'EVENT_SOURCE_TRANSCRIPT' AND kind = 'assistant'",
    )
    .await;
    let (old, new) = (v1.path.clone(), dir.path().join("new.db"));
    v1.c.close().await.unwrap();
    migrate::run(&old, &new).await.unwrap();
    let db = Db::open(&new).await.unwrap();
    for (s, _, usage) in db.history("", i64::MAX, 9, &Default::default()).await.unwrap() {
        let usage: Value = serde_json::from_str(&usage).unwrap();
        assert_eq!(usage["claude-opus-5-5"]["output_tokens"], 5, "{}", s.harness_session);
    }
    let rows = db.stats_rows(&Scope { until_ms: i64::MAX, ..Default::default() }).await.unwrap();
    let counted: Vec<&str> = rows.sessions.iter().map(|s| s.harness_session.as_str()).collect();
    assert_eq!(counted, ["first"]);
}

/// A hub that writes while its file is read makes a record of no moment.
#[tokio::test]
async fn an_old_hub_still_running_is_noticed_and_a_later_run_does_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut v1 = record(dir.path()).await;
    let (old, new) = (v1.path.clone(), dir.path().join("new.db"));
    // Its last commits are in the file beside it, as a hub leaves them that was killed.
    assert!(std::fs::metadata(dir.path().join("old #1.db-wal")).unwrap().len() > 0);
    let run = migrate::run(&old, &new);
    tokio::pin!(run);
    let done = loop {
        tokio::select! {
            done = &mut run => break done,
            _ = tokio::time::sleep(std::time::Duration::from_millis(1)) => {
                v1.sql("UPDATE nodes SET last_seen_ms = last_seen_ms + 1").await;
            }
        }
    };
    let e = done.unwrap_err().to_string();
    assert!(e.contains("stop the hub"), "{e}");
    assert!(!new.exists());
    assert_eq!(migrate::run(&old, &new).await.unwrap().get("sessions"), 3);
}

/// A table that a level lacks, or a column, is left at what a new hub has.
#[tokio::test]
async fn a_file_of_a_lower_level_is_read_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut v1 = record(dir.path()).await;
    v1.sql("DROP TABLE answer_accounts; DROP TABLE push_endpoints; ALTER TABLE nodes DROP COLUMN app;").await;
    let (old, new) = (v1.path.clone(), dir.path().join("new.db"));
    v1.c.close().await.unwrap();
    let report = migrate::run(&old, &new).await.unwrap();
    assert_eq!((report.get("sessions"), report.get("tables the old file lacks")), (3, 2));
    // And a hub will not start on the old one.
    let e = Db::open(&old).await.err().unwrap().to_string();
    assert!(e.contains("migrate-v1"), "{e}");
}
