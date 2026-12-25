//! What a fork reads of its parent and what it adds (ADR-0099), end to end on loopback with a stand-in for
//! claude that writes a turn's lines as claude does: it inherits the conversation up to its point,
//! stores only what it said itself, stays whole when its parent goes and when its own transcript is lost, and
//! is cut where it was asked to be.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{HubProc, NodeProc, own_id, req, start_spawning_node};
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use serde_json::{Value, json};
use tonic::transport::Channel;

const HOLD: Duration = Duration::from_secs(30);

/// Answers a prompt in its session's transcript: the prompt's line, the answer's and the one that closes the
/// turn, chained to what is there. One with TOOL in it is answered after a call, and one with HANG in it never,
/// only written down. Its lines have whole seconds, so the first waits for one to pass: none may be from before
/// the session was started, as a copied one is.
const CLAUDE: &str = r##"#!/bin/sh
while [ $# -gt 0 ]; do case "$1" in --resume|--session-id) id=$2 ;; esac; shift; done
file="CONFIG/projects/$(pwd | sed 's/[^A-Za-z0-9]/-/g')/$id.jsonl"
n=0
add() {
  last=$(tail -1 "$file" 2>/dev/null | sed 's/.*"uuid":"\([^"]*\)".*/\1/')
  [ $n = 0 ] && sleep 1.1
  n=$((n + 1))
  printf '{"parentUuid":"%s","isSidechain":false,%s,"uuid":"%s","timestamp":"%s","cwd":"%s","sessionId":"%s"}\n' \
    "$last" "$1" "$id-$n-$$" "$(date -u +%Y-%m-%dT%H:%M:%S.000Z)" "$(pwd)" "$id" >> "$file"
}
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  mkdir -p "$(dirname "$file")"
  said=$(printf '%s' "$line" | sed 's/.*"content":"\([^"]*\)".*/\1/')
  add '"type":"user","message":{"role":"user","content":"'"$said"'"}'
  case "$said" in *HANG*) continue ;;
    *TOOL*)
      add '"type":"assistant","message":{"id":"t-'"$id-$n-$$"'","model":"claude-haiku-4-5","role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use","id":"toolu_'"$n"'","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":10,"output_tokens":7}}'
      add '"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_'"$((n - 1))"'","content":"a b"}]}' ;;
  esac
  add '"type":"assistant","message":{"id":"m-'"$id-$n-$$"'","model":"claude-haiku-4-5","role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"did '"$said"'"}],"usage":{"input_tokens":10,"output_tokens":7}}'
  add '"type":"system","subtype":"turn_duration","durationMs":5'
  echo '{"type":"result","subtype":"success"}'
done
"##;

struct Fleet {
    dir: PathBuf,
    c: ControlServiceClient<Channel>,
    hub: Option<HubProc>,
    _nodes: Vec<NodeProc>,
    _tmp: tempfile::TempDir,
}

