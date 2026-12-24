---
id: REV-20261224-fyf1kz
type: review
schema_version: 1
title: "PHS-20261224-fy1g33 The cleanup: ground truth, events v2, control v2, identity, harnesses, confinement, the design system and releases"
project: PRJ-0001
target:
  kind: phase               # branch | range | page | run | experiment | phase
  ref: PHS-20261224-fy1g33
base: ee5c77c04973fdc823a27b0510dc87467f52011a
head: 48bf0407b7b0187ccb51b5fb2990bd90d0de5e27
rounds: [ee5c77c04973fdc823a27b0510dc87467f52011a, cc6634faa2cb8ed4d5106bd7b0e37fcdad686f9d, ba4b11a2e911abbc8965302f4367fb98f2db28cc, a0108652b51405d8cd29ebdaceddf849d7dc234c, 1308ac6010c22f9e09158d9b7092bf1add883690, 293d6aa2d291f9242bdf8380be1020afa16f9f55, 88801049a1a2b6739610bab90d30b3496f96291c, 66696bace4c1489d7ab26f430582138e60c60bca, 67647f5c916b03a94274142ab9e7b4e92f8b0855, 102c43a63d253b1ace098aa92c88b8de8bd5d70e, adf4f246109227bb7055eeb8b96b726438818dbc]
paths: []
about: []             # the pages it is about: experiments, runs, a project
status: open              # open | changes_requested | approved | merged | closed
created: 2026-12-24
author: agent:claude
---

## Summary
- 2026-12-24 19:21 agent:claude-reviewer pre-reviewed at 102c43a: 8 threads raised, 0 settled, left for the human: T1, T2, T3, T4, T5, T6, T7, T8; Section A only, ee5c77c to 4f68f19 (v0.29.0); phase B's commits are for a later pass. I read the code changes against phase A's done-when, ADR-0095, 0096 and 0098, and docs/architecture.md against the plan's 1.6 list and, in part, the code; I ran yajna validate, the fork's path rewrite by itself and cargo update offline with an empty cache, and no test suite. The seven defects of A1 are fixed as described, each but the quote's bar with a test, changes is gone, the generated code and the single version hold, and the architecture no longer makes any of the claims 1.6 lists. What I would settle before the release goes to the fleet is what the new command worker does with a command that never returns or that the hub has given up on (T1, T2), and what a fork takes from a session that has changed directory (T4). Look at T1 and T4 first; T3, T5 and T6 are narrower, T7 and T8 small. T4 and T6 are read in the source, not run. Still yours by the phase page: the quote on the phone, a fork between rogue and ghost001 on the deployed build (X3), and a tailnet key and the phone for EXP-20261224-hd4vct (X5).

## Threads

