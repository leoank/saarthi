//! What goes of a sandboxed session that is long over, and that nothing goes of one that runs, whatever its age.

mod common;

use std::time::{Duration, SystemTime};

use common::{Session, World};

#[test]
fn a_sessions_home_goes_after_its_end_and_its_conversation_goes_on() {
    let Some(world) = World::new() else { return };
    let node = world.node(&world.profile("box", ""), "");
    let session = Session::start(&world, &node, "box", "app");
    let decoy = world.home.join("decoy");
    std::fs::create_dir_all(decoy.join("deep")).unwrap();
    std::fs::write(decoy.join("deep/mine"), "x").unwrap();
    let project = saarthi_node::sessions::project_name(&session.work.to_string_lossy());
    let said = session.run(&format!(
        "mkdir -p $CLAUDE_CONFIG_DIR/projects/{project} $HOME/a; ln -s '{}' $HOME/a/out; rm -rf $TMPDIR; ln -s '{}' $TMPDIR; \
         echo '{{\"type\":\"user\",\"uuid\":\"u1\",\"cwd\":\"'$PWD'\"}}' > $CLAUDE_CONFIG_DIR/projects/{project}/{}.jsonl; \
         echo $CLAUDE_CONFIG_DIR",
        decoy.display(),
        decoy.display(),
        session.id,
    ));
    let own = std::path::Path::new(said.1.lines().last().unwrap()).parent().unwrap().to_path_buf();
    // As if as much time had passed.
    let sweep = || world.rt.block_on(node.spawner().sweep(SystemTime::now() + Duration::from_secs(60)));
    sweep();
    assert_eq!(session.run("ls $HOME").1, "a", "of one that runs");
    world.rt.block_on(node.spawner().kill(&session.id)).unwrap();
    world.rt.block_on(node.spawner().sweep(SystemTime::now() - Duration::from_secs(60)));
    assert!(own.join("home/a").exists(), "of one that just ended");
    sweep();
    assert!(own.join("home").symlink_metadata().is_err() && own.join("tmp").symlink_metadata().is_err());
    assert!(decoy.join("deep/mine").exists());

    let (cwd, given) = (session.work.to_string_lossy(), Default::default());
    let resumed = node.spawner().resume("", &session.id, &cwd, "", "", None, "box", "", "", &given);
    world.rt.block_on(resumed).unwrap();
    assert_eq!(session.run("ls -A $HOME; cat $CLAUDE_CONFIG_DIR/projects/*/*.jsonl | grep -c u1"), (0, "1".into()));
    sweep();
    assert_eq!(session.run("test -d $HOME && test -d $TMPDIR").0, 0, "of one that goes on");
    world.rt.block_on(node.stop());
}
