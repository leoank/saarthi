//! The Rust under `src/generated/` is what the definitions under `proto/` give. It is
//! committed, so that building this crate needs no `protoc`; this test does. Where the two
//! differ it writes the files again and fails, so after a change to a definition:
//! `cargo test -p saarthi-proto --test generated`, then commit both.

use std::path::Path;

#[test]
fn the_committed_code_is_what_the_definitions_give() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = tempfile::tempdir().unwrap();
    tonic_prost_build::configure()
        .out_dir(out.path())
        .emit_rerun_if_changed(false)
        // What a session does is read and written as JSON too, as in the app's demo.
        .type_attribute(".saarthi.event.v2", "#[derive(serde::Serialize, serde::Deserialize)]")
        .message_attribute(".saarthi.event.v2", "#[serde(default)]")
        .compile_protos(
            &[
                "event/v1/event",
                "event/v2/event",
                "control/v2/accounts",
                "control/v2/admin",
                "control/v2/errors",
                "control/v2/hub",
                "control/v2/nodes",
                "control/v2/notifications",
                "control/v2/requests",
                "control/v2/sessions",
                "control/v2/stats",
                "control/v2/watch",
                "node/v2/node",
                "control/v1/control",
                "shells/v1/shells",
            ]
            .map(|p| root.join(format!("proto/saarthi/{p}.proto"))),
            &[root.join("proto")],
        )
        .expect("protoc, from the dev shell");
    let mut stale = Vec::new();
    for file in std::fs::read_dir(out.path()).unwrap() {
        let file = file.unwrap();
        let kept = root.join("src/generated").join(file.file_name());
        let new = std::fs::read_to_string(file.path()).unwrap();
        if std::fs::read_to_string(&kept).ok().as_ref() != Some(&new) {
            std::fs::write(&kept, new).unwrap();
            stale.push(file.file_name());
        }
    }
    assert!(stale.is_empty(), "written again from proto/, commit them: {stale:?}");
}