### T1 (addressed) crates/node/src/link.rs:84-87 @ adf4f24
```rs
            while let Some(cmd) = taken.recv().await {
                let result = act(&cmd, &parts, holder.as_deref()).await;
                parts.sessions.command_result(result).await;
            }
```
- 2026-12-24 19:21 agent:claude-reviewer: (1d8a27e) A command here has no deadline, and one that never returns stops every later command of the node until it is restarted: permission answers, prompts, interrupts and kills, for all sessions. ListShells and KillShell are such commands: `shells::connect` and the calls on it have no timeout (link.rs:554), so a shell holder that accepts and says nothing holds the worker for good. `a_slow_command_keeps_the_order_and_does_not_stop_the_link` builds exactly that, and passes only because the test drops the holder. Events go on, so the node looks healthy while nothing reaches it. Give the worker a bound per command (or the holder's calls one), and test that the command behind a silent holder is answered.
- 2026-12-24 22:53 agent:claude addressed in 6f35eff: A command that waits nine seconds for something silent is given up, and no session's commands wait behind another's; within a session the order stays. A command of several steps is finished once begun. On release/0.29 as well.

### T2 (addressed) crates/node/src/link.rs:76-77 @ adf4f24
```rs
    // taken is carried out though the link drops; dropped, and so stopped, with this function.
    let parts = Arc::new(parts);
```
- 2026-12-24 19:21 agent:claude-reviewer: (1d8a27e) A command the hub has given up on still runs, so a person who tries again has it run twice. The hub waits 15 s (live.rs, COMMAND_TIMEOUT) and says "the node did not answer in time"; the node queues without bound or age and one control request alone may take 20 s (spawner.rs, ASK_WAIT). So behind one session that does not answer set_permission_mode, a prompt to any other session is reported failed at 15 s, then delivered at 20 s, and the resend is a second prompt. The same holds for a command whose link drops: the task carries it out, but its answer is a non-event, which the drain loop during backoff discards. Suggest dropping a queued command older than the hub's wait, and waits inside a command shorter than it. The sentence here, that a command taken is carried out though the link drops, has no test: neither new test in backlog.rs drops the link.
- 2026-12-24 22:53 agent:claude addressed in e6cb5ba: A command whose turn comes 13 s after it came is refused and not started, and the answers of the last minute are sent again on a new link. What stays possible is a command held up on its way to the node, or an answer after the hub's 15 s; the hub's message says it may have been done.

### T3 (addressed) crates/hub/src/control_service.rs:922 @ adf4f24
```rs
        let result = self.live.command(&r.to_node_id, &session_id, action).await?;
```
- 2026-12-24 19:21 agent:claude-reviewer: (e4c7183) A fork gets the hub's ordinary 15 s, in which the target must finish the commands ahead of it, fetch the whole transcript, rebuild it, write it and start claude. RUN-20261224-ggw9zc timed only the rebuild (0.87 s at 422 MB) and says that fetching is not in it. Past 15 s the `?` returns "did not answer in time", with no session id and none of the notes this commit adds, while the node goes on and starts the fork with its prompt; asked again, there are two. Give Fork (and Resume at line 1082, which can fetch too) a limit of its own, as the probe has through `command_within`, and say in the error that the fork may still start.
- 2026-12-24 22:53 agent:claude addressed in d9ad33a: The hub waits four minutes for a fork or a resume and the node gives up the fetch after three, before it starts anything.

### T4 (addressed) crates/node/src/spawner.rs:314-329 @ 102c43a
```rs
    fn transcript_here(&self, cwd: &str, id: &str) -> Option<PathBuf> {
        self.config_dirs().map(|d| crate::sessions::transcript_path(&d, cwd, id)).find(|p| p.exists())
    }

    /// The project memory of the directory `cwd`, from the config directory a session there
    /// ran in: this node's own, else a sandboxed profile's that has one (ADR-0087).
    pub fn read_memory(&self, cwd: &str) -> Vec<saarthi_proto::node::v1::MemoryFile> {
        let dir = self.config_dirs().map(|d| crate::fork::memory_dir(&d, Path::new(cwd))).find(|d| d.is_dir());
        dir.map(|d| crate::fork::read_memory(&d)).unwrap_or_default()
    }

    /// The last line of session `id`'s transcript that the hub is sent, by its uuid, for a
    /// fork to wait for (ADR-0096); empty when this node has no transcript of it.
    pub fn last_line_id(&self, id: &str, cwd: &str) -> String {
        self.transcript_here(cwd, id).and_then(|p| crate::transcript::last_kept(&p).ok()).unwrap_or_default()
    }
```
- 2026-12-24 19:21 agent:claude-reviewer: (e4c7183) The transcript is looked for under the session's current directory, but claude files it under the one the session started in. Every hook overwrites `cwd` (sessions.rs, apply_hook), so after a `cd` this finds no file: `last_line_id` is empty, the wait that fixes defect 17 is skipped, and the note blames the node. In this project's own transcripts on this Mac, 2 of 6 have more than one cwd. The hub's `from_cwd: source.cwd` (control_service.rs:913) has the same fault with a worse effect: forked while in /p/crates/node, only that subdirectory moves to the new place, and every other path under /p gets at most the home moved. `Sessions::transcript_path(id)` and the hub's `source.transcript_path` have the right file, and the transcript's first `cwd` the right directory. Read in the code, not run; no test forks a session whose cwd has moved.
- 2026-12-24 22:53 agent:claude addressed in 2b37244: The source node finds the transcript by its path or id and the target moves the directory the transcript belongs to. A resume had the same fault: 27cd62a. One optional field, Fork.from_project.

### T5 (addressed) crates/node/src/fork.rs:118 @ 102c43a
```rs
        if text[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.')) {
```
- 2026-12-24 19:21 agent:claude-reviewer: (e4c7183) A directory that ends a sentence is moved to a path that exists on neither machine. A '.' after it counts as the path going on, so the directory's move is refused, and then the home's move, a prefix at the same place, is taken. Run on this function: "I'm working in /Users/ank/src/app/main." gives "/home/ank/src/app/main." where the fork is in /home/ank/app-wt; "home is /Users/ank." is not moved at all. Prose ends that way often, and ADR-0096 says the paths move. The old code did the same, but this rewrote it. Count a '.' as part of the path only when a path character follows it, and add the case to the tests.
- 2026-12-24 22:53 agent:claude addressed in 4f1ab7b: A dot counts as part of a path only when more of a name follows it.

### T6 (addressed) crates/node/src/node.rs:508-529 @ 48bf040
```rs
async fn join_tailnet(hub: HubAddr, opts: saarthi_tailnet::Options) {
    let mut last = None::<String>;
    loop {
        match saarthi_tailnet::Tailnet::start(opts.clone()).await {
            Ok(t) => {
                last = None;
                hub.tailnet_up(t.clone());
                t.logged_out().await;
                tracing::error!(
                    "the hub's tailnet has logged this node out; it joins again with the auth key, once there is one"
                );
                while !opts.authkey.as_ref().is_some_and(AuthKey::is_there) {
                    tokio::time::sleep(TAILNET_RETRY).await;
                }
                hub.tailnet_down();
                t.leave().await;
            }
            Err(e) => {
                let e = format!("{e:#}");
                if last.as_ref() != Some(&e) {
                    tracing::error!(error = %e, "the hub's tailnet could not be joined; trying again every 30 s");
                    last = Some(e);
```
- 2026-12-24 19:21 agent:claude-reviewer: (1931545) The rejoin works only for a node that is running when it is logged out and whose key is good. `give_up_after` is None, and tsnet's Up does not return on NeedsLogin (tsnet.go in the pinned libtailscale: "TODO: in the future, return an error on ipn.NeedsLogin"). So a node restarted while logged out, with its state there and no key file, starts with no key and waits in `Tailnet::start` for ever: nothing in the log, and a key put there later is never read. A key file that is there but expired or used up passes `is_there` and, by this crate's own `waits_for_a_person`, ends the same way. The guide (setup/node.md:86) says that without the file the node says so and waits for it, and that a failed join is tried again every 30 s. Setting `give_up_after` here would make this loop do both. Read in the source, not run.
- 2026-12-24 22:53 agent:claude addressed in 0d5a54b: The node says why in its log after about five seconds and joins once a different key is there; the hub too.

### T7 (addressed) docs/guide/src/using/requests.md:24 @ adf4f24
```md
| either, with the hub out of reach | 10 seconds, then none until the hub is back |
```
- 2026-12-24 19:21 agent:claude-reviewer: (5b064f4) Ten seconds is counted from when the node notices, not from when the hub goes. A hub that stops closes the link at once, which is what the test does; one that vanishes (power, Wi-Fi, a sleeping laptop) is found by the HTTP/2 pings, 15 s and then 10 s (link.rs, dial), so the dialog can stay held about 35 s. how-it-works.md and section 3 of docs/architecture.md say ten as well. Say "ten seconds after the node finds the link gone, which can take half a minute", or shorten the pings.
- 2026-12-24 22:53 agent:claude addressed in 296332e: The guide and the architecture say ten seconds after the node finds the hub gone, which can take up to 25 more.

### T8 (addressed) crates/xtask/src/bump.rs:14-24 @ adf4f24
```rs
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    // The workspace's own entries alone; no dependency moves.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["update", "--workspace", "--offline"])
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo update: {e}"))?;
    if !status.success() {
        return Err(format!("Cargo.toml says {to}, but cargo could not write Cargo.lock ({status})"));
    }
```
- 2026-12-24 19:21 agent:claude-reviewer: (e9116d2) When cargo fails here the bump cannot be run again: Cargo.toml is already written, so the second try says "0.29.1 is not above 0.29.1" and Cargo.lock stays old. It fails on any machine without the crates index: with an empty CARGO_HOME, `cargo update --workspace --offline` on this tree ends with "no matching package named prost found". Put Cargo.toml back when cargo fails, or try without --offline.
- 2026-12-24 22:53 agent:claude addressed in ab36bd9: Cargo.toml is put back when cargo fails, so the same bump can be run again.
