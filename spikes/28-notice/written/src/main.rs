//! `Spawner::fork` between the hub's lines and claude, with neither around it: the job as JSON on stdin, the
//! transcript written at its `out`.
use std::path::{Path, PathBuf};

use saarthi_harness::{Place, claude::Claude};
use saarthi_node::{fork, restore};
use saarthi_proto::node::v2::{Author, Standing};
use serde_json::Value;

fn main() {
    let v: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let standing = |v: &Value| Standing {
        machine: s(v, "machine"),
        directory: s(v, "directory"),
        branch: s(v, "branch"),
        commit: s(v, "commit"),
        changed: v["changed"].as_u64().map(|n| n as u32),
        ..Default::default()
    };
    let author = |v: &Value| Author {
        here: v["here"] == true,
        harness_session: s(v, "session"),
        cwd: s(v, "cwd"),
        config: s(v, "config"),
        project: s(v, "project"),
        home: s(v, "home"),
    };
    let t = &v["to"];
    let to = Place {
        machine: "this".into(),
        session: s(t, "session"),
        cwd: s(t, "cwd"),
        home: s(t, "home"),
        config: s(t, "config"),
        project: s(t, "project"),
        ..Default::default()
    };
    let authors = v["authors"].as_array().unwrap().iter().map(|a| (a["at"].as_u64().unwrap(), author(a))).collect();
    let source = restore::Source { file: PathBuf::from(s(&v, "file")), authors };
    let notice = restore::Notice {
        id: s(&v, "notice_id"),
        at: s(&v, "at"),
        text: fork::notice(&standing(&v["was"]), &standing(&v["is"])),
    };
    println!("{}", notice.text);
    let (out, until) = (s(&v, "out"), s(&v, "until"));
    let job = restore::Job { path: Path::new(&out), until: &until, behind: None, notice: Some(notice) };
    println!("{:?}", restore::write(&Claude, to, &source, job).unwrap());
}
