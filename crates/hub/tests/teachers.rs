//! yajna's driver on `saarthi-client` (`crates/client/examples/teachers.rs`): what its trait promises, against a real hub
//! and node.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use common::Fleet;

#[allow(dead_code)] // its `main`
#[path = "../../client/examples/teachers.rs"]
mod teachers;

use teachers::{Config, Driver, Failed, Teachers, Works};

struct Notebook {
    driver: Teachers,
    told: Receiver<()>,
    root: PathBuf,
}

impl Notebook {
    fn of(fleet: &Fleet, node: &str) -> Self {
        let token_file = fleet.dir.join("token");
        std::fs::write(&token_file, "t-client\n").unwrap();
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let hub = format!("http://{}", fleet.addr);
        let token_file = token_file.to_string_lossy().into_owned();
        let driver = Teachers::new(Config { hub, token_file, node: node.into(), model: "opus".into() }).unwrap();
        let (tx, told) = channel();
        driver.tell(tx);
        Self { driver, told, root: fleet.dir.join("work/app") }
    }

    /// Looks whenever it is told that something changed, as yajna does, and at no other time.
    fn until(&self, what: &str, f: impl Fn(&Teachers) -> bool) {
        while !f(&self.driver) {
            self.told.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| panic!("never told: {what}"));
        }
    }
}

/// Everything a lesson asks of its teacher's driver, from a thread that has no runtime, as yajna's.
#[test]
fn a_lesson_has_its_teacher() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut fleet = runtime.block_on(Fleet::start());
    // Its sessions have no account named, so the node has one of its own.
    let set = saarthi_client::v2::SetNodeRequest {
        harness: String::new(),
        node: "test-node".into(),
        change: Some(saarthi_client::v2::set_node_request::Change::Account("work".into())),
    };
    runtime.block_on(async {
        fleet.client().ask(set, |c, r| async move { c.nodes().set(r).await }).await.unwrap();
    });
    let y = Notebook::of(&fleet, "test-node");
    y.until("that the hub is heard", |d| d.silent().is_none());
    let (d, root) = (&y.driver, y.root.clone());
    let works = |id: &str| d.works(id);
    let idle = |id: &str| y.until("that it is idle", |d| d.works(id) == Some(Works::Idle));

    // One that was just spoken to works, and nobody is told that it is idle first.
    let id = d.start(&root, "slow start", &[("lesson", "LSN-1"), ("notebook", "manthan")]).unwrap();
    assert_eq!((works(&id), d.find(("lesson", "LSN-1"))), (Some(Works::Busy), Ok(vec![id.clone()])));
    assert_eq!((works("s_nobody"), d.find(("lesson", "LSN-2"))), (None, Ok(vec![])));
    idle(&id);
    d.prompt(&id, "slow on").unwrap();
    assert_eq!(works(&id), Some(Works::Busy));
    idle(&id);
    assert_eq!(d.error(&id), None);
    d.prompt(&id, "fail now").unwrap();
    y.until("the error", |d| d.error(&id).as_deref() == Some("You have hit your limit"));

    d.prompt(&id, "ask for it").unwrap();
    y.until("what it asks", |d| !d.held(&id).is_empty());
    let held = d.held(&id).remove(0);
    assert_eq!(
        (held.tool.as_str(), held.input.as_str(), works(&id)),
        ("Bash", r#"{"command":"make"}"#, Some(Works::Busy))
    );
    assert_eq!(d.answer("s_another", &held.id, true), Err(Failed::Refused("that is no longer asked".into())));
    d.answer(&id, &held.id, true).unwrap();
    y.until("that it is asked no more", |d| d.held(&id).is_empty());
    idle(&id);
    // How a turn ended is told a moment after that the session is idle.
    y.until("that no error is left", |d| d.error(&id).is_none());

    // One that ended is taken up again, by its id, though it ended before this yajna began.
    runtime.block_on(async { fleet.client().session(&id).kill().await }).unwrap();
    y.until("its end", |d| d.works(&id) == Some(Works::Ended));
    assert!(matches!(d.prompt(&id, "more"), Err(Failed::Refused(_))));
    let later = Notebook::of(&fleet, "test-node");
    later.until("that it ended", |d| d.works(&id) == Some(Works::Ended));
    later.driver.resume(&id, "slow again").unwrap();
    assert_eq!(
        (later.driver.works(&id), later.driver.find(("lesson", "LSN-1"))),
        (Some(Works::Busy), Ok(vec![id.clone()]))
    );

    // What it would meet, and what it does.
    assert!(d.check(&root).iter().all(|(ok, _)| *ok), "{:?}", d.check(&root));
    let not = |d: &Teachers, root: &str, why: &str| {
        let said = d.check(root.as_ref());
        assert!(said.iter().any(|(ok, what)| !ok && what.contains(why)), "{said:?}");
    };
    not(d, "/elsewhere", "and this notebook is not there");
    not(&Notebook::of(&fleet, "nowhere").driver, "/", "knows no node nowhere");
    runtime.block_on(fleet.node.take().unwrap().stop());
    y.until("the machine's going", |d| matches!(d.start(&root, "x", &[]), Err(Failed::Unreached(_))));
    not(d, "/", "is not connected");
    fleet.hub_stops();
    y.until("the silence", |d| d.silent().is_some());
    assert_eq!(works(&id), None);
    fleet.hub_starts();
    y.until("that the hub is back", |d| d.silent().is_none());
    assert!(works(&id).is_some());
}
