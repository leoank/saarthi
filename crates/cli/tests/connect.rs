//! `saarthi connect` in a terminal, against a real hub and node.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{HubProc, linked, start_node};

/// A terminal's two ends.
fn terminal() -> (std::fs::File, OwnedFd) {
    let (mut ours, mut its) = (0, 0);
    let mut size = libc::winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: it writes two descriptors, which are nobody else's.
    unsafe {
        assert_eq!(libc::openpty(&mut ours, &mut its, null_mut(), null_mut(), &raw mut size), 0);
        (std::fs::File::from_raw_fd(ours), OwnedFd::from_raw_fd(its))
    }
}

/// It waited for a key before it said so: whoever looked at it had a terminal that did nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_shell_whose_hub_goes_says_at_once_how_to_rejoin_it() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let _node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    linked(&common::app(&addr)).await;
    std::fs::write(dir.path().join("token"), "t-client").unwrap();
    let (mut ours, its) = terminal();
    let end = || Stdio::from(its.try_clone().unwrap());
    let mut saarthi = Command::new(env!("CARGO_BIN_EXE_saarthi"))
        .args(["connect", "test-node", "--direct", "--hub", &format!("http://{addr}"), "--token-file"])
        .arg(dir.path().join("token"))
        .env("HOME", dir.path())
        .stdin(end())
        .stdout(end())
        .stderr(end())
        .spawn()
        .unwrap();
    drop(its);
    let said: Arc<Mutex<Vec<u8>>> = Default::default();
    let hears = said.clone();
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = ours.read(&mut buf) {
            hears.lock().unwrap().extend(&buf[..n]);
        }
    });
    let text = || String::from_utf8_lossy(&said.lock().unwrap()).into_owned();
    let until = async |what: &str, is: &mut dyn FnMut() -> bool| {
        let since = Instant::now();
        while !is() {
            assert!(since.elapsed() < Duration::from_secs(15), "{what}: {:?}", text());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    until("no shell", &mut || !text().is_empty()).await;
    hub.stop();
    until("it is still there", &mut || saarthi.try_wait().unwrap().is_some()).await;
    until("it does not say how", &mut || text().contains("saarthi connect test-node --attach ")).await;
    assert!(text().contains("the link to test-node broke"), "{}", text());
    assert_eq!(saarthi.wait().unwrap().code(), Some(1));
}