impl Fleet {
    /// A hub and the nodes of these tokens, each with a home of its own named after its token.
    async fn start(tokens: &[&str], profiles: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let (hub, addr) = HubProc::start(&dir.join("hub.db"), "127.0.0.1:0");
        let mut nodes = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            let home = dir.join(token);
            std::fs::create_dir_all(home.join("work/app")).unwrap();
            let claude = home.join("claude");
            let text = CLAUDE.replace("CONFIG", &home.join(".claude").to_string_lossy());
            std::fs::write(&claude, text).unwrap();
            std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
            // The first has the profiles.
            let profiles = if i == 0 { profiles } else { "" };
            let contained = saarthi_node::spawner::Contained {
                profiles: saarthi_node::containment::Profiles::parse(profiles, &home).unwrap(),
                ..Default::default()
            };
            let (config, root) = (home.join(".claude"), [home.join("work")]);
            let claude = claude.to_string_lossy();
            nodes.push(start_spawning_node(&addr, token, &config, HOLD, &claude, &root, contained).await);
        }
        let c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
        Self { dir, c, hub: Some(hub), _nodes: nodes, _tmp: tmp }
    }

    async fn node(&self, name: &str) -> String {
        loop {
            let nodes = self.c.clone().list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
            if let Some(n) = nodes.into_iter().find(|n| n.name == name && n.connected) {
                return n.id;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn app(&self, token: &str) -> String {
        self.dir.join(token).join("work/app").to_string_lossy().into_owned()
    }

    async fn file(&self, token: &str, cwd: &str, id: &str) -> PathBuf {
        let own = own_id(&mut self.c.clone(), id).await;
        saarthi_node::sessions::transcript_path(&self.dir.join(token).join(".claude"), cwd, &own)
    }

    async fn about(&self, node: &str, id: &str) -> SessionAboutResponse {
        let about = SessionAboutRequest { node_id: node.into(), session_id: id.into() };
        self.c.clone().session_about(req(about)).await.unwrap().into_inner()
    }

    /// Prompts a session and waits for the turn to end, with which it has so many lines of its own.
    async fn turn(&self, node: &str, id: &str, text: &str, lines: u64) {
        let prompt =
            PromptRequest { node_id: node.into(), session_id: id.into(), text: text.into(), ..Default::default() };
        let r = self.c.clone().prompt(req(prompt)).await.unwrap().into_inner();
        assert!(r.ok, "{}", r.error);
        self.has(node, id, lines).await;
    }

    /// Waits for the hub to have so many lines of a session's own, and the end of its last turn.
    async fn has(&self, node: &str, id: &str, lines: u64) {
        // Its claude is a shell that starts some twenty programs a turn, and a busy machine stands still at times.
        for _ in 0..3000 {
            if self.about(node, id).await.transcript_lines >= lines {
                let wait =
                    AwaitTurnRequest { node_id: node.into(), session_id: id.into(), after_seq: 0, timeout_s: 20 };
                assert!(self.c.clone().await_turn(req(wait)).await.unwrap().into_inner().done);
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the hub never had {lines} lines of {id}: {:?}", self.about(node, id).await);
    }

    async fn fork(&self, r: ForkRequest) -> CommandResponse {
        self.c.clone().fork(req(r)).await.unwrap().into_inner()
    }

    async fn end(&self, node: &str, id: &str) {
        let kill = KillRequest { node_id: node.into(), session_id: id.into() };
        assert!(self.c.clone().kill(req(kill)).await.unwrap().into_inner().ok);
        loop {
            let all = ListSessionsRequest { include_ended: true, ..Default::default() };
            let all = self.c.clone().list_sessions(req(all)).await.unwrap().into_inner().sessions;
            if all.iter().any(|s| s.id == id && s.ended_ms.is_some()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The lines a client that opens a session is sent, by their ids, with the seq of each.
    async fn opened(&self, node: &str, id: &str) -> Vec<(u64, String)> {
        let open = StreamSessionRequest { node_id: node.into(), session_id: id.into(), ..Default::default() };
        let mut stream = self.c.clone().stream_session(req(open)).await.unwrap().into_inner();
        let mut out = Vec::new();
        // It goes on live: over when nothing more comes.
        while let Ok(Ok(Some(e))) = tokio::time::timeout(Duration::from_millis(700), stream.message()).await {
            assert_eq!(e.session, id);
            if !e.from_record.is_empty() {
                out.push((e.seq, e.from_record));
            }
        }
        out
    }

    async fn found(&self, query: &str) -> Vec<String> {
        let search = SearchRequest { query: query.into(), ..Default::default() };
        let hits = self.c.clone().search(req(search)).await.unwrap().into_inner().hits;
        hits.into_iter().map(|h| h.session.unwrap().id).collect()
    }
}

/// A long conversation as claude writes one: prompts, thinking, a call and its result, an answer.
fn conversation(cwd: &str, session: &str, turns: usize) -> String {
    let (mut out, mut last, mut minute) = (String::new(), String::new(), 0);
    let mut say = |id: String, kind: &str, message: Value| {
        let mut v = json!({"parentUuid": last, "isSidechain": false, "type": kind, "uuid": id, "cwd": cwd,
            "sessionId": session, "gitBranch": "main",
            "timestamp": format!("2026-12-2{}T{:02}:{:02}:00.000Z", 1 + minute / 1440, minute / 60 % 24, minute % 60)});
        minute += 1;
        v.as_object_mut().unwrap().extend(message.as_object().unwrap().clone());
        out += &format!("{v}\n");
        last = id;
    };
    for t in 0..turns {
        let answer = |n: u32, stop: &str, block: Value| {
            json!({"message": {"id": format!("m{t}-{n}"), "model": "claude-opus-5-5", "role": "assistant",
                "stop_reason": stop, "content": [block], "usage": {"input_tokens": 100, "output_tokens": 50}}})
        };
        let words = format!("ancestral{t} {}", "words ".repeat(150));
        say(format!("p{t}"), "user", json!({"message": {"role": "user", "content": words}}));
        let thinking = json!({"type": "thinking", "thinking": format!("I look in {cwd}."), "signature": "Sig=="});
        say(format!("t{t}"), "assistant", answer(0, "tool_use", thinking));
        let call = json!({"type": "tool_use", "id": format!("toolu_{t}"), "name": "Bash",
            "input": {"command": format!("cat {cwd}/f{t}")}});
        say(format!("c{t}"), "assistant", answer(0, "tool_use", call));
        let result = json!({"type": "tool_result", "tool_use_id": format!("toolu_{t}"), "content": "x".repeat(2000)});
        say(format!("r{t}"), "user", json!({"message": {"role": "user", "content": [result]}}));
        say(format!("a{t}"), "assistant", answer(1, "end_turn", json!({"type": "text", "text": format!("found{t}")})));
        say(format!("d{t}"), "system", json!({"subtype": "turn_duration", "durationMs": 5}));
    }
    out
}

fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn ids(lines: &[Value]) -> Vec<String> {
    lines.iter().map(|l| l["uuid"].as_str().unwrap().to_string()).collect()
}

/// A session of the first node with `turns` turns already behind it, all of them the hub's.
async fn long_session(f: &Fleet, node: &str, token: &str, turns: usize, profile: &str) -> String {
    let cwd = f.app(token);
    let spawn = SpawnRequest { node_id: node.into(), cwd: cwd.clone(), profile: profile.into(), ..Default::default() };
    let id = f.c.clone().spawn(req(spawn)).await.unwrap().into_inner().session_id;
    let file = f.file(token, &cwd, &id).await;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, conversation(&cwd, &own_id(&mut f.c.clone(), &id).await, turns)).unwrap();
    f.turn(node, &id, "the last of the parent", turns as u64 * 6 + 3).await;
    id
}

/// The measure of the plan's phase B: ten forks of one long session add to the record what each wrote.
#[tokio::test(flavor = "multi_thread")]
async fn ten_forks_of_a_long_session_add_only_what_each_of_them_wrote() {
    const TURNS: usize = 300;
    let mut f = Fleet::start(&["t-node", "t-node-2"], "").await;
    let (a, b) = (f.node("test-node").await, f.node("other-node").await);
    let parent = long_session(&f, &a, "t-node", TURNS, "").await;
    let whole = f.about(&a, &parent).await;
    assert_eq!(whole.transcript_lines, TURNS as u64 * 6 + 3);
    let conversation = f.opened(&a, &parent).await;

    // Five where it is, five on another machine.
    let mut forks = Vec::new();
    for i in 0..10 {
        let (to, token) = if i % 2 == 0 { (&a, "t-node") } else { (&b, "t-node-2") };
        let fork = ForkRequest {
            node_id: a.clone(),
            session_id: parent.clone(),
            to_node_id: to.clone(),
            cwd: f.app(token),
            prompt: format!("offspring{i} goes another way"),
            ..Default::default()
        };
        let r = f.fork(fork).await;
        assert!(r.ok, "{}", r.error);
        forks.push((to.clone(), token, r.session_id));
    }
    for (node, _, id) in &forks {
        f.has(node, id, 4).await;
    }
    let mut added = 0;
    for (node, _, id) in &forks {
        let own = f.about(node, id).await;
        // The notice, the prompt, the answer and what closes the turn.
        assert_eq!(own.transcript_lines, 4, "{own:?}");
        assert!(own.bytes < 4_000, "{own:?}");
        let lineage = own.lineage.expect("written down by the hub");
        assert_eq!((lineage.parent_id.as_str(), lineage.node_id.as_str()), (parent.as_str(), a.as_str()));
        added += own.bytes;
    }
    println!("parent: {} lines, {} bytes; ten forks added {added} bytes", whole.transcript_lines, whole.bytes);
    assert!(added * 50 < whole.bytes, "{added} of {}", whole.bytes);

    // Each opens with the whole conversation at the seqs the parent has it at, and then its own.
    let whole_forks = async |f: &Fleet, when: &str| {
        for (node, _, id) in &forks {
            let opened = f.opened(node, id).await;
            assert_eq!(opened.len(), conversation.len() + 4, "{id} {when}");
            assert_eq!(opened[..conversation.len()], conversation, "{id} {when}");
        }
    };
    whole_forks(&f, "at first").await;

    // What was said is found where it was said, and counted once.
    assert_eq!(f.found("ancestral7").await, std::slice::from_ref(&parent));
    assert_eq!(f.found("offspring3").await, std::slice::from_ref(&forks[3].2));
    let stats = f.c.clone().stats(req(StatsRequest::default())).await.unwrap().into_inner().total.unwrap();
    // Two messages a turn, the parent's last, and one for each fork.
    assert_eq!((stats.messages, stats.turns), (TURNS as u64 * 2 + 1 + 10, TURNS as u32 + 1 + 10));
    let history = HistoryRequest { limit: 50, ..Default::default() };
    let listed = f.c.clone().history(req(history)).await.unwrap().into_inner().sessions;
    let messages = |id: &str| {
        let h = listed.iter().find(|h| h.session.as_ref().unwrap().id == id).unwrap();
        h.spent.iter().map(|m| m.messages).sum::<u64>()
    };
    assert_eq!((messages(&parent), messages(&forks[0].2)), (TURNS as u64 * 2 + 1, TURNS as u64 * 2 + 2));

    // The parent goes: the forks, which are at work, are whole all the same, and go on.
    f.end(&a, &parent).await;
    let gone = DeleteSessionRequest { node_id: a.clone(), session_id: parent.clone() };
    assert!(f.c.clone().delete_session(req(gone)).await.unwrap().into_inner().ok);
    whole_forks(&f, "with its parent gone").await;
    let heir = f.found("ancestral7").await;
    assert!(heir.len() == 1 && forks.iter().any(|(_, _, id)| *id == heir[0]), "{heir:?}");

    // One on the other machine loses its transcript: what comes back is what was there, though the lines
    // were written on a machine whose session is gone, and the hub is sent nothing again.
    for (node, token, id) in [&forks[1], &forks[2]] {
        f.end(node, id).await;
        let file = f.file(token, &f.app(token), id).await;
        let was = lines(&file);
        std::fs::remove_file(&file).unwrap();
        let resume = ResumeRequest {
            node_id: node.clone(),
            session_id: id.clone(),
            prompt: "and once more".into(),
            ..Default::default()
        };
        let r = f.c.clone().resume(req(resume)).await.unwrap().into_inner();
        assert!(r.ok && r.session_id.is_empty(), "{r:?}");
        f.has(node, id, 7).await;
        let now = lines(&file);
        assert_eq!(now.len(), was.len() + 3);
        for (now, was) in now.iter().zip(&was) {
            assert_eq!(now, was);
        }
        assert_eq!(f.about(node, id).await.transcript_lines, 7);
    }
    f.hub.take().unwrap().stop();
}

/// A fork is cut at the end of the last finished turn, or at the item it is asked to be, and says what of a turn
/// it lacks.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_is_cut_where_it_was_asked_to_be() {
    let mut f = Fleet::start(&["t-node"], "").await;
    let node = f.node("test-node").await;
    let id = long_session(&f, &node, "t-node", 0, "").await;
    f.turn(&node, &id, "use a TOOL for it", 8).await;
    f.turn(&node, &id, "and the third", 11).await;
    let cwd = f.app("t-node");
    let at = |at: Option<&str>| ForkRequest {
        node_id: node.clone(),
        session_id: id.clone(),
        to_node_id: node.clone(),
        cwd: cwd.clone(),
        at: at.map(str::to_string),
        ..Default::default()
    };
    let f = &mut f;
    // The last line of it that was copied, before the notice.
    let end = async |f: &Fleet, r: &CommandResponse| {
        assert!(r.ok, "{}", r.error);
        let ids = ids(&lines(&f.file("t-node", &cwd, &r.session_id).await));
        ids[ids.len() - 2].clone()
    };

    // An answer, by its item's id and by its line's: whole turns, with nothing to say.
    let all = ids(&lines(&f.file("t-node", &cwd, &id).await));
    let answer = &all[6];
    for item in [format!("{answer}#0"), answer.clone()] {
        let r = f.fork(at(Some(&item))).await;
        assert_eq!(end(f, &r).await, *answer);
        assert!(!r.note.contains("turn"), "{}", r.note);
        // It reads as far, and what it says comes after.
        let read = f.opened(&node, &r.session_id).await;
        assert_eq!(read.iter().map(|(_, id)| id.as_str()).nth_back(1), Some(answer.as_str()));
        assert_eq!(f.about(&node, &r.session_id).await.lineage.unwrap().seq, read[read.len() - 2].0);
    }
    // A call, which its result is part of: inside a turn.
    let r = f.fork(at(Some("toolu_4"))).await;
    assert_eq!(end(f, &r).await, all[5]);
    assert!(r.note.contains("it ends inside a turn, \"use a TOOL for it\", with"), "{}", r.note);
    // At the call itself, by its line: it has no result, so the fork is given one that says so.
    let r = f.fork(at(Some(&all[4]))).await;
    let cut = lines(&f.file("t-node", &cwd, &r.session_id).await);
    let result = &cut[cut.len() - 2]["message"]["content"][0];
    assert!(cut.len() == 7 && cut[4]["uuid"] == all[4].as_str(), "{cut:?}");
    assert!(result["content"].as_str().unwrap().contains("its outcome is unknown"), "{result}");
    let r = f.fork(at(Some("nothing"))).await;
    assert!(!r.ok && r.error.contains("no such item"), "{r:?}");

    // At work: the turn is left out, by its prompt, unless its newest line is named.
    let before = lines(&f.file("t-node", &cwd, &id).await).len() as u64;
    let prompt = PromptRequest {
        node_id: node.clone(),
        session_id: id.clone(),
        text: "HANG on this".into(),
        ..Default::default()
    };
    f.c.prompt(req(prompt)).await.unwrap();
    while f.about(&node, &id).await.transcript_lines <= before {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let now = ids(&lines(&f.file("t-node", &cwd, &id).await));
    let r = f.fork(at(None)).await;
    assert_eq!(end(f, &r).await, now[now.len() - 2]);
    assert!(r.note.contains("the turn the session was working on, \"HANG on this\", is left out"), "{}", r.note);
    let r = f.fork(at(now.last().map(String::as_str))).await;
    assert_eq!(end(f, &r).await, now[now.len() - 1]);
    assert!(r.note.contains("it ends inside a turn, \"HANG on this\""), "{}", r.note);
    f.hub.take().unwrap().stop();
}

/// From one machine to another and back: every line's paths are those of the place it is at, moved from
/// where it was said, and what was said where the fork goes is as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_of_a_fork_goes_back_to_where_the_first_was() {
    let mut f = Fleet::start(&["t-node", "t-node-2"], "").await;
    let (a, b) = (f.node("test-node").await, f.node("other-node").await);
    let (at_a, at_b) = (f.app("t-node"), f.app("t-node-2"));
    let first = long_session(&f, &a, "t-node", 2, "").await;
    let fork = |from: &str, id: &str, to: &str, cwd: &str| ForkRequest {
        node_id: from.into(),
        session_id: id.into(),
        to_node_id: to.into(),
        cwd: cwd.into(),
        prompt: format!("now in {cwd}"),
        ..Default::default()
    };
    let there = f.fork(fork(&a, &first, &b, &at_b)).await;
    assert!(there.ok, "{}", there.error);
    f.has(&b, &there.session_id, 4).await;
    let said_there = lines(&f.file("t-node-2", &at_b, &there.session_id).await);
    let own = |l: &Value| l["message"]["content"].as_str().is_some_and(|t| t.starts_with("<saarthi-fork>"));
    for l in said_there.iter().filter(|l| !own(l)) {
        let mut l = l.clone();
        // But for what was thought, which is signed.
        if l["message"]["content"][0]["type"] == "thinking" {
            assert!(l["message"]["content"][0]["thinking"].as_str().unwrap().contains(&at_a));
            l["message"] = Value::Null;
        }
        assert!(!l.to_string().contains(&at_a), "{l}");
    }

    let back = f.fork(fork(&b, &there.session_id, &a, &at_a)).await;
    assert!(back.ok, "{}", back.error);
    f.has(&a, &back.session_id, 4).await;
    let (was, now) = (f.file("t-node", &at_a, &first).await, f.file("t-node", &at_a, &back.session_id).await);
    let new = own_id(&mut f.c, &back.session_id).await;
    let named = |id: &str| format!("\"sessionId\":\"{id}\"");
    let was = std::fs::read_to_string(was).unwrap().replace(&named(&own_id(&mut f.c, &first).await), &named("S"));
    let now = std::fs::read_to_string(now).unwrap().replace(&named(&new), &named("S"));
    // To the byte, but for the first line's parent, which was never there.
    assert!(now.replacen("\"parentUuid\":null", "\"parentUuid\":\"\"", 1).starts_with(&was));
    let rest: Vec<Value> = now.lines().skip(was.lines().count()).map(|l| serde_json::from_str(l).unwrap()).collect();
    let notices: Vec<&Value> = rest.iter().filter(|l| own(l)).collect();
    assert_eq!((rest.len(), notices.len()), (8, 2));
    let went = |l: &Value, from: &str, to: &str| {
        let text = l["message"]["content"].as_str().unwrap();
        text.find(from).unwrap() < text.find(to).unwrap()
    };
    assert!(went(notices[0], &at_a, &at_b) && went(notices[1], &at_b, &at_a), "{notices:?}");
    assert!(rest[1]["message"]["content"] == format!("now in {at_a}"), "said there of there: {}", rest[1]);
    let about = f.about(&a, &back.session_id).await;
    assert_eq!((about.transcript_lines, about.lineage.unwrap().parent_id), (4, there.session_id));
    f.hub.take().unwrap().stop();
}

/// A fork stays in the profile of its session, or goes to the one asked for, and where there is none of that name it is
/// refused and leaves nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_fork_stays_in_its_profile() {
    let mut f = Fleet::start(&["t-node", "t-node-2"], "[profiles.dev]\nbackend = \"host\"\n").await;
    let (a, b) = (f.node("test-node").await, f.node("other-node").await);
    let id = long_session(&f, &a, "t-node", 1, "dev").await;
    let fork = |to: &str, cwd: String, profile: Option<&str>| ForkRequest {
        node_id: a.clone(),
        session_id: id.clone(),
        to_node_id: to.into(),
        cwd,
        profile: profile.map(str::to_string),
        ..Default::default()
    };
    let profile = async |f: &Fleet, id: &str| {
        own_id(&mut f.c.clone(), id).await;
        let all = f.c.clone().list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        all.into_iter().find(|s| s.id == id).unwrap().profile
    };
    let r = f.fork(fork(&a, f.app("t-node"), None)).await;
    assert!(r.ok, "{}", r.error);
    assert_eq!(profile(&f, &r.session_id).await, "dev");
    let r = f.fork(fork(&a, f.app("t-node"), Some(""))).await;
    assert_eq!(profile(&f, &r.session_id).await, "");
    let all = ListSessionsRequest { include_ended: true, ..Default::default() };
    let count =
        async |f: &Fleet| f.c.clone().list_sessions(req(all.clone())).await.unwrap().into_inner().sessions.len();
    let had = count(&f).await;
    let r = f.fork(fork(&b, f.app("t-node-2"), None)).await;
    assert!(!r.ok && r.error.contains("no launch profile dev"), "{r:?}");
    assert_eq!(count(&f).await, had);
    let r = f.fork(fork(&b, f.app("t-node-2"), Some(""))).await;
    assert!(r.ok, "{}", r.error);
    f.hub.take().unwrap().stop();
}
