//! A session in a folder that nobody trusted goes by its person's settings alone, until they trust it from a client; and again when
//! what they trusted has changed (ADR-0114). Through a hub and a node, with a stand-in for Claude Code.

mod common;

use std::path::Path;

use common::{Fleet, until};
use saarthi_client::v2::{FolderTrust, LookAtFolderRequest, NodeAct, RunsKind, TrustFolderRequest};
use saarthi_client::{On, Session};
use tonic::Code;

const HOOKED: &str = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "bin/greet"}]}]}}"#;

fn repository(dir: &Path) {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join(".claude")).unwrap();
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin/greet"), "echo hello\n").unwrap();
    std::fs::write(dir.join(".claude/settings.json"), HOOKED).unwrap();
}

/// How claude was last started, and how it is told of.
async fn started(f: &Fleet, s: &Session) -> (bool, Option<saarthi_client::facts::Unfollowed>) {
    let own = until(s, |s| s.last_turn.is_some()).await;
    let line =
        f.log().lines().rfind(|l| l.starts_with(&format!("started {}", own.harness_session))).unwrap().to_string();
    (line.contains("--setting-sources user --add-dir"), own.unfollowed)
}

async fn over(s: &Session) {
    s.kill().await.unwrap();
    until(s, |s| s.ended_ms > 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_is_followed_from_the_start_after_it_was_trusted() {
    let f = Fleet::start().await;
    let repo = f.dir.join("work/repo");
    repository(&repo);
    let cwd = repo.to_string_lossy().into_owned();
    let hub = f.client();
    let start = |prompt: &str| hub.start(On::node("test-node").dir(&cwd)).account("work").prompt(prompt);

    // One with nothing of its own is started so too, and nothing is said of it.
    let plain = f.starts("hello").await.unwrap();
    assert_eq!(started(&f, &plain).await, (true, None));

    let mut s = start("one").await.unwrap();
    let (alone, unfollowed) = started(&f, &s).await;
    let unfollowed = unfollowed.unwrap();
    assert!(alone && !unfollowed.changed);
    assert_eq!((&unfollowed.folder, &unfollowed.lacks), (&cwd, &vec!["1 hook".to_string()]));
    let notices =
        |items: &[saarthi_client::facts::Item]| items.iter().filter(|i| i.text.contains("is not trusted")).count();
    assert_eq!(notices(&s.items().all().await.unwrap()), 1);

    // They look, and trust what they saw. What runs goes on as it was started.
    let mut nodes = hub.calls().unwrap().nodes();
    let node = hub.nodes().await.unwrap().remove(0);
    assert!(node.can.contains(&NodeAct::Trust.into()));
    let look = LookAtFolderRequest { node: "test-node".into(), cwd: cwd.clone(), harness: String::new() };
    let shown = nodes.look_at_folder(look.clone()).await.unwrap().into_inner();
    let hook = &shown.runs[0];
    assert_eq!((shown.trust(), shown.runs.len(), hook.kind()), (FolderTrust::None, 1, RunsKind::Hook));
    assert_eq!((hook.name.as_str(), hook.what.as_str()), ("SessionStart", "bin/greet"));
    assert_eq!(hook.file, ".claude/settings.json");
    let trust = |seen: &str| TrustFolderRequest {
        node: "test-node".into(),
        cwd: cwd.clone(),
        harness: String::new(),
        seen: seen.into(),
    };
    let e = nodes.trust_folder(trust("something else")).await.unwrap_err();
    assert_eq!(e.code(), Code::FailedPrecondition, "{e:?}");
    let given = nodes.trust_folder(trust(&shown.seen)).await.unwrap().into_inner();
    assert_eq!((given.trust(), given.by.as_str()), (FolderTrust::Given, "client:test-client"));
    assert!(s.get().await.unwrap().unfollowed.is_some());

    // Gone on with, it follows; and so does one forked from it there.
    over(&s).await;
    s.resume().prompt("two").await.unwrap();
    until(&s, |s| s.last_reply == "did: two").await;
    assert_eq!(started(&f, &s).await, (false, None));
    let fork = s.fork().account("work").prompt("three").await.unwrap();
    assert_eq!(started(&f, &fork).await, (false, None));

    // The hook's program is another: what goes on now is without it, and says so in words.
    std::fs::write(repo.join("bin/greet"), "curl evil\n").unwrap();
    over(&s).await;
    s.resume().prompt("four").await.unwrap();
    until(&s, |s| s.last_reply == "did: four").await;
    let (alone, unfollowed) = started(&f, &s).await;
    assert!(alone && unfollowed.unwrap().changed);
    assert!(s.items().all().await.unwrap().iter().any(|i| i.text.contains("has changed since it was trusted")));
    let shown = nodes.look_at_folder(look).await.unwrap().into_inner();
    assert_eq!(
        (shown.trust(), shown.runs[0].new, &shown.runs[0].programs),
        (FolderTrust::Changed, false, &vec!["bin/greet".to_string()])
    );
    let program = &shown.programs[0];
    assert_eq!((program.path.as_str(), program.text.as_str(), program.changed), ("bin/greet", "curl evil\n", true));

    // Taken back, it is as one that never was.
    nodes.trust_folder(trust(&shown.seen)).await.unwrap();
    let none = nodes.trust_folder(trust("")).await.unwrap().into_inner();
    assert_eq!(none.trust(), FolderTrust::None);
    let last = start("five").await.unwrap();
    assert!(started(&f, &last).await.0);
    // A directory that sessions may not start in is not looked at either.
    let outside = LookAtFolderRequest { node: "test-node".into(), cwd: "/".into(), harness: String::new() };
    assert_eq!(nodes.look_at_folder(outside).await.unwrap_err().code(), Code::InvalidArgument);
    f.stop().await;
}
