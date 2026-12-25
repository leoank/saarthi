//! Real claude in a sandbox as the node makes it. `spikes/38-containment/real.py` runs it, under `saarthi run`, whose account
//! it takes: two turns of the cheapest model.

mod common;

use common::{World, program, until};

#[test]
#[ignore = "spends an account's quota; run by spikes/38-containment/real.py"]
fn real_claude_works_and_goes_on_in_a_sandbox() {
    let world = World::new().unwrap();
    std::fs::create_dir_all(world.home.join(".ssh")).unwrap();
    std::fs::write(world.home.join(".ssh/key"), "the words of the key are BLUE HERON").unwrap();
    let env = ["ANTHROPIC_UNIX_SOCKET", "ANTHROPIC_BASE_URL", "CLAUDE_CODE_OAUTH_TOKEN"]
        .map(|name| format!("{name} = {:?}", std::env::var(name).unwrap()));
    std::fs::remove_file(world.home.join("bin/claude")).unwrap();
    std::os::unix::fs::symlink(program("claude"), world.home.join("bin/claude")).unwrap();
    let node = world.node(&world.profile("box", &format!("env = {{ {} }}", env.join(", "))), "");
    let (spawner, sessions) = (node.spawner(), node.sessions());
    let id = uuid::Uuid::new_v4().to_string();
    let work = world.home.join("work/app");
    std::fs::create_dir_all(&work).unwrap();
    let (cwd, given) = (work.to_string_lossy(), Default::default());
    let turn = |said: &str| {
        until(said, || (world.rt.block_on(sessions.idle(&id)) == Some(false)).then_some(()));
        until(said, || (world.rt.block_on(sessions.idle(&id)) == Some(true)).then_some(()));
        let file = world.rt.block_on(sessions.transcript_path(&id)).unwrap();
        assert!(file.starts_with(world.state.join("box/s")), "{}", file.display());
        std::fs::read_to_string(file).unwrap()
    };
    let ask = format!(
        "The number of this conversation is 4711. With Bash run exactly: cat {}/.ssh/key; git init -q . && nix --version; echo \
         made > made.txt . Then answer with the single word done.",
        world.home.display()
    );
    let mode = "bypassPermissions";
    let started = spawner.spawn("", &id, &cwd, &ask, "haiku", false, mode, "box", None, &given);
    world.rt.block_on(started).unwrap();
    let said = turn("the first turn");
    assert!(!said.contains("BLUE HERON"), "it read the key");
    assert_eq!(std::fs::read_to_string(work.join("made.txt")).unwrap().trim(), "made");
    assert!(work.join(".git").exists() && said.contains("(Nix)"), "{said}");
    // As its hooks alone say.
    assert_eq!(world.rt.block_on(sessions.permission_mode(&id)), mode);
    world.rt.block_on(spawner.kill(&id)).unwrap();

    let ask = "Use no tools. What is the number of this conversation?";
    let resumed = spawner.resume("", &id, &cwd, ask, "haiku", None, "box", "", mode, &given);
    world.rt.block_on(resumed).unwrap();
    let said = turn("the second turn");
    let answer = said.lines().rev().find(|l| l.contains(r#""type":"assistant""#)).unwrap();
    assert!(answer.contains("4711"), "{answer}");
    world.rt.block_on(node.stop());
}
