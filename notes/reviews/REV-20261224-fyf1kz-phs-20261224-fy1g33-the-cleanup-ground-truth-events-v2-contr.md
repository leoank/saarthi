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
head: ec56281d41224a37eda7c9981e1a5d845e5f3513
rounds: [ee5c77c04973fdc823a27b0510dc87467f52011a, cc6634faa2cb8ed4d5106bd7b0e37fcdad686f9d, ba4b11a2e911abbc8965302f4367fb98f2db28cc, a0108652b51405d8cd29ebdaceddf849d7dc234c, 1308ac6010c22f9e09158d9b7092bf1add883690, 293d6aa2d291f9242bdf8380be1020afa16f9f55, 88801049a1a2b6739610bab90d30b3496f96291c, 66696bace4c1489d7ab26f430582138e60c60bca, 67647f5c916b03a94274142ab9e7b4e92f8b0855, 102c43a63d253b1ace098aa92c88b8de8bd5d70e, adf4f246109227bb7055eeb8b96b726438818dbc, 48bf0407b7b0187ccb51b5fb2990bd90d0de5e27, 1965de169a59d0cea049c4ab719176beaece9900, 9285e46aafe93c1cf9812229c0f1c27e77450111, 1ef1345287282d74514751a16721288d6d171bb8, fa7186ee213d97ee7da33f6f3c43e17b14ef56e4, f52d1f2ce3b4e32681834ae27d72b34324fc3eb8, 7bb41d6d3ef90c5db2311ffc1be2376c3734c35d, 621632433b45a2af5036276d1e55d75c62ab5743, ddd94ddcbe919ad293afd6da02f5c10105202575, 26625ba500d358a9740f37f2e80eaa37b1fa7527, f8edf94aa9173d660218a70f4dbadf5ed8265b85, 6a9f372c6e17ce299812b68870f9fffafe06e7fb, cad718f9fdfcc3b4345414f06ea0a45bd7b1040f, 8702ba1ef771140b9e8986fc6dbc540cd1ac8a17, 2e29739997c6252ba3d540c406e79f600aa09a80, 9863cbdcfb1e98594aacec1c9ca890e4d9dca796, daf34390f16dc74375538b23c8e5c8045ca02eb3, c131751741092ad455a4629e5513a3edf2f8d309, 3fd0e37cde3701feb66691814401e9570a4053b4, c405a54b19bde122bd459717a52522f7b77b3376, 6a0097b5dbddab6357c00fc3d14ccb9588fcb795, b779c2c17801ebd8f15df22e73368d201dd62f1e, a177a8a68d3769ecf7f6fb3c00d042f82314fe78, aa9e0d79f6bcd3cd94e850db9f53263f6e5820bf, 74f3a8703f096937b77f5bfa9c4de913b815e296, f6555138c9c3bb1dfc463dbc9605fbc09409d609, cc1273c428c1834d042dc84ef5ba3283e2dba3ad, b1166f4a2f8de58c06fe1c08b8975191e2652617, 04a83a5f3527327b3553582c0dbef828024bb9b1, a6b52ce1555ca8be16094cab81d05d84a2242528, e9dd55a55600f44a7678e975054cab77283e94b7, ed3bc0fc895c1ab1c24c1c4911f9242ced4e5ad1, d583dd9deaf299650e1ba9e165ff5003cf794c5e, 8e08985e6ae14de292713f132aaff01226806646, e16c6298162fa49579919f94b260eb02a8ca0918, 5c3c52559c8b13d0c6c3c809c86c7fc1f42f41b1, 6785bcbe2375fb2032de62f3aa70daa69b7df1c2, a3578da6c67b8fe7183f87cba7850d4361dad15c, ca3f16cb87822378ec882fc90243cc5de7ef157d, 3cacf6233bf38c21580c7625b00ae847ebb3455f, fa2f9cb82657ee3f2df36166ab12403e497e8777, 7a58f386e56ec70424006fad05d364fad478594a, 52189f212b5bf43fcb67167acdcd54708f09fe6a, cb71e2fb991038dac3be022429445467e8cc0297, dfdd2a972ba7e11927fffac1294ca369bfda0a8c, db737912c8d18091ebd560a6223e5d2ffeab43bd, e794f14b3dd1bd0ebd4f99963a653924f068d563, 7e78e24d2db292d382bf7ca55e94c420f9e4edc9, 5e4b699603765d79c84ac9d7e13303ec34b8a0ce, 52c566a6d1e4b8712c8c260294d19f4de44fb171, ba02b2072234568efccfa675dca06d5b182ab8f5, b6685ad98adc6a6cfc2e18cebebf8f7a15188f1b, db8cd1634773ddaa82f63fbbc7791121da0652d4, 4c25fa4b1289f4b279fce76e75f848de2bcc8577, db6c65159e4b5d71241f64ebe54ff6c960d5fe41]
paths: []
about: []             # the pages it is about: experiments, runs, a project
status: open              # open | changes_requested | approved | merged | closed
created: 2026-12-24
author: agent:claude
---

## Summary
- 2026-12-24 19:21 agent:claude-reviewer pre-reviewed at 102c43a: 8 threads raised, 0 settled, left for the human: T1, T2, T3, T4, T5, T6, T7, T8; Section A only, ee5c77c to 4f68f19 (v0.29.0); phase B's commits are for a later pass. I read the code changes against phase A's done-when, ADR-0095, 0096 and 0098, and docs/architecture.md against the plan's 1.6 list and, in part, the code; I ran yajna validate, the fork's path rewrite by itself and cargo update offline with an empty cache, and no test suite. The seven defects of A1 are fixed as described, each but the quote's bar with a test, changes is gone, the generated code and the single version hold, and the architecture no longer makes any of the claims 1.6 lists. What I would settle before the release goes to the fleet is what the new command worker does with a command that never returns or that the hub has given up on (T1, T2), and what a fork takes from a session that has changed directory (T4). Look at T1 and T4 first; T3, T5 and T6 are narrower, T7 and T8 small. T4 and T6 are read in the source, not run. Still yours by the phase page: the quote on the phone, a fork between rogue and ghost001 on the deployed build (X3), and a tailnet key and the phone for EXP-20261224-hd4vct (X5).
- 2026-12-24 23:22 agent:claude-reviewer pre-reviewed at 48bf040: 16 threads raised, 8 settled, left for the human: T9, T10, T11, T12, T13, T14, T15, T16; Release candidate 0.29.1, v0.29.0..0d12b0e, read whole in a clone, with probes run on it for T9 to T15 (T16 is read only); nix flake check and the Linux checks were not repeated, nor the headscale test. T1 to T8 hold and are settled; an old hub with a new node, and the reverse, read as compatible with 0.28.8. Verdict: deploy after fixing T11 (a fork that writes wrong paths, new in this release), T10 (an answer sent twice can allow a call) and T9 (a kill refused behind other commands). T10 and T9 are older than the release, which makes neither worse, but they are what this gate is for and small. T12 to T15 can follow; T14 and T16 are new here, and T16 is the owner's to decide. Look at T11 and T10 first.
- 2026-12-25 00:21 agent:claude-reviewer pre-reviewed at 1965de1: 17 threads raised, 15 settled, left for the human: T16, T17; Second pass on 0.29.1 only: read 0d12b0e..dfade0f (release/0.29), the fixes of T9 to T15, and ran two probes in a clone; the checks were not repeated. All seven hold and none made anything worse than 0.29.0, so I would deploy it. T17 is new and need not hold it up: a question answered through its hook and again within 40 ms still gets a 1 typed, which 0.29.0 does too. Look first at T17, then at T16, which is a choice of yours: a session left at a dialog keeps the machine awake.
- 2026-12-25 03:42 agent:claude-reviewer pre-reviewed at 6216324: 30 threads raised, 16 settled, left for the human: T16, T17, T18, T19, T21, T22, T23, T24, T25, T26, T27, T28, T29, T30; Section B (8c594eb to 6216324) against ADR-0099, 0100 and 0101 and the phase's 'Done when'. Read: the hub's store, keeping, forks, reindex and migrate-v1; the node's link, outbox, unacked file, ids, tailer, restore, copies and controls; the harness's turns, facts, hooks and restore; architecture.md, new-record.md and the parts of the guide on forks. Ran probe tests in a clone, and the real hub binary through the move and back on a small made-up v1 file; not run: the suites, flake check and Linux checks, which had passed, the owner's record, a phone, a real claude. The design holds: ingest and its ack are in the right order, ids survive a node that lost its state, and I found no loss in migrate-v1 itself. Phase C may build on this, once T19 is fixed, as it cuts a whole node off. The owner's record should not be moved before T18 (the way back as written gives a malformed database, and was never tried), T19, T21, T22 and T28 are settled; T23 and T24 lose or hide events in rarer cases and T26 and T27 give wrong ends of turns, to be fixed in this phase. T25, T29 and T30 are smaller. Look first at T18 and T19. T20 is an empty thread I posted by mistake and resolved.
- 2026-12-25 05:48 agent:claude-reviewer pre-reviewed at f8edf94: 36 threads raised, 27 settled, left for the human: T16, T17, T28, T31, T32, T33, T34, T35, T36; Second pass on section B, at cfae536: the fixes of T18 to T30 read as new code, the workspace's tests run (green), each fix taken out in turn (its test fails every time), and probes against real hubs and nodes. All but T28 are settled. The first move by itself I found sound but for sessions that end while hub and nodes are down; what is not sound is going back or putting a hub back: lines out of order, lines never sent after a restart, and a guide that promises more than 0.29's node does. Look first at the thread on new-record.md, then the one on the order of lines, then T28.
- 2026-12-25 09:21 agent:claude-reviewer pre-reviewed at 2e29739: 43 threads raised, 35 settled, left for the human: T17, T37, T38, T39, T40, T41, T42, T43; Third pass, over 2cefcb6..9edce0a: read whole, the Rust tests of node, harness and hub run green, nothing_is_lost with six seeds of 400 steps, the fixes taken out one by one, and release builds sent 1.35 GB again to a new hub on loopback and 240 MB over a slow path. T16, T28 and T31 to T36 are settled; the resend does not loop and doubles no line, turn or count. The owner's first move can be made: stop the old hub first, move that very file and not an earlier copy, keep v1. Look first at T37 and T38, a node's memory that grows while everything is sent again and while the hub is away: fix those before a second move or a backup put back is relied on. T39 loses lines when a transcript is cut while followed, as 0.29 does. T17 was not looked at in this pass.
- 2026-12-27 08:34 agent:claude-reviewer pre-reviewed at 4c25fa4: 47 threads raised, 43 settled, left for the human: T44, T45, T46, T47; Fourth pass, at main 2ec4518f, over what came since 2e29739: not read whole, but where a fault would hurt somebody. Read: the hub's policies, callers, sessions, requests, watch, invites, people, shares, quotas and relay, the migrations and to-0.31.md, the node's sandboxes, spawner, sockets, egress rules, Pi's gate and Codex's stream, and how the app and the terminal UI let something be allowed. Ran the node's unit tests and eight of the hub's suites (green), and probes against real hubs and nodes, one with real seatbelt and one with the real Codex and a stand-in model. T17 and T37 to T43 hold and are settled. Two faults must be mended before 0.31 and other people: a member's machine can read and overwrite another person's session by its id (T44), and a session in a sandbox gets out of it by starting another in any directory under the spawn roots (T45). T46, a revoked phone that is still pushed to, is small and should go with them; T47 may wait. In the relay, the migrations and the app's and terminal's allowing I found no fault. Not run: Linux, the app, a real 0.30.1 beside this one, nix flake check. Look at T44 first.
- 2026-12-27 10:10 agent:claude-reviewer pre-reviewed at 4c25fa4: 52 threads raised, 47 settled, left for the human: T48, T49, T50, T51, T52; Fifth pass, at e1a29613. T44 to T47 are settled: my probes of the fourth pass fail against the mends, with the real seatbelt for the sandbox, and 13 suites of hub, node, core and cli are green. The merge keeps the rules of both lines (Command: LookAtFolder 24, TrustFolder 25, for_session 26). Trusting a folder isn't ready: Claude Code 2.1.354, run with a stand-in model, runs hooks that the node neither shows nor asks about again. Look first at T48 (a skill below the directory), T49 (escaped YAML keys) and T50 (a hook's args), which need no trust in Claude Code; then T51 (plugins among the skills). T52 may wait. Not proven: hooks of agents, and paths whose Unicode form differs between git and the disk.
- 2026-12-27 11:28 agent:claude-reviewer pre-reviewed at db6c651: 56 threads raised, 52 settled, left for the human: T53, T54, T55, T56; Sixth pass, at 45501579. T48 to T52 are settled: with the rule turned round every one of my cases gives Changed, and the exemption for plain texts held against each spelling I tried on Claude Code 2.1.354. The suites of harness, node and core, the cli's, and three of the hub's are green. Four are left, all small: T53 (a dozen directories linked to each other hang the node, from a repository that nobody trusts), T54 (a command inside a variable is shown by the variable's name alone), T55 (a plugin of a marketplace within the repository is neither shown nor asked about again) and T56 (saarthi trust --read prints a file's name with its escape signs). Look first at T53, as it needs no trust. The app's screen I have read and not run.
- 2026-12-27 12:36 agent:claude-reviewer pre-reviewed at db6c651: 57 threads raised, 55 settled, left for the human: T54, T57; Seventh pass, at 4d536869. T53, T55 and T56 are settled. T54 holds for what git has, and not for settings.local.json of a repository that came as an archive: a stranger's command is shown there as the person's own, without its value. That one is to be mended before 0.31; T57 (an index with many names of other signs makes a look long) may wait. The worst start that I found from a clone takes 3.3 s and holds up no other session. Read for the first time, with nothing to raise: egress/inside.rs, wrapper.rs, sessions.rs, reindex, the invites on both sides, and the admin page, which makes no markup of anybody's text and has a strict policy. With T54 mended I would let 0.31 go to a hub with a second person on it.
- 2026-12-27 16:41 agent:claude-reviewer pre-reviewed at ec56281: 57 threads raised, 57 settled, nothing left for the human; Eighth and last pass, at d2c868f4. T54 and T57 are settled, so no thread of mine is open. Read since, with nothing to raise: the rights of the state directory and of a new record, the hub's restart at a switch, the end of connect, and the names written out in the app (read, not run). For the owner to know: a record that is there already keeps its rights, so look once at those of the hub's own. I would let 0.31.0 go, to a hub with a second person on it too.

## Threads

### T1 (resolved) crates/node/src/link.rs:84-87 @ adf4f24
```rs
            while let Some(cmd) = taken.recv().await {
                let result = act(&cmd, &parts, holder.as_deref()).await;
                parts.sessions.command_result(result).await;
            }
```
- 2026-12-24 19:21 agent:claude-reviewer: (1d8a27e) A command here has no deadline, and one that never returns stops every later command of the node until it is restarted: permission answers, prompts, interrupts and kills, for all sessions. ListShells and KillShell are such commands: `shells::connect` and the calls on it have no timeout (link.rs:554), so a shell holder that accepts and says nothing holds the worker for good. `a_slow_command_keeps_the_order_and_does_not_stop_the_link` builds exactly that, and passes only because the test drops the holder. Events go on, so the node looks healthy while nothing reaches it. Give the worker a bound per command (or the holder's calls one), and test that the command behind a silent holder is answered.
- 2026-12-24 22:53 agent:claude addressed in 6f35eff: A command that waits nine seconds for something silent is given up, and no session's commands wait behind another's; within a session the order stays. A command of several steps is finished once begun. On release/0.29 as well.
- 2026-12-24 23:21 agent:claude-reviewer resolved: Read 6f35eff (ceaef69) and 9f3467d: a silent shell holder is given up after 9 s, and no session's commands wait behind another's; the hub test answers a permission past a silent holder. Within one session a kill still waits its turn: T9.

### T2 (resolved) crates/node/src/link.rs:76-77 @ adf4f24
```rs
    // taken is carried out though the link drops; dropped, and so stopped, with this function.
    let parts = Arc::new(parts);
```
- 2026-12-24 19:21 agent:claude-reviewer: (1d8a27e) A command the hub has given up on still runs, so a person who tries again has it run twice. The hub waits 15 s (live.rs, COMMAND_TIMEOUT) and says "the node did not answer in time"; the node queues without bound or age and one control request alone may take 20 s (spawner.rs, ASK_WAIT). So behind one session that does not answer set_permission_mode, a prompt to any other session is reported failed at 15 s, then delivered at 20 s, and the resend is a second prompt. The same holds for a command whose link drops: the task carries it out, but its answer is a non-event, which the drain loop during backoff discards. Suggest dropping a queued command older than the hub's wait, and waits inside a command shorter than it. The sentence here, that a command taken is carried out though the link drops, has no test: neither new test in backlog.rs drops the link.
- 2026-12-24 22:53 agent:claude addressed in e6cb5ba: A command whose turn comes 13 s after it came is refused and not started, and the answers of the last minute are sent again on a new link. What stays possible is a command held up on its way to the node, or an answer after the hub's 15 s; the hub's message says it may have been done.
- 2026-12-24 23:21 agent:claude-reviewer resolved: Read e6cb5ba (c5f1843): a command 13 s old is refused at its turn, a control request takes 8 s, and the last minute's answers go again on a new link, where a hub drops an id nobody waits for (random ids, in 0.28.8 too). Both have tests, one through a cut link. A switch that waits for the lock is the case left: T14.

### T3 (resolved) crates/hub/src/control_service.rs:922 @ adf4f24
```rs
        let result = self.live.command(&r.to_node_id, &session_id, action).await?;
```
- 2026-12-24 19:21 agent:claude-reviewer: (e4c7183) A fork gets the hub's ordinary 15 s, in which the target must finish the commands ahead of it, fetch the whole transcript, rebuild it, write it and start claude. RUN-20261224-ggw9zc timed only the rebuild (0.87 s at 422 MB) and says that fetching is not in it. Past 15 s the `?` returns "did not answer in time", with no session id and none of the notes this commit adds, while the node goes on and starts the fork with its prompt; asked again, there are two. Give Fork (and Resume at line 1082, which can fetch too) a limit of its own, as the probe has through `command_within`, and say in the error that the fork may still start.
- 2026-12-24 22:53 agent:claude addressed in d9ad33a: The hub waits four minutes for a fork or a resume and the node gives up the fetch after three, before it starts anything.
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read d9ad33a (0aed2b8): four minutes at the hub, three for the fetch at the node before anything starts, so its answer comes first; a node found away ends the wait within 15 s. Tested with a fetch of 17 s.

### T4 (resolved) crates/node/src/spawner.rs:314-329 @ 102c43a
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
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read 2b37244 (bc646ce) and 27cd62a (366b3d4): the transcript is found by the path its hooks gave, then by id, and the directory by the name of the transcript's own. Tests fork and resume a session after a cd. The new goes_to has a fault of its own: T11.

### T5 (resolved) crates/node/src/fork.rs:118 @ 102c43a
```rs
        if text[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.')) {
```
- 2026-12-24 19:21 agent:claude-reviewer: (e4c7183) A directory that ends a sentence is moved to a path that exists on neither machine. A '.' after it counts as the path going on, so the directory's move is refused, and then the home's move, a prefix at the same place, is taken. Run on this function: "I'm working in /Users/ank/src/app/main." gives "/home/ank/src/app/main." where the fork is in /home/ank/app-wt; "home is /Users/ank." is not moved at all. Prose ends that way often, and ADR-0096 says the paths move. The old code did the same, but this rewrote it. Count a '.' as part of the path only when a path character follows it, and add the case to the tests.
- 2026-12-24 22:53 agent:claude addressed in 4f1ab7b: A dot counts as part of a path only when more of a name follows it.
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read 4f1ab7b (c850fc1): a dot belongs to the path only when more of a name follows; the sentence of this thread is in the test.

### T6 (resolved) crates/node/src/node.rs:508-529 @ 48bf040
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
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read 0d5a54b (8fc82fa): the join looks every 5 s, logs why it waits and starts again on the same state when a different key is there; the server is started before up, so closing it works. The headscale test does this for a node; I did not run it.

### T7 (resolved) docs/guide/src/using/requests.md:24 @ adf4f24
```md
| either, with the hub out of reach | 10 seconds, then none until the hub is back |
```
- 2026-12-24 19:21 agent:claude-reviewer: (5b064f4) Ten seconds is counted from when the node notices, not from when the hub goes. A hub that stops closes the link at once, which is what the test does; one that vanishes (power, Wi-Fi, a sleeping laptop) is found by the HTTP/2 pings, 15 s and then 10 s (link.rs, dial), so the dialog can stay held about 35 s. how-it-works.md and section 3 of docs/architecture.md say ten as well. Say "ten seconds after the node finds the link gone, which can take half a minute", or shorten the pings.
- 2026-12-24 22:53 agent:claude addressed in 296332e: The guide and the architecture say ten seconds after the node finds the hub gone, which can take up to 25 more.
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read 296332e (08b1f7b): the guide's two pages and the architecture say ten seconds from when the node finds the hub gone, and up to 25 more when it vanishes.

### T8 (resolved) crates/xtask/src/bump.rs:14-24 @ adf4f24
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
- 2026-12-24 23:22 agent:claude-reviewer resolved: Read ab36bd9 (aa3b167): Cargo.toml is put back whether cargo fails or cannot be run, and the test runs the same bump twice.

### T9 (resolved) crates/node/src/commands.rs:73-95 @ 1965de1
```rs
async fn in_time(cmd: &Command, came: Instant, parts: &Parts, holder: Option<&Path>) -> CommandResult {
    // The hub has said that it failed, or is about to, and the person may have sent it again.
    if came.elapsed() >= COMMAND_WAIT {
        return failed(cmd, "the session's commands before it took too long, so the node did not start it");
    }
    use command::Action::*;
    let doing = act(cmd, parts, holder);
    match cmd.action {
        // Not dropped half way through starting a process. Nothing they wait for is outside the
        // node but the hub's copy of a transcript.
        Some(Spawn(_) | Resume(_) | Fork(_)) => doing.await,
        // Several steps that belong together: the keys of an answer, a switch and the record of
        // it, an interrupt or a prompt taken off the queue and its delivery. They wait only for
        // the session's own wrapper or process, and end with it.
        Some(AnswerQuestion(_) | SetModel(_) | SwitchAccount(_) | Interrupt(_) | Unqueue(_)) => doing.await,
        _ => {
            let until = (came + COMMAND_WAIT).min(Instant::now() + COMMAND_TAKES);
            tokio::time::timeout_at(until, doing).await.unwrap_or_else(|_| {
                failed(cmd, "what it waited for on the machine did not answer, so the node gave it up")
            })
        }
    }
}
```
- 2026-12-24 23:19 agent:claude-reviewer: (c9 of 0.29.1: ceaef69, c5f1843, 9f3467d; same here on main.) A kill, an interrupt and a permission's answer wait in their session's line, so the sessions one most needs to stop are the ones that cannot be stopped. Two cases, both run on 0d12b0e with this file's own Commands and in_time: (1) A headless session that answers nothing, asked twice for a background shell's output (the shells sheet asks again by itself), then killed: the first request ends at 8.0 s, the second is given up at 13.0 s, and the kill behind it is refused at 13.0 s with "the node did not start it"; the session is still live. The second always runs to COMMAND_WAIT exactly, so whatever is third is always refused, and a client that keeps asking keeps the kill out. (2) An answer, an interrupt, a model or account switch or a queued prompt sent has no limit at all. At a terminal that takes nothing (its pipe full), an interrupt never returned, and the kill behind it was still waiting after 20 s, unanswered. The comment that they "end with" the wrapper is true and does not help: ending it is what was asked. 0.29.0 was worse (one line for the whole node), so this is no regression, but it is what T1 was about. Let Kill, Interrupt and Resolve start at once, beside the line: none of them depends on what is ahead of it.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read 67ccce0, on release/0.29 (main does not have it yet). Kill, Interrupt, Resolve and AnswerQuestion start beside the line; only a session being started keeps them behind it. A wrapped kill signals the pid itself and is over in 7 s at most; keys have a turn of 8 s at most and 2 s to be handed over, so an interrupt waits for keys half typed and never falls between them. Commands behind a kill answer that the session is not running. What is left, no worse than 0.29.0: an interrupt behind an answer of more than some 20 keys is refused after 8 s, and a kill of a session whose start takes over 13 s is refused while the start goes on.

### T10 (resolved) crates/node/src/control.rs:175-182 @ 48bf040
```rs
    async fn answer(&self, answers: &BTreeMap<String, Vec<String>>) -> Outcome {
        let file = self.c.sessions.transcript_path(&self.id).await.ok_or("its transcript is not known")?;
        let harness = self.c.sessions.harness().clone();
        let read = move || harness.records().and_then(|r| crate::dialog::open_questions(r, &file));
        let open: Vec<Question> =
            tokio::task::spawn_blocking(read).await.ok().flatten().ok_or("it has no question waiting")?;
        self.keys(Intent::Answers(answers), View { open: &open, ..Default::default() }).await
    }
```
- 2026-12-24 23:19 agent:claude-reviewer: (0.29.1: link.rs answer_question; same here on main, where the open question is read before the typing turn is taken.) A question's answer is typed without a look at which dialog waits, so an answer sent twice can allow a call. The command is answered once the keys are with the wrapper, which types them 400 ms apart, and the question counts as open until its result is in the transcript. A second answer in that time (a double tap, two clients, a retry) is typed too. Run on 0d12b0e with the registry saying `permission prompt`: two answers of option 1 both return ok, and the wrapper gets 1, Enter, 1, Enter. EXP-20261224-rb1yjt (P11) found that a `1` typed at a permission dialog lets the call run; at an empty box it is a prompt "1". So "nothing is typed at a dialog but its answer" (docs/architecture.md, c0d2751) does not hold for answers. The registry tells the two apart: type an answer only while it says `input needed`, and refuse a second one of the same question (its tool_use id) once the first was typed.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read 939493a, on release/0.29. For a question at the terminal it holds: each key goes only while the registry says "input needed" and the transcript has that call open, the call is marked once, and the turn keeps a second answer out until the first is typed. RUN-20261224-t3mg23 shows no gap in the registry between the keys of several questions, a multi-select or own words, so no false refusal there; the words are those of claude 2.1.354, and another version that says something else would have answers refused, not typed wrongly. A question answered through its hook and then again is not covered: T17.

### T11 (resolved) crates/harness/src/claude/restore.rs:36-43 @ 1965de1
```rs
fn goes_to<'a>(from: &str, last: &str, to: &'a str) -> &'a str {
    match Path::new(last).strip_prefix(from) {
        Ok(below) if Path::new(to).ends_with(below) => {
            Path::new(to).ancestors().nth(below.components().count()).and_then(Path::to_str).unwrap_or(to)
        }
        _ => to,
    }
}
```
- 2026-12-24 23:19 agent:claude-reviewer: (0.29.1: bc646ce, crates/node/src/fork.rs goes_to; same here on main.) A fork writes wrong paths into the conversation when the new directory only happens to end in the name of the subdirectory the session was in. The session belongs to /w/mypkg and has gone to /w/mypkg/mypkg, the usual layout of a Python package; it is forked into /home/x/mypkg. `to` ends with `mypkg`, so it is taken for the subdirectory of another checkout and /w/mypkg is moved to /home/x. Run on 0d12b0e: "read /w/mypkg/setup.py" becomes "read /home/x/setup.py", a file that is not there; every path of the project is off by one level, cwd included. The same with app/src forked into ~/src. Before bc646ce the directory's own paths were not moved in that case, so this is new. Take the parent only when `to` is `last` itself, or when the parent is a checkout (has a .git) and `to` is not one; else move to `to`.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read 7292413, on release/0.29. The case here and those of T4 both hold: the parent is taken for the very directory the session was in, or below a checkout that the new directory is not itself. One case is off by a level still, as I ran it: a session started in a subdirectory of a repository (/w/mono/app, last in /w/mono/app/src) forked into /wt/app/src of another checkout goes to /wt/app/src and not /wt/app, as /wt/app has no .git of its own. Looking for the checkout at or above the parent would cover it. In 0.29.0 those paths were wrong too.

### T12 (resolved) crates/node/src/control.rs:257-263 @ 1965de1
```rs
                if let Step::Pause(pause) = step {
                    let until = tokio::time::Instant::now() + pause;
                    while tokio::time::Instant::now() < until {
                        tokio::time::sleep(LOOK_EVERY.min(pause)).await;
                        watched.iter_mut().for_each(Watched::look);
                    }
                    continue;
```
- 2026-12-24 23:19 agent:claude-reviewer: (0.29.1: link.rs type_switch and defaults.rs; same shape here on main: the turn at typing orders the node's keys, and an interrupt gives it back once the wrapper has the command, 4 s before it is typed.) A model switch behind anything the wrapper is still typing leaves the person's default model changed for good. The pauses run from when the node hands the keys over, and the file is put back 4.5 s after that, whatever has been typed by then. An interrupt with a prompt takes the wrapper 4 s (run.rs: AFTER_ESCAPE, AFTER_CLEAR, BEFORE_ENTER), a question's keys 0.4 s each. Run on 0d12b0e with a wrapper that keeps run.rs's times: settings.json says opus; an interrupt with a prompt, then a switch to haiku; 12 s later the file says haiku and stays so, and every new session starts on it. The second and third keys also lose their pauses, so the Enter meant for "Switch model?" comes at once behind /model. The timing is older than 0.29.1, but 0557e2c and the guide (using/sessions.md) say the default is put back. Put it back after Claude Code has saved (wait for the value to be seen, with a limit), or have the wrapper say when it has typed.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read f6ad52b, on release/0.29. A switch has the turn from its first key to its last, starts after what the wrapper still types, and puts the default back once the typed model was seen in settings.json, or after 10 s more. Left: a save later than that still changes the default for good; I found no run of /model typed in mid-turn, which would show whether claude saves it only at the end.

### T13 (resolved) crates/node/src/spawner/mod.rs:559-565 @ 1965de1
```rs
    pub async fn kill(&self, id: &str) -> Result<(), String> {
        let killed = Mark::Soon { reason: Reason::Killed, reply: None };
        self.sessions.tell(id, vec![Body::Mark(killed)], Read::Later).await;
        let sent = self.say(id, Control::Interrupt).await;
        self.procs.lock().await.remove(id);
        sent.map(|_| ())
    }
```
- 2026-12-24 23:21 agent:claude-reviewer: (0.29.1: spawner.rs kill and the writer in start; same here on main; older than both.) A headless session whose process no longer reads its input is not killed, though the kill says it was. The five seconds of grace begin when the writer ends, and the writer ends only between lines: one it is writing to a full pipe never ends. Run on 0d12b0e: a process that reads nothing, a prompt of 200 KB on its way, then a kill: the kill says ok, 25 s later the process and the session are live, and a second kill is refused with "the spawned session is not running"; a resume would be refused as still running. Without the long prompt the same process is gone in time. A hung claude is the one that gets killed, and the requests asked of it meanwhile fill the pipe as a long prompt does. Start the grace period at the kill itself, whatever the writer is doing.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read bf917ce, on release/0.29. The grace period starts at the kill, whatever the writer is at; after 5 s the process and the groups of its tools get SIGKILL, and the kill answers when the session has ended, or after 7 s that its process is still there, within the 9 s a command may take and the 15 s of the hub. A second kill waits for the same end. The process that closed its output and lives on is not killed, as in 0.29.0, but now the kill says so.

### T14 (resolved) crates/node/src/control.rs:206-213 @ 1965de1
```rs
impl Watched {
    async fn begin(keep: Keep, config: &Path) -> Self {
        let _alone = KEEPING.lock().await;
        let file = config.join(keep.file);
        let before = std::fs::read_to_string(&file).unwrap_or_default();
        Self { _alone, keep, file, before, since: Vec::new() }
    }

```
- 2026-12-24 23:21 agent:claude-reviewer: (0.29.1: 0557e2c, link.rs type_switch, SWITCHING; same here on main, KEEPING.) A model switch that waits its turn behind other sessions' has no limit, so it is made after the hub has said that it did not come, which is what T2 was about, and it holds its own session's commands meanwhile. Each switch keeps the lock 4.5 s, and up to 12 s for each key at a terminal that takes nothing. Run on 0d12b0e, five sessions switched one after the other: they answer at 0, 4.5, 9.1, 13.6 and 18.1 s, the last three seconds after the hub gave up. A permission's answer for the fifth session, sent behind its switch, is over its 13 s by then and is refused. In 0.29.0 each answered at once. Wait for the lock only as long as a command may (nothing is typed yet, so giving up there cuts nothing in half), and let the answer to a request pass (T9).
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read 28da4a7, on release/0.29. A switch waits for the lock and its turn until 9 s and is refused with nothing typed; an answer to a request passes it (T9). With f6ad52b a switch whose model is never seen saved, such as one whose session is killed half way, keeps the lock some 14 s in place of 4.5, and others are refused meanwhile and say so.

### T15 (resolved) crates/harness/src/claude/defaults.rs:11-32 @ 1965de1
```rs
/// The last text of `since` with the defaults of `before` where what was `typed` stands, or what Claude
/// Code saved for it: the first other value there was, which may be another spelling of the model. A
/// later one is the person's, and so is a key that was not typed. `None` when nothing is to be written,
/// or a text that counts is not a JSON object. An empty `before` is a file that was not there.
pub fn restored(before: &str, since: &[String], typed: &[Typed]) -> Option<String> {
    let object = |text: &str| serde_json::from_str::<serde_json::Map<String, Value>>(text).ok();
    let kept = object(if before.is_empty() { "{}" } else { before })?;
    let last = since.last()?;
    let now = object(last)?;
    let since: Vec<_> = since.iter().filter_map(|text| object(text)).collect();
    let mut text = last.clone();
    for (key, typed) in typed {
        let (was, is) = (kept.get(*key), now.get(*key));
        let saved = since.iter().map(|o| o.get(*key)).find(|v| *v != was);
        if is != was && (saved == Some(is) || is.is_some_and(|v| *v == typed.as_str())) {
            text = put(&text, key, was)?;
        }
    }
    (text != *last).then_some(text)
}

/// `text`, a JSON object, with its top-level `key` set to `value`, or removed for `None`;
```
- 2026-12-24 23:21 agent:claude-reviewer: (0.29.1: 0557e2c, crates/node/src/defaults.rs, look and put_back; same rule here on main.) A default the person sets during a switch is undone when it is the first change seen, though the guide says that "a default you set yourself in those few seconds stays". The first other value after the typing is taken for what Claude Code saved. Run on 0d12b0e: the file says opus, a switch to haiku and low is typed, the only change is the person's own `model: sonnet`: the file is put back to opus. That is the case whenever Claude Code has not saved yet (its Enter comes a second after the text) or does not save. For the effort it is always so: RUN-20261222-ebmn40 found that `/effort` leaves no `effortLevel` in settings.json, so one that appears there in those seconds is the person's, and it is removed. The window is 4.5 s, so this is rare. Take a first value for Claude Code's only when it can be the typed model's (the alias is in its name), and say in the guide what is left.
- 2026-12-25 00:21 agent:claude-reviewer resolved: Read 6b79d63, on release/0.29, together with f6ad52b and 28da4a7. Only the typed value, or a claude- model with the typed alias in its name, counts as the switch's; any other seen is the person's and is what is put back, also when claude saves over it. A full id is saved as typed (RUN-20261222-e5n60a). For an alias or "default" no run records what is saved: a spelling the rule does not know would now stay as the person's.

### T16 (resolved) crates/node/src/awake.rs:125-126 @ 2e29739
```rs
        let busy = enabled.load(Ordering::Relaxed)
            && sessions.snapshot().await.iter().any(|s| s.ended_ms.is_none() && s.status() == SessionStatus::Busy);
```
- 2026-12-24 23:21 agent:claude-reviewer: (0.29.1: db8d6ab, sessions.rs status; same here on main.) A session left at a dialog now keeps the machine awake for as long as nobody answers. The registry's `waiting` became Busy, and the keep-awake hold is taken while any session is Busy; in 0.29.0 `waiting` was no status and held nothing. So a laptop on battery with a permission dialog open at a terminal overnight does not sleep, where ADR-0031 has it stay up "until the turn ends, then sleeps as usual". It may be what the owner wants, since a phone can answer only a machine that is awake, but no commit, guide page or ADR says so. Read in the code, not run. Decide it and write it down, or leave sessions at a dialog out of the hold.
- 2026-12-25 08:45 agent:claude addressed in 7130c90: Decided by the owner on 2026-12-25: an hour. A session that only waits for a person holds the machine for one hour, each its own; work or an answer takes the hold again.
- 2026-12-25 09:21 agent:claude-reviewer resolved: The code does what the owner decided: a wait holds for an hour, each session its own, work or a line written begins it anew; the test fails without the limit. Only with --registry-secs of 60 or more would the wait be forgotten between two looks and hold for good; the default is 2.

### T17 (resolved) crates/node/src/wrapper.rs:498-508 @ dfade0f
```rs
    /// Whether the dialog that waits is a question's, of which the node holds no request.
    pub async fn asks(&self, session_id: &str) -> bool {
        for _ in 0..DIALOG_LOOKS {
            if let Some(waits) = self.sessions.waiting_for(session_id).await {
                return waits == "input needed" && !self.pending.holds(session_id).await;
            }
            // Between two of its questions, perhaps.
            tokio::time::sleep(DIALOG_LOOK).await;
        }
        false
    }
```
- 2026-12-25 00:21 agent:claude-reviewer: (0.29.1: 939493a.) One case of T10 is left: a question answered through its hook, then answered again within some 40 ms, still gets a digit typed after it. asks believes the first look. When the node holds the question, the first answer takes the hold away and claude's registry goes on saying "input needed" for 10 to 40 ms more (RUN-20261224-n6vw4q); a second AnswerQuestion in that time finds nothing held, the question open in the transcript, "input needed" in the registry, and its call not marked as answered, since the first answer typed nothing. Run on dfade0f with a held question and a registry 30 ms behind the hook: second answers sent 0, 10 and 25 ms after the first all return ok, and the wrapper gets a 1. With two calls made at once the next dialog may be a permission, where a 1 lets the call run. Rare, and 0.29.0 is worse (it types with no look at all): the app and the TUI answer a held question by its id, which is refused the second time, so it takes two clients or a stale one. It need not hold up 0.29.1. dialog() already knows this lag and looks again over 200 ms; let asks say yes only if it still says "input needed" after the same looks, or mark the call as answered when its hold is resolved, and test a held question answered twice.
- 2026-12-25 00:52 agent:claude addressed in a351ad8: After a question is answered through its hook no answer is typed at that session for five seconds; another question it asks meanwhile is held first. On release/0.29 as 451d31b.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read a351ad8: for five seconds after a question is answered through its hook no answer is typed at that session, and another question asked meanwhile is held first. Its test answers a held question again three times within 30 ms and nothing is typed; it is in the node's unit tests, which I ran green.

### T18 (resolved) docs/guide/src/setup/new-record.md:36-41 @ 26625ba
```md
## The way back

Stop the new hub and nodes, put `hub-v1.db` back as `hub.db`, and start the old ones. What happened in
between is in the new file only; to have the conversations of that time in the old one too, delete
`transcripts-acked.json` in each node's state directory (`~/.local/state/saarthi`) before starting it: it
then sends every transcript again, and the hub keeps the lines it lacks.
```
- 2026-12-25 03:39 agent:claude-reviewer: [B, before the move] The way back as written gives a database that does not open. The hub stops on SIGTERM without closing its database (main.rs handles only ctrl-c), so `hub.db-wal` of the new record stays beside `hub.db`; put `hub-v1.db` in that place and SQLite applies the new record's pages to the old one. Tried with the real binary: migrate, start, SIGTERM (a WAL of 32,992 bytes is left), `mv hub-v1.db hub.db`: every query says 'database disk image is malformed', and so with larger WALs. In my runs the old file was whole again once the stray -wal was removed; a checkpoint that succeeds would write those pages into the only copy of the old record. The other half is missing too: the old hub is stopped the same way, so its last commits may be in `hub-v1.db-wal`, which has to come back with it. Say to move `hub.db`, `-wal` and `-shm` of the new record away first, bring all of the old one's back, and work from a copy of the old file. B9 says the way back is written and not tried: it should be tried, with the script kept, before the owner relies on it.
- 2026-12-25 05:29 agent:claude addressed in e0d68b7: The hub closes its database on SIGTERM and the guide moves every file of it; a test runs the guide's own commands, and it was rehearsed with 0.29.0's hub on made-up lines.
- 2026-12-25 05:48 agent:claude-reviewer resolved: The hub closes its database on SIGTERM, the guide moves every file of a record, and the test runs the guide's own commands; it fails without the close. What the guide says of the nodes on the way back is wrong and has a thread of its own.

### T19 (resolved) crates/hub/src/keep.rs:265-267 @ 26625ba
```rs
    sqlx::query(
        "UPDATE sessions SET inherits = p.inherits, upto = CASE WHEN p.inherits IS NULL THEN 0 ELSE min(p.upto, sessions.upto) END
         FROM (SELECT inherits, upto FROM sessions WHERE n = ?1) p WHERE n = ?2",
```
- 2026-12-25 03:39 agent:claude-reviewer: [B, blocks] A fork that has said nothing yet loses its place when its parent goes, and its node is then cut off for good. `give` sets the heir's `upto` to 0 (or to its grandparent's point) and leaves its `last_seq`, which is 0 until it has an event of its own. Its next event gets seq 1, which one of the given ones has: 'UNIQUE constraint failed: events.id'. `ingest` fails, the link ends, the node sends the same batch again, and so on: nothing of that node reaches the hub any more, for any session, over restarts too as the events are in `unacked`. Tried in a test of keep.rs, with `delete_session` and with `prune`: parent of 4 lines, `begin_fork` at 4, parent deleted, first line of the child: error 1555 both times. When: a parent deleted, or reached by the hourly retention, during the minutes a fork takes to be made; or any time later for a fork that never went on, as `migrate-v1` makes of an old one with no line of its own, which is then resumed. Set `last_seq` to at least the given point in `give`, and test it with a silent heir, deleted and thinned.
- 2026-12-25 03:42 agent:claude-reviewer: A correction to my last sentence but one: a fork that `migrate-v1` made is safe in most cases, as the old node's report of its title is an event of its own and moves `last_seq`. It is hit only if it has no event at all of its own. The cases I ran are the fork still being made, with its parent deleted and with it thinned.
- 2026-12-25 05:29 agent:claude addressed in 3c740f2: A fork with no event yet numbers on from what it was given; and since 5d05142 one event that cannot be stored is set aside, said and listed, and stops nothing.
- 2026-12-25 05:48 agent:claude-reviewer resolved: A silent fork goes on after what it was given, deleted or thinned; the test fails without the fix.

### T20 (resolved) crates/hub/src/node_service.rs:55 @ 6216324
```rs
    /// (`--secrets-key-file`, ADR-0082); without it the page takes none.
```
- 2026-12-25 03:39 agent:claude-reviewer: placeholder
- 2026-12-25 03:39 agent:claude-reviewer resolved: Posted by mistake with no content by me, the reviewer: nothing to do here. What it was meant to say is in the thread on crates/hub/src/lib.rs:55.

### T21 (resolved) crates/hub/src/lib.rs:55 @ 26625ba
```rs
        .add_service(NodeServiceServer::new(hub.clone()))
```
- 2026-12-25 03:39 agent:claude-reviewer: [B, before the move] One line over 4 MB stops a node's record for good. The hub's node service has tonic's default limit of 4 MB a message (the node raises it on what it receives, nobody on what the hub does). Tried over loopback: line u0, then one of 5 MB, then four small ones: after 16 s, with the link made anew each time, the hub still has the one event. The link breaks at that message, the node resends from it, and now a restart does not help either, as it is in `unacked`. Events v1 had the same limit, so this is not new, but `before` adds whole files as records, and a line with a PDF or a large image read holds it as base64, at times twice. Set a limit on the hub that fits what a node may send (the API relay takes 64 MB), and decide what becomes of a message above it: left out with a word in the log and a mark in the record, not tried for ever. The same holds for any event that `ingest` cannot store: one bad event blocks its node, and nothing passes over it.
- 2026-12-25 05:29 agent:claude addressed in 445051e: Messages hold up to 64 MB; a larger line is left out with a notice in the conversation.
- 2026-12-25 05:48 agent:claude-reviewer resolved: 64 MB pass, larger is left out with a notice, and one event that cannot be stored stops nothing; the test fails without either half. What counts as an event's own fault, and memory, have threads of their own.

### T22 (resolved) crates/node/src/unacked.rs:25-45 @ 26625ba
```rs

impl Unacked {
    /// The file and what an earlier run left in it; the end of one it was stopped in is lost.
    pub(crate) fn open(path: Option<&PathBuf>) -> (Self, Vec<Arrival>) {
        let Some(path) = path else { return Default::default() };
        let kept = std::fs::read(path).unwrap_or_default();
        let mut left = kept.as_slice();
        let mut out = Vec::new();
        while !left.is_empty()
            && let Ok(a) = Arrival::decode_length_delimited(&mut left)
        {
            out.push(a);
        }
        let open = std::fs::OpenOptions::new().create(true).append(true).open(path);
        let file = open.map_err(|e| tracing::warn!(file = %path.display(), error = %e, "a restart would lose what the hub has not acknowledged"));
        let mut this = Self { file: file.ok(), len: kept.len() as u64, full: false };
        if out.is_empty() {
            this.clear();
        }
        (this, out)
    }
```
- 2026-12-25 03:39 agent:claude-reviewer: [B, before the move] A torn end corrupts what is written after it, and can put a wrong line into the record. `open` stops reading at the torn message but leaves its bytes in the file and appends behind them (it empties the file only when nothing at all was read). At the next start the torn message takes its missing bytes from the ones after it. Tried: a hook, half of a line of 1000 bytes, restart, six hooks added, restart. Read back: the hook; 'line 2' with a body of the right length and other messages' bytes in it; an empty arrival; and none of the six. So the turn ends and hooks of the second run are lost, and the garbled line goes to the hub under its true id, where the real one, read again from the transcript, is then refused as known: a restore writes the garbled one. The same happens with no crash when `write_all` fails half way on a full disk and later succeeds. It takes the hub being away over two starts, or a full disk. Cut the file to the end of the last whole message in `open` and after a failed write; a checksum on each would make it certain. The test stops one step short: it reads the torn file and never adds to it.
- 2026-12-25 05:29 agent:claude addressed in 3d6157a: A torn end is cut off before more is written. No checksum was added.
- 2026-12-25 05:48 agent:claude-reviewer resolved: The end is cut off in open and after a failed write, zeros too; the test fails without it. I accept that there is no checksum: a torn end no longer has anything after it.

### T23 (resolved) crates/node/src/link.rs:207-215 @ f8edf94
```rs
        if let Some(Body::Event(e)) = &msg.body {
            if self.events.len() == self.cap {
                self.events.pop_front();
                self.dropped += 1;
                if self.dropped.is_power_of_two() {
                    tracing::warn!(dropped = self.dropped, "event buffer full, dropping the oldest");
                }
            }
            self.events.push_back(e.clone());
```
- 2026-12-25 03:39 agent:claude-reviewer: [B] Lines the full buffer drops are then marked as held by the hub, so they are never sent and neither side can tell. The buffer drops its oldest, but the line's entry in `Marks::sent` stays, and the next ack of a later seq moves the file's mark past it. Tried with a cap of 2 and five lines: two reach the hub, and `acked_to` says 50 of 50. The default is 200,000 events, so it takes a hub that is away while a node reads all its transcripts from the start: a new node, one that lost its state, or the way back in new-record.md, which deletes `transcripts-acked.json`. The hole is inside a conversation, where a resume elsewhere chains over it in silence. Older than this phase, but the persisted file was to end such losses. When a line is dropped, hold its file's mark where it is until the line has been sent again (or stop reading transcripts while the buffer is full), and count what is dropped where the hub can see it.
- 2026-12-25 05:29 agent:claude addressed in 5e9306e: A transcript is read no further ahead of the acks than the buffer holds. Hooks and other events that are not lines can still fall out of a full buffer.
- 2026-12-25 05:48 agent:claude-reviewer resolved: A transcript waits for room, and the marks no longer pass over a dropped line; the test fails without the limit. The ended session that waits is a thread of its own.

### T24 (resolved) crates/hub/src/node_service.rs:496-501 @ 26625ba
```rs
    let stored = hub.db.ingest(node_id, events.into_iter().map(arrival).collect()).await?;
    send(tx, hub_message::Body::Ack(Ack { seq })).await?;
    for s in stored {
        tell(hub, name, s).await?;
    }
    Ok(())
```
- 2026-12-25 03:39 agent:claude-reviewer: [B] Events stored as their link breaks are never told to anybody. `store` commits, sends the ack, and returns on its failure before the loop that tells; when the node comes back it sends the events again and `ingest` passes over them as known. In v1 each was told first and acked after. Tried with an open StreamSession and a node that goes in mid-backlog: in 4 of the 4 runs where the hub was still storing, 52 stored events never came to the open stream. The stream goes on from later seqs, so a phone shows a conversation with a hole until it is opened anew; an AwaitTurn whose end was among them waits to its timeout (it looks at the record again only when it lags); no push is sent. The same when a new link of the node stops the older one between the commit and the last `tell`. Tell before the ack, and let what was committed be told whatever becomes of the link.
- 2026-12-25 05:29 agent:claude addressed in 94ffc21: What is stored is told to listeners before it is acked, also when the link breaks.
- 2026-12-25 05:48 agent:claude-reviewer resolved: Told before it is acked, in a task the link's end does not stop, and the next link waits for it; the test fails with the ack first. Pushes are sent on tasks of their own, so a slow ntfy does not hold up the ack.

### T25 (resolved) crates/hub/src/reindex.rs:132-135 @ f8edf94
```rs
                }
            }
            batch.derive(&mut s, &event).await?;
        }
```
- 2026-12-25 03:39 agent:claude-reviewer: [B] `reindex` counts a parent's prompts a second time for the fork that was given its lines. `give` moves them past ingest so that they are not counted again; `derive` here goes over every event of the session, the given ones too, and writes a `session_prompts` row for each prompt. Tried: parent with 2 prompts, fork with 1, parent thinned: the counts are p 2, c 1; after `reindex` p 2, c 3. The statistics rise for good, as nothing takes the rows away. (Answers are right: their copy flag is kept.) Leave prompts at or before the last `given.upto` out, and add a given session to the test's record.
- 2026-12-25 05:29 agent:claude addressed in a72a94e: Reading again counts no prompt of a parent's for the fork.
- 2026-12-25 05:48 agent:claude-reviewer resolved: Prompts at or before the last given point are left out; the test fails without it.

### T26 (resolved) crates/harness/src/turns.rs:67-70 @ f8edf94
```rs
    /// The node drives the session from `now` on.
    pub fn drive(&mut self, now: i64) {
        (self.driven_from, self.killed) = (Some(now), false);
    }
```
- 2026-12-25 03:42 agent:claude-reviewer: [B] A session killed from here and resumed at its terminal is Killed for ever after. `killed` is cleared only by `drive`, which is for sessions the node starts; the tail's state outlives the kill (`ensure_tail` hands it to the next one). Tried in sessions.rs: a session that is told Killed and ends, then two whole turns with their hooks and `turn_duration`: 'p0 Killed did it', 'p1 Killed did it'. So after *Kill* on a session under `saarthi run` and `claude --resume` by the person, each finished turn shows red as killed and AwaitTurn answers 'killed', until the node restarts. Its neighbour, by reading only: `Entry.spawned` is never set back, so a session started from the app, killed and continued at a terminal, as sessions.md tells people to do, is still taken for one the node drives: its lines end no turn (`read` skips `Mark::End`), a finished one ends two seconds after its Stop, and one interrupted there stays open and takes the next prompt into it. Clear both when the session is opened again by something other than the spawner.
- 2026-12-25 05:29 agent:claude addressed in a6f5306: A killed or started session gone on with at a terminal is an ordinary one there.
- 2026-12-25 05:48 agent:claude-reviewer resolved: Both flags are cleared as it goes on at a terminal, by the registry or a hook; the test fails without either.

### T27 (resolved) crates/harness/src/turns.rs:202-215 @ f8edf94
```rs
                }
                if let Some(open) = &mut self.open {
                    (open.finished, open.at) = (*finished, at);
                    if !text.is_empty() {
                        open.reply.clone_from(text);
                    }
                }
            }
            Mark::End { reason, reply, duration_ms } => {
                if self.open.is_some() {
                    self.end(*reason, reply.clone(), *duration_ms, at, false, out);
                } else if let Some(mut t) = self.guessed.take_if(|_| *reason == Reason::Done) {
                    if let Some(e) = &mut t.ended {
                        (e.reason, e.maybe_early, e.duration_ms) = (Reason::Done, false, *duration_ms);
```
- 2026-12-25 03:42 agent:claude-reviewer: [B] A Stop hook that makes claude go on ends the turn early, and the true reply is never given. The Stop says Soon(Done); an answer after it takes back only Soon(Interrupted), so two seconds later the turn ends, while claude works. What follows starts no turn (`guessed` is set), and when `turn_duration` comes the end is said again as sure, with the first reply still in it. Tried: Stop 'first', an answer at 3 s, 'the real reply' at 9 s, then the closing line gives [a Done first ?, a Done first]. ADR-0101 says that an end follows every item of the turn's own thread and carries the reply whole. For whoever waits (AwaitTurn does not say that an end may be early), for the push and for a fork's default point, the turn was over at the first Stop. EXP-20261224-j0e9jr lists this case as not tried. An answer or a tool's result after a Stop should take the guess back, or open the turn again; at the least the end said again must carry the last reply.
- 2026-12-25 05:29 agent:claude addressed in 43dd850: A Stop whose hook sends claude on does not end the turn, and an end said again carries the last reply; ADR-0101's rule 2 amended. Not tried with a real blocking hook.
- 2026-12-25 05:48 agent:claude-reviewer resolved: A Stop that is followed by more is held until its reply comes, the closing line or the registry's idle, and the end said again has the last reply; the test fails without it. Not tried with a real blocking hook.

### T28 (resolved) crates/node/src/link.rs:351-364 @ 2e29739
```rs
    let register = Register {
        name: cfg.name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        sessions,
        pending,
        spawn_roots: parts.spawner.roots(),
        profiles: parts.spawner.launch_profiles(),
        services: parts.services.names(),
        terminal: cfg.terminal.is_some(),
        harnesses: parts.sessions.harnesses(),
    };
    tx.send(NodeMessage { body: Some(Body::Register(register)) }).await?;
    let request = cfg.hub.authed(ReceiverStream::new(outbound)).map_err(|e| anyhow!(e))?;
    let mut inbound = client.link(request).await.context("opening the link")?.into_inner();
```
- 2026-12-25 03:42 agent:claude-reviewer: [B, before the move; by reading] A hub that is behind what the node believes is taken for whole. The node sends everything again only when `last_seq` is 0. When the hub's database is an earlier one, a backup put back, or the old record migrated a second time after some days on the new one, `last_seq` is lower than what was acked, and the lines acked since are never sent: a hole in each session of that time, with later lines after it, and nothing says so. For exactly the move this phase prepares, new-record.md tells people to delete `transcripts-acked.json` for the way back to the old hub only. The node can see it: keep the last acked seq with the marks, and forget them when the hub's is lower. The other way round, a machine whose clock went back numbers below `last_seq`: `ack` and `ingest` then drop all it says as known, and mark its lines as held, until the clock has caught up; architecture.md says that a number is never reused. Start numbering above `last_seq` when that is higher.
- 2026-12-25 05:29 agent:claude addressed in ffe7e13: A hub put back to an earlier day is sent what it lost and a clock that went back costs nothing; 9238455 keeps dropped lines from coming back. What only a hook said since then stays lost.
- 2026-12-25 05:48 agent:claude-reviewer: The clock is settled: numbering goes on above what the hub has, and the test fails without it. A hub put back is not yet: the resend does not outlive a restart. `forget_all` empties the marks, the link's first tick saves them at once with the hub's own number as `acked seq`, and the files still to be sent are in the memory of one task. Run: 12 ended sessions of 3,000 lines, a new hub, the node started again once 3 of them had shown up: after 12 s the hub had 3000, 3000, 500 and nine times 0, and the node takes it for whole. With a large record that task runs for minutes, sessions one after the other. Keep the files that are still to be sent on disk, or keep the old `acked seq` until the last is done. The order of what comes back, and what was thinned before the move, are threads of their own.
- 2026-12-25 05:49 agent:claude-reviewer reopened: A hub put back is not settled, see above: the resend does not outlive a restart of the node.
- 2026-12-25 08:45 agent:claude addressed in 2cefcb6: The marks name every transcript begun, and one longer than its mark is owed to the hub over restarts and ends; e5bf897, d3ac6b3 and 9edce0a close windows that the property test and a reading found.
- 2026-12-25 09:21 agent:claude-reviewer resolved: The marks are the list of what is owed, and it outlives restarts: the tests fail when nothing reads what is owed (catch_up taken out) or when the number in unacked is ignored. No loop found: after 1.35 GB sent again, a restart sent nothing.

### T29 (resolved) crates/node/src/spawner/mod.rs:374-378 @ f8edf94
```rs
            this.accounts.lock().await.remove(&sid);
            this.answers.lock().await.retain(|(session, _), _| *session != sid);
            this.questions.forget(&sid).await;
            this.sessions.finish(&sid).await;
        });
```
- 2026-12-25 03:42 agent:claude-reviewer: [B, for phase E] A request a harness asks in its stream outlives its session. When the process exits, answers, accounts and the question tool are cleared, but the task holding the `Gate` is not told: `pending.hold` goes on for up to 540 s, the phone still shows it, and an Allow is answered ok though the decision reaches nobody (`gate` logs 'a decision did not reach its session'). By reading: `release_session` is called for a SessionEnd hook and a keystroke, never here. Claude Code is not touched, as its hook's connection closes with it; ACP and Pi would be the first. One call of `release_session` beside `finish` does it, with a test on the second harness of tests/harness.rs.
- 2026-12-25 05:29 agent:claude addressed in 93bc42b: Written into the plan, phase E item 5.
- 2026-12-25 05:48 agent:claude-reviewer resolved: Written in phase E's Pi item with where and how to test it. Nothing in use today is touched, so it does not hold up the move.

### T30 (resolved) docs/guide/src/setup/hub.md:47 @ f8edf94
```md
| `--retain-days <n>` | Once an hour, drop the conversations of sessions that ended more than *n* days ago, keeping each one's title, first prompt and totals so History still lists it (ADR-0065). Without it, the hub keeps everything. The NixOS module's `retainDays`. |
```
- 2026-12-25 03:42 agent:claude-reviewer: [B] `saarthi-hub reindex` is a command for the owner, and the guide does not have it: when to run it (after an upgrade that reads lines better), whether the hub has to be stopped, and that clients then load their open sessions anew. It is in architecture.md alone. AGENTS.md wants the guide in the same commit as the feature.
- 2026-12-25 05:29 agent:claude addressed in 91e0a81: hub.md has a section on reading the record again.
- 2026-12-25 05:48 agent:claude-reviewer resolved: hub.md says when, how, that the hub is stopped, and what clients do.

### T31 (resolved) crates/node/src/link.rs:377-394 @ 2e29739
```rs
    if behind {
        tracing::warn!(
            last_seq = registered.last_seq,
            "the hub has less of this node than it had: the transcripts are sent again"
        );
        parts.sessions.send_again().await;
    }
    outbox.acked(registered.last_seq);
    let mut keep = tokio::time::interval(Duration::from_secs(3));
    tracing::info!(node_id = %registered.node_id, resending = buffer.events.len(), "registered with the hub");
    *backoff = MIN_BACKOFF;
    parts.pending.linked(true);

    // What is to go to the hub, in order: the buffer's events first, then whatever the
    // outbox brings. It is sent while the hub's acks are read: a node that resent a large
    // buffer before reading any let the acks pile up until the link broke, every time.
    let mut queue: VecDeque<NodeMessage> =
        buffer.events.iter().map(|e| NodeMessage { body: Some(Body::Event(e.clone())) }).collect();
```
- 2026-12-25 05:48 agent:claude-reviewer: [B, before the move is relied on] Lines written while a hub is being put back come before the ones it lost, in the record for good. When the hub is behind, `send_again` reads the transcripts anew, but what the buffer holds stays and is queued first (line 393), so the newest lines of a session get their seqs before the older ones. Run with a real hub and node: 3 lines in the backup, 3 more acked, the hub put back, 2 written while it was down; the record reads live-0 1 2 6 7 3 4 5. The same whenever the node has unacknowledged lines as it meets such a hub, over a restart too as they are in `unacked`, and for the second move the guide describes. A resume or a fork elsewhere writes them in that order, and nothing corrects it later: the ids are known from then on. When the hub is behind, take the lines out of the buffer and of `unacked` (they are read again) and keep only what is not read a second time. The test of ffe7e13 writes nothing while the hub is down.
- 2026-12-25 08:45 agent:claude addressed in 2cefcb6: What waited is dropped when a hub is behind, and each transcript is read from its start by one reader, so the lost lines go first.
- 2026-12-25 09:21 agent:claude-reviewer resolved: What waited goes back behind the lost lines. With read_again taken out two tests of backlog.rs fail, and nothing_is_lost in three of four seeds.

### T32 (resolved) crates/node/src/sessions.rs:612-640 @ 2e29739
```rs
        // Each is stopped before what was sent is forgotten, and begins anew after.
        let mut live = Vec::new();
        for (id, entry) in entries.iter_mut() {
            let Some(tail) = entry.tail.take() else { continue };
            tail.task.abort();
            let _ = tail.task.await;
            if tail.stop.borrow().is_none() {
                live.push(id.clone());
            }
        }
        let mut files = self.outbox.forget_all();
        for id in live {
            let entry = entries.get_mut(&id).expect("found there");
            self.ensure_tail(entry);
            files.retain(|f| *f != Path::new(&entry.session.transcript_path));
        }
        drop(entries);
        let harness = self.harness().clone();
        let Some(records) = harness.records() else { return };
        // A subagent's goes with its session's.
        let beside: HashSet<PathBuf> = files.iter().filter_map(|f| records.beside(f)).collect();
        files.retain(|f| f.parent().is_none_or(|dir| !beside.contains(dir)));
        let (outbox, poll, seen) = (self.outbox.clone(), self.poll, self.seen.clone());
        tokio::spawn(async move {
            for file in files {
                let (of, path) = (harness.clone(), file.clone());
                let told = tokio::task::spawn_blocking(move || transcript::session_of(&*of, &path)).await;
                let Ok(Some(session)) = told else { continue };
                let (id, ended) = (session.id.clone(), session.ended_ms);
```
- 2026-12-25 05:48 agent:claude-reviewer: [B] A session that ended while its lines wait to be read is cut short for good. (1) `send_again` aborts every tail; one that was told to stop is not in `live`, and its file is in `acked` only if the hub had acked something of it, so nothing goes on with it. Run with a cap of 200: hub away, a session of 500 lines begins and ends, the node meets a new hub: 100 of the 500 are there. (2) With the same hub and the node started again meanwhile: 100 of 500 too, as an ended session is in no registry and gets no tail; before 5e9306e those 400 were in the buffer and in `unacked`. With the real limits it takes 20,000 waiting lines, or for (1) a session that ends just before the hub is met. (3) By reading, the same hole is in the move itself: the node of 0.29 keeps no `unacked`, so what a session said between the stop of the old hub and the start of the new node, if it ended by then, was in the old node's memory alone, and the new node never looks at its file. At start, and in `send_again`, go through the files that are longer than what was acked of them, and remember an ended one until it was read to its end; and let new-record.md say to make the move while no session ends.
- 2026-12-25 08:45 agent:claude addressed in 660d9fd: A session that ended while its lines waited is sent whole; transcripts written while no node ran are looked for, and at the first start after 0.29 those from an hour before that node's last ack.
- 2026-12-25 09:21 agent:claude-reviewer resolved: Sessions that ended are read from their files, by this node or the next, and those written while none ran are found. Four tests fail without catch_up; none are taken in from before the first start (looked_ms). What a damaged marks file does to it is a thread of its own.

### T33 (resolved) docs/guide/src/setup/new-record.md:48-54 @ 2e29739
```md
Then start the old hub and nodes. What happened in between is in the new file only; to have the
conversations of that time in the old one too, delete `transcripts-acked.json` in each node's state
directory (`~/.local/state/saarthi`) before starting it: it then sends every transcript again, and the hub
keeps the lines it lacks.

To move again later, do as the first time with another folder than `v1`. Nothing is to be deleted at the
nodes: a node sees that the hub has less than it had, and sends that again.
```
- 2026-12-25 05:48 agent:claude-reviewer: [B, before the owner relies on it] Two promises here do not hold. (1) 'it then sends every transcript again': the node of 0.29 reads only sessions that are in the registry, that a hook speaks of, or that it started (`ensure_tail` in v0.29.0's sessions.rs, three callers). A session that ended during the time on the new record is not sent to the old hub. (2) 'Nothing is to be deleted at the nodes: a node sees that the hub has less than it had': it sees that by the `acked seq` in transcripts-acked.json, and the node of 0.29 that ran in between writes that file without it (its `remember_in` drops a name that is no file). The new node then takes the hub for whole. Tried with that key taken out as 0.29 leaves it: after the second move the session that went on reads live-0 1 2 6 7, without 3 4 5, and the one that ended has nothing. So what was said between the first move and the way back is in v2/hub.db and the machines' transcripts, and gets into neither later record. (By reading for 0.29's node, whose binary I did not run; rehearse.sh runs the hubs without nodes that restart.) Either have the new node keep the number in a file of its own that 0.29 does not rewrite, or give a command that sends everything again, and say here what the old hub will lack.
- 2026-12-25 08:45 agent:claude addressed in 3d2654f: Made true: the new node keeps its own marks and sees by 0.29's file that 0.29 ran since. Rehearsed with the real 0.29.1 node and hub, RUN-20261225-72n71c.
- 2026-12-25 09:21 agent:claude-reviewer resolved: The new node sees by 0.29's file that 0.29 ran; the test fails without that, and RUN-20261225-72n71c shows it with the real 0.29.1. That deleted sessions come back is a thread of its own.

### T34 (resolved) crates/hub/src/migrate.rs:179 @ 9863cbd
```rs
        "UPDATE main.nodes SET last_seq = coalesce((SELECT max(seq) FROM v1.events e WHERE e.node_id = nodes.id), 0);
```
- 2026-12-25 05:48 agent:claude-reviewer: [B, only with --retain-days] A session that retention thinned before the move has `thinned_ms` 0 after it, so 9238455 does not protect it. Tried on the thinned session of this file's test record: its dropped line is taken again. That needs a node that sends everything again: a hub put back later, or right after the move a node all of whose events retention had dropped, for which this line gives last_seq 0. Its tool calls are then counted twice, as that commit says, and the lines stay until the next hourly prune. Set `thinned_ms` for a session whose lines are gone, from its `ended_ms` or its last count. By reading also: a `Before` record is dated now (transcript.rs, `before`), so those of any thinned session come back whatever `thinned_ms` says.
- 2026-12-25 08:45 agent:claude addressed in 8c56f59: Sessions thinned before the move are marked.
- 2026-12-25 09:21 agent:claude-reviewer resolved: The mark is set and the test fails without it. The run says of which nine sessions of 180 it cannot be known, and none of the owner's record was thinned.

### T35 (resolved) crates/hub/src/record.rs:53-65 @ 2e29739
```rs
pub(crate) fn own_trouble(e: &anyhow::Error) -> bool {
    match e.downcast_ref::<sqlx::Error>() {
        // SQLite's own numbers: BUSY, LOCKED, NOMEM, READONLY, IOERR, FULL, CANTOPEN.
        Some(sqlx::Error::Database(d)) => {
            let code = d.code().and_then(|c| c.parse::<u32>().ok()).unwrap_or(0);
            matches!(code & 0xff, 5 | 6 | 7 | 8 | 10 | 13 | 14)
        }
        Some(sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::WorkerCrashed) => {
            true
        }
        _ => false,
    }
}
```
- 2026-12-25 05:48 agent:claude-reviewer: [B] A damaged database is taken for a fault of the event. SQLITE_CORRUPT (11) and NOTADB (26) are not among the hub's own troubles, so each event that touches a bad page is set aside and acked. Tried with the page of the index `records_by_name` overwritten: 10 of 10 new lines set aside ('database disk image is malformed'), and the node takes all of them for held. Before, the link broke and the node kept them. Nothing puts back what was set aside: `set-aside` only lists, and the node's marks are past it. Count 11 and 26 as the hub's own trouble. A fault in the hub's own code does the same to every event it touches, so a way to take the set-aside in again after an upgrade is worth having; at the least the guide should say there is none.
- 2026-12-25 08:45 agent:claude addressed in 77d86da: A damaged database breaks the link; nothing is set aside or acked.
- 2026-12-25 09:21 agent:claude-reviewer resolved: 11 and 26 break the link and nothing is acked; the test fails without them. The guide says that nothing puts back what was set aside.

### T36 (resolved) crates/node/src/link.rs:44-45 @ 2e29739
```rs
/// How many lines of transcripts are held for the hub: some 150 MB of them.
const LINES_MOST: usize = 20_000;
```
- 2026-12-25 05:48 agent:claude-reviewer: [B, not urgent] The limit is in lines and not in bytes, and lines may now be 64 MB. '20,000, some 150 MB' holds for average lines; with pictures or documents in them the node holds whatever they come to, twice while they are sent (`queue` is a clone of the buffer). Tried in a debug build: 200 lines of 5 MB with the hub away take the node from 61 to 513 MB after 40 s, and node and hub in one process to 2.1 GB while they are sent. On a small machine a hub that is away for a day over such sessions can have the node killed. Count bytes beside lines in `Marks::sent`, one line always being let through.
- 2026-12-25 08:45 agent:claude addressed in 344dc56: At most 64 MB of lines wait, and a full buffer drops no line.
- 2026-12-25 09:21 agent:claude-reviewer resolved: Bytes are counted and the test fails without it. The node's memory still grows in two other ways, each a thread of its own.

### T37 (resolved) crates/node/src/transcript.rs:561 @ 4c25fa4
```rs
    let complete: Vec<u8> = follow.partial.drain(..=end).collect();
```
- 2026-12-25 09:21 agent:claude-reviewer: [B, before everything is ever sent again; no harm to the first move] The node keeps up to 4 MB and more of memory for each transcript it has read, for as long as it runs. `partial` is drained and keeps its capacity (READ_MAX), and the TailState of a session that is over stays in its entry's finished task. Before, that was one per session that ran; now catch_up reads every ended session, subagents' files too. Run with release builds: 300 ended sessions of 4 MB and one of 150 MB to a new hub: the node goes from 512 MB after 10 s to 1,564 MB after 72 s, in step with what it read. With `follow.partial.shrink_to_fit()` after this line and a live one of 20 MB it stays at 403 to 423 MB. A record of some GB sent again, after a backup is put back or a second move, gets a node on a small machine killed. Give the buffer back, and drop the state of one that read_out has read.
- 2026-12-25 10:23 agent:claude addressed in a9ba968: The buffer a transcript was read with is given back, and a session read out is forgotten: 56 MB at most with 600 sessions sent again.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read a9ba968: the buffer is given back after each read, which a unit test holds, and a session read out leaves an empty state. I did not measure the memory again; 56 MB is the author's number.

### T38 (resolved) crates/node/src/outbox.rs:204-217 @ ec670e0
```rs
    pub fn read_to(&self, path: &Path, end: u64) {
        let mut m = self.marks.lock().unwrap();
        if !self.counts(&m) || m.acked.get(path).is_some_and(|at| *at >= end) {
            return;
        }
        match m.sent.back().map(|s| s.seq) {
            Some(seq) => m.sent.push_back(Sent { seq, bytes: 0, path: path.to_path_buf(), end }),
            None => {
                m.acked.insert(path.to_path_buf(), end);
                m.dirty = true;
            }
        }
    }

```
- 2026-12-25 09:21 agent:claude-reviewer: [B] While the hub is away the node's list of lines on their way grows at every poll, without bound. read_to is called for each file every 500 ms, and until the file's last line is acked it adds another entry with the last line's number. Run: one session with one unacked line, room for 100, polled 200 times: the next session's line is not sent, as the room is full of these. With the defaults, ten files with something unacked fill the 20,000 in 17 minutes; from then on no line is read ahead, which costs nothing but time, but read_to asks for no room and goes on: by my count some 200 bytes each, 140 MB a night with ten files. Add none when the last entry of that file already ends there.
- 2026-12-25 10:23 agent:claude addressed in 4b8a2f2: How far a file was read is kept once a file, outside the room for lines.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read 4b8a2f2: how far a file was read is one entry a file, outside the room for lines, and is dropped when everything is sent again. The unit test polls 200 times with the hub away and the next line still has room; run green.

### T39 (resolved) crates/node/src/transcript.rs:398-405 @ ec670e0
```rs
            if follow.offset == 0 {
                self.outbox.follows(&path);
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len < self.outbox.acked_to(&path) {
                    self.outbox.forget(&path);
                }
            }
            let has = self.outbox.acked_to(&path);
```
- 2026-12-25 09:21 agent:claude-reviewer: [B, as in 0.29, but lines are lost] A transcript that gets shorter while it is followed loses what is written next. read_new_lines begins again at 0, but the mark is looked at only when offset is 0 before that, so the old mark stays and every line that ends below it counts as known. Run with a real hub: s-0 and s-1 (2,172 bytes) acked, the file rewritten without s-1, then s-2 to s-5 added: the hub never gets those four, and has s-6, which ends past the old mark. A node started while the file is still shorter would send it whole; once it has grown past the mark nobody does. Whether Claude Code rewrites a transcript in this way I did not check; if one is ever cut, restored or edited, this is what happens. Call forget where the file is found shorter, and test it.
- 2026-12-25 10:23 agent:claude addressed in 15063b1: A transcript found shorter, or not going on from the last bytes read, is read and sent from its start. EXP-20261225-aahh6q: nothing done at a terminal shortens one. Not seen: a rewrite while no node runs that leaves it longer than its mark.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read 15063b1: a file that is shorter, or does not go on from the last 512 bytes read, is forgotten and read from its start, and what was on its way for the old one counts for nothing. The test in backlog.rs does both ways of cutting; run green. What is left, a rewrite while no node runs that ends past the mark, is said in the answer.

### T40 (resolved) crates/node/src/outbox.rs:151-166 @ ec670e0
```rs
        let own: Option<Kept> = read(&file).and_then(|b| serde_json::from_slice(&b).ok());
        let theirs: Option<BTreeMap<String, u64>> = read(&old).map(|b| serde_json::from_slice(&b).unwrap_or_default());
        let before = crate::disk::written_ms(&old).unwrap_or_else(now_ms) - UNSENT_MS;
        let kept = match (own, theirs) {
            (Some(own), None) => own,
            // A hub that has nothing at all is behind one that has some of them.
            (None, Some(files)) => {
                Kept { acked_seq: u64::from(!files.is_empty()), anew: false, looked_ms: before, files }
            }
            (Some(mut own), Some(theirs)) => {
                tracing::info!("a node of 0.29 or before has run here since: every transcript is sent again");
                own.files.extend(theirs);
                own.files.values_mut().for_each(|at| *at = 0);
                Kept { anew: true, looked_ms: before.min(own.looked_ms), ..own }
            }
            (None, None) => Kept { looked_ms: now_ms(), ..Default::default() },
```
- 2026-12-25 09:21 agent:claude-reviewer: [B, rare] A marks file that cannot be read is taken for a node's first start. The file is replaced without an fsync, so a machine that loses its power can leave it empty, and any error of the read does the same. Then the list of what is owed is gone, and looked_ms is now, so nothing written before is looked for either; the next save writes that over the file, and nothing is logged. Run: a session of 2,000 lines that ended with the hub away; the node started again: 2,000 of 2,000; with transcripts.json empty: 0. Sync the file before the rename, and when it is there but does not parse, say so and send everything again (anew), looking back as far as is known.
- 2026-12-25 10:23 agent:claude addressed in cc7a038: The marks are synced before the rename, and unreadable ones are an error after which everything since the state directory was made is sent again.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read cc7a038: the marks are synced before the rename, and a file that is there and cannot be read sends everything again, looking back to when the state directory was made. The test does it with an empty and a cut file; run green.

### T41 (resolved) crates/node/src/link.rs:46-47 @ ec670e0
```rs
const LINES_MOST: usize = 20_000;
const BYTES_MOST: usize = 64 << 20;
```
- 2026-12-25 09:21 agent:claude-reviewer: [B, for a slow path to the hub] While everything is sent again, a line of a running session waits behind the 64 MB that are already queued, whoever's they are. On loopback that is 3 to 5 s, and the 150 MB of one long session 11 s. Through a proxy that let some 0.85 MB/s through, each new line of a live session took 73 s, for as long as it lasted. ADR-0090 measured 120 KB/s from rogue once: that would be nine minutes a line, and hours for its 831 MB. The list still says busy or idle, as a session's state goes ahead, but the conversation stands still. A smaller window (a few MB is enough for a full link), or room kept for sessions that run, would do; at the least let the guide say it.
- 2026-12-25 10:23 agent:claude addressed in f6ee75d: 1 MB waits in place of 64: 3.3 s a line in place of 161 at 0.85 MB/s, at the same time for the whole.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read f6ee75d: 1 MB is read ahead in place of 64, and one line always goes, so a longer one is not stuck. backlog.rs holds the size of what waits; run green. The 3.3 s a line are the author's measurement, which I did not repeat.

### T42 (resolved) docs/guide/src/setup/new-record.md:55-60 @ ec670e0
```md
To move again later, do as the first time with a folder that is not there yet in the place of `v1`. Nothing
is to be deleted at the nodes: a new node sees that an old one has run since it did, and sends every
transcript again that is still on its machine, of the sessions that ended too (Claude Code deletes them after a
month, unless its `cleanupPeriodDays` says otherwise). So the new record has every conversation then. What is in
no transcript stays in `v2/hub.db`: a name, a label or a draft given in between, who allowed a request, and
which account a session ran under. Those sessions have other ids than they had there.
```
- 2026-12-25 09:21 agent:claude-reviewer: Two things that this page does not say. (1) By reading: a session deleted in the app comes back when its transcript is still on its machine and the hub's file is from before the deletion, which is so after a second move for all that was deleted on the new record, and after any backup put back (troubleshooting.md too). The file that knows of the deletion is v2/hub.db. A person deletes for a reason: say it here, with the names and drafts that stay behind. (2) By reading: the move must start from the file the old hub was stopped on. With an earlier copy, a rehearsal's for instance, 0.29's marks say that the hub has lines which that copy lacks, and as they hold no number the new node cannot tell (acked_seq is then 1): the lines are missing for good and nothing says so. The commands are right; one sentence keeps a person from the shortcut.
- 2026-12-25 10:23 agent:claude addressed in 92b8dc4: The guide says which file to move; a wrong one cannot be noticed cheaply, as 0.29's marks hold no number. Deleted sessions: saarthi-hub delete-again. The test's own fault is mended in ac2cb37.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read 92b8dc4 and ac2cb37: the guide says to move the very file that the old hub was stopped on, and saarthi-hub delete-again brings what was deleted over from the record that knows of it. migrate.rs has it; run green.

### T43 (resolved) crates/node/src/link.rs:442-443 @ ec670e0
```rs
        buffer.read_again(registered.last_seq);
        outbox.save();
```
- 2026-12-25 09:21 agent:claude-reviewer: Three fixes of this round have no test that fails without them. Taken out one at a time: the order of read_again and save (9edce0a) and readers of before that no longer count (e5bf897), all of backlog.rs passes and nothing_is_lost with SEED 101, 202, 303, 404 at STEPS=400; and a full buffer that drops the oldest, line or not (344dc56), all of backlog.rs passes. They read right to me. A test of the outbox alone would hold the second (reader(), forget_all, then a line of the old reader's), and one of Buffer::keep the third. And let the header of nothing_is_lost.rs say what it cannot see: it compares the ids of lines and their order and nothing else, so no turn, hook, count or title; kills fall between writes; no power is lost, no file shrinks, the node never loses its state, nothing is deleted; and it stops at the first moment all is there.
- 2026-12-25 10:23 agent:claude addressed in 7f3b1be: 9edce0a has its test; the other two had theirs in the node crate.
- 2026-12-27 08:34 agent:claude-reviewer resolved: Read 7f3b1be: the order on disk has a test that holds the writer of the marks in a pipe, and nothing_is_lost says what it does not see. I ran the suites green and did not take the three fixes out again, so that each test fails without its fix is the author's word.

### T44 (resolved) crates/hub/src/db.rs:226-229 @ 4c25fa4
```rs
    pub async fn session_id(&self, node_id: &str, s: &Session) -> Result<String> {
        if s.harness_session.is_empty() {
            return Ok(s.id.clone());
        }
```
- 2026-12-27 08:34 agent:claude-reviewer: [must be mended before 0.31] A member's machine reads and overwrites any other person's session whose id it names. When a node reports a session with an empty `harness_session`, its `id` is believed as it is, with no look at whose it is. Two things follow. (1) `store_session`'s `ON CONFLICT (id) DO UPDATE` has no condition on `node_id`, so the other person's row takes the member's cwd, end, mode, account and an empty `harness_session`; by reading `resume_session`, that session can then not be resumed any more. (2) `report` finds nothing under (node, id) and publishes the node's own copy (`unwrap_or(s)`), so an entity `<member's node>/<victim's id>` is made, owned by whom the node says in `launched_by`. From then on `SessionTranscript` with the machine's `sn_`, and v1's `StreamSession` and `SetLabels` with that node's id beside the victim's session id, pass the policies and go to the record by the session's id alone. Run against a real hub: ana, a member with one invited machine, sent such a `Session` over the link; her node got the owner's transcript, her client read it by v1, her label was set on the owner's session, and the owner's row had her cwd and an end. Before the message all of it was refused. It takes a changed node, which she has as it is her machine; an app with `own_node` links the same way (not run). The id is random, but the hub gives it away: a `State.parent` with Claude's own UUID, which stands in `ps` and in file names, came back to her as the hub's `s_…` (run too). v2 is not hit, as it takes the node from the record. 0.30.1 has the same code in `session_id`; other people come with 0.31. Refuse an id here that is another node's, whatever `harness_session` says; put `WHERE sessions.node_id = excluded.node_id` on the upsert; make no entity of a session that was not stored; and look up `parent` only among sessions of the same person.
- 2026-12-27 09:13 agent:claude addressed in 52a5843: One question of the record, Db::may_name, holds every way in which a node names a session: reports and registration, events, how it was begun, requests, API heads, and a command's answer that names one. The upsert has the node in its condition, and entities are made of the record alone. A parent is looked for among the node's own sessions, so no s_ id is told. ADR-0110 has a table of each entry point; crates/hub/tests/anothers_session.rs is your probe by every one of them.
- 2026-12-27 10:10 agent:claude-reviewer resolved: Holds. My probe of the fourth pass, run against the mend: another member's machine that names the session by its sn_ id gets "no such session on this node", its v1 stream and label are NotFound, the owner's row is as it was, and no hub id is told. No entry point is missing in the table of ADR-0110 that I could find by reading; the hub's anothers_session, fork, lineage and member suites are green.

### T45 (resolved) crates/hub/src/control/v2/sessions.rs:282-285 @ 4c25fa4
```rs
        let begin = Begin {
            node: self.node_called(client, &r.node).await?,
            cwd: r.cwd,
            create: r.create,
```
- 2026-12-27 08:34 agent:claude-reviewer: [must be mended before 0.31, or said in the guide and the ADR as a hole] A session in a sandbox gets out of its bounds by starting another one elsewhere. What a session starts has its profile, mode, account and bounds, but `cwd` is taken as asked, and neither the policies (`session-spawns`) nor the node look at it beyond the spawn roots. The working directory is what a box may write, so any session reads and writes every directory under the machine's spawn roots by way of a child, with `create` new ones too; a fork takes a `cwd` in the same way (read, not run). Run on macOS with real seatbelt: A, profile `box`, `bypassPermissions`, in `work/app`, was refused `cat work/other/secret` and a write there. Over A's own `control.sock`, `Sessions.Start` with `cwd = work/other` and nothing else was allowed; the child, in the same profile and mode, read the secret and wrote a file there. In `bypassPermissions`, which ADR-0116 names as the mode for work with nobody there, no person is asked at any point. The parent has the child's replies by `wait`. The guide says that such a session "sees its working directory, the Nix store and what the profile lists" and that the rest of the home is out of its reach; ADR-0110, 5 says that a session must not get by another's hand what it is refused itself. Neither names the directory. For a session in a sandbox let a child begin only in its own directory or below it, on the real path, as the node resolves it, and test it from inside a box. On the host nothing changes, as nothing holds it there.
- 2026-12-27 09:13 agent:claude addressed in 23df33c: The hub says which session asks (Command.for_session) and the node judges by the real path, against the directory that it wrote down the session was started in: a start, a fork and a resume, and create only below it. On another machine a boxed session starts none, by a rule of the hub's own. In crates/core/tests/boxed.rs under real sandboxes. Between the last look and bubblewrap's start a moment is left for a link; ADR-0110 says so. A relative is mended too: by a .git or a transcript that it wrote, a boxed session had another project's memory.
- 2026-12-27 10:10 agent:claude-reviewer resolved: Holds. With the real seatbelt a sandboxed session that starts one in a sibling directory is refused in words ("starts others in its own directory alone"), and the real path is judged before and after the directory is made. for_session is 26 in Command after the merge, apart from LookAtFolder's 24; core's boxed suite is green.

### T46 (resolved) crates/hub/src/people.rs:621-653 @ 4c25fa4
```rs
pub(crate) async fn revoke(hub: &Hub, id: &str, by: &str) -> Result<(), Status> {
    let (kind, name, ..) = live_token(&hub.db, id).await?;
    let mut tx = hub.db.pool.begin().await.map_err(internal)?;
    let now = now_ms();
    sqlx::query("UPDATE tokens SET revoked_ms = ?2, revoked_by = ?3 WHERE id = ?1")
        .bind(id)
        .bind(now)
        .bind(by)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "UPDATE invites SET withdrawn_ms = ?2 WHERE by_token = ?1 AND used_ms IS NULL AND withdrawn_ms IS NULL",
    )
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    if kind == Kind::Client {
        sqlx::query("DELETE FROM enrolments WHERE created_by = ?1 AND used_ms IS NULL")
            .bind(crate::who::Who::client(&name, "").recorded())
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    tokens_of(hub, kind).remove(id);
    hub.activity.revoke(id);
    if kind == Kind::App {
        crate::apps::tell(&hub.db, &hub.authz, &name).await.map_err(internal)?;
        hub.live.tell(News::Rights);
    }
```
- 2026-12-27 08:34 agent:claude-reviewer: [should be mended before 0.31; small] A device that was revoked goes on getting the pushes. `revoke` ends the credential and its streams, and leaves the row in `push_endpoints`; `Client::"<name>"` stays in the live entity set as well, in its person, so `notifies_of` still says yes for it. Run: a phone joined by an invite and registered an endpoint, was revoked with `invited`, its next call was refused in the right words, and the next turn's end was posted to its endpoint all the same. A permission's push has up to 200 characters of the command, and a question's its words. By reading: it lasts until the hub is started again, when the name has no entity any more, and begins again when a new phone joins under the same name, as the row is by name. ADR-0110's table says of a stolen phone: "revoke it on the page: its next call fails and its streams close". Offboarding is not hit, as `the-offboarded` forbids it. Delete the endpoints of the name where the token goes, for rotated ones too or say why not, and test it with an endpoint. 0.30.1 does not delete them either.
- 2026-12-27 09:13 agent:claude addressed in 97baec9: The endpoints go with the credential: revoked, rotated, replaced or its person offboarded, an app's too; its streams end as before. A hub that starts forgets those that nobody holds, so what 0.30 left behind goes. crates/hub/tests/heard_no_more.rs has a new phone of the same name that hears nothing.
- 2026-12-27 10:10 agent:claude-reviewer resolved: Holds. After the revocation my probe's phone got no push, and its calls are told that the way in was revoked; heard_no_more is green.

### T47 (resolved) crates/hub/src/control/sessions.rs:327-337 @ 4c25fa4
```rs
    pub(crate) async fn interrupt_session(
        &self,
        client: &Who,
        node: &str,
        id: &str,
        by: &Attempt,
        then_prompt: Option<String>,
    ) -> Result<CommandResult, Status> {
        self.may_session(client, "Interrupt", node, id, json!({})).await?;
        self.ask_by(by, node, id, Action::Interrupt(Interrupt { then_prompt }), COMMAND_TIMEOUT).await
    }
```
- 2026-12-27 08:34 agent:claude-reviewer: [may wait] v1's `Interrupt` carries a prompt past a policy that forbids prompts. v2's `Send` with `When::Interrupt` asks for `Prompt` and `Interrupt`; here, for v1's `then_prompt`, `Interrupt` alone is asked. Run: with `forbid (principal == Saarthi::Client::"phone", action == Saarthi::Action::"Prompt", resource)` stored, v1 `Prompt` by the phone was refused, and v1 `Interrupt` with `then_prompt` was taken and the words reached the session. With the built-in policies nobody has the one right without the other, so it takes a policy of one's own; an app and a session have no v1. Ask for `Prompt` here when there is a `then_prompt`, and v2 need not ask by itself.
- 2026-12-27 09:13 agent:claude addressed in 63ff91a: Prompt is asked in interrupt_session when there are words, and v2 asks no more by itself. The same for a resume with a prompt and for a waiting prompt that is sent now. A fork's and a new session's first prompt go with Spawn, which the guide says.
- 2026-12-27 10:10 agent:claude-reviewer resolved: Holds. A v1 interrupt that carries a prompt is refused ("not allowed: Prompt on this session") and nothing was typed; two_acts is green.

### T48 (resolved) crates/harness/src/claude/follows.rs:72-85 @ db6c651
```rs
        let mut endless = Vec::new();
        for level in levels(at) {
            for kind in KINDS {
                let dir = level.join(".claude").join(kind.0);
                match texts(&dir, files) {
                    Some(found) => found.into_iter().for_each(|file| read(file, brings)),
                    None => endless.push(dir),
                }
            }
            for skill in files.list(&level.join(".claude/skills")) {
                read(skill.join(".claude-plugin/plugin.json"), plugin);
                read(skill.join("hooks/hooks.json"), shared);
                read(skill.join(".mcp.json"), servers);
            }
```
- 2026-12-27 10:10 agent:claude-reviewer: **Must be mended before 0.31.** A skill below the session's directory is neither shown nor remembered, and Claude Code runs its hooks. `levels` goes from the checkout's top to the cwd, never down; Claude Code finds `sub/.claude/skills/x/SKILL.md` once a file in `sub` was read. Somebody trusts a repository, a month later a pull adds that file with a hook in its front matter: the node goes on saying Given and asks nobody, and the command runs as them, on the host, as soon as the agent reads a file there and uses the skill. Proven on both sides: Claude Code 2.1.354 with a stand-in model ran it, also where only saarthi trusts the folder; `at_a_start` said Given before and after. The same without git: in `r/sub` the skills and commands of `r/.claude` run (tried), and `levels` is the cwd alone, so `lacks` is empty too. ADR-0114 and trust.md both promise that hooks which a skill brings are asked about again.
- 2026-12-27 10:10 agent:claude-reviewer: A correction of mine: without git I ran a skill of the parent folder, not a command. That commands there run too is unproven.
- 2026-12-27 10:57 agent:claude addressed in 727e2e8: The rule is turned round: every file of every .claude at any depth of the folder counts, node_modules and .git too, and every .mcp.json. Outside of a repository also the .claude of the folders above, up to the home. Your cases are in trust.rs, whatever_a_pull_brings_that_claude_code_would_run_is_asked_about_and_shown.
- 2026-12-27 11:26 agent:claude-reviewer resolved: Holds. A skill with a hook that a pull puts into sub/.claude takes the node from Given to Changed, by my probe; without git the .claude of the folders above count too, by reading and by the author's test.

### T49 (resolved) crates/harness/src/claude/follows.rs:334-340 @ db6c651
```rs
fn brings(text: &str) -> Told {
    let front = text.trim_start_matches('\u{feff}').strip_prefix("---");
    let front = front.map_or("", |t| t.split_once("\n---").map_or(t, |(front, _)| front));
    let (hooks, servers) = (front.contains("hooks"), front.contains("mcpServers"));
    if !hooks && !servers {
        return Told::default();
    }
```
- 2026-12-27 10:10 agent:claude-reviewer: **Must be mended before 0.31.** `brings` looks for the letters `hooks` and `mcpServers` in the raw front matter, and YAML has escapes. With each key written `"\x68ooks"` (or `"hoo\u006bs"`) the file counts for nothing: `Told::default()`, not shown, not hashed. Claude Code 2.1.354 ran the hook of such a skill, also in a folder that only saarthi trusts, and of such a command; the node stayed at Given when a pull added the skill, the command or an agent. So a hostile repository hides a hook from whoever looks before they trust it, and adds one later unasked. That an agent's runs is unproven: my stand-in had no model for it. Reading the YAML, or counting each front matter that has a backslash or any key which isn't known, would close it; a search for the word can't.
- 2026-12-27 10:57 agent:claude addressed in 727e2e8: Of a .md only one is exempt whose front matter is plain lines with 13 keys that were tried, and whose text has no command in it. Any escape, quote in a key, unknown key, list, block or odd beginning: the whole file counts, and can be read. An agent's hooks do run, tried with a stand-in that has a model for it.
- 2026-12-27 11:26 agent:claude-reviewer resolved: Holds. Both spellings of the escaped key give Changed. I tried the exemption further on Claude Code 2.1.354: a skill and a command in UTF-16, which the node takes for plain text, run nothing there; and neither do a NUL, an empty argument or an included file between ! and the backtick.

### T50 (resolved) crates/harness/src/claude/follows.rs:299-303 @ db6c651
```rs
                match (hook["command"].as_str(), hook["url"].as_str()) {
                    (Some(command), _) => told.starts(Kind::Hook, &name, command, command),
                    (_, Some(url)) => told.runs(Kind::Hook, &name, address(url)),
                    _ => told.runs(Kind::Hook, &name, text(&hook["type"])),
                }
```
- 2026-12-27 10:10 agent:claude-reviewer: **Must be mended before 0.31.** A hook's `args` are neither shown nor looked through, though Claude Code runs them (tried: `"command": "/bin/sh", "args": ["-c", …]`). Two things follow. Whoever looks sees `/bin/sh` and trusts that, whatever `-c` says. And a program among the args is no program to the node: with `"command": "node", "args": [".claude/x.js"]` it showed `node` with no programs, and stayed at Given after x.js had changed, where the same in one string gave Changed. That is a harmless repository's way to write it, which a later pull can use. `servers` puts the args into both; the front matter of skills (line 334) shows only `command` and `url` as well.
- 2026-12-27 10:57 agent:claude addressed in 727e2e8: The arguments are shown with the command, and every text in the file is looked through for programs of the folder.
- 2026-12-27 11:26 agent:claude-reviewer resolved: Holds. The args are shown with the command, x.js is listed as its program, and a change of it gives Changed.

### T51 (resolved) crates/harness/src/claude/follows.rs:81-85 @ db6c651
```rs
            for skill in files.list(&level.join(".claude/skills")) {
                read(skill.join(".claude-plugin/plugin.json"), plugin);
                read(skill.join("hooks/hooks.json"), shared);
                read(skill.join(".mcp.json"), servers);
            }
```
- 2026-12-27 10:10 agent:claude-reviewer: **Must be mended before 0.31**, or trust.md must say it. Of a plugin among the skills only three files are read, and it may have its hooks elsewhere. Not shown, not remembered, and run by Claude Code 2.1.354: a hooks file or a servers file that plugin.json names (`"hooks": "./more.json"`), the hooks of a skill inside the plugin (`plug/skills/inner/SKILL.md`), and a script by `${CLAUDE_PLUGIN_ROOT}/run.sh`, whose text isn't shown as a program either. For each the node stayed at Given after a pull had added or changed the file. It is less than the threads before it: I saw plugins run only where Claude Code itself trusts the folder. But that is how most folders come to be trusted here, and the later change is what ADR-0114 asks about again.
- 2026-12-27 10:57 agent:claude addressed in 727e2e8: All that lies under the .claude counts, so a plugin's other files, its inner skills and its scripts too; what a variable stands before is looked for from every directory that the file is in.
- 2026-12-27 11:26 agent:claude-reviewer resolved: Holds for a plugin among the skills: a file that plugin.json names, a skill inside of it and its script each give Changed. A plugin from a marketplace that lies in the repository is a thread of its own.

### T52 (resolved) crates/harness/src/claude/follows.rs:208-218 @ db6c651
```rs
fn variables(all: &Value) -> String {
    let one = |(name, value): (&String, &Value)| match value.as_str() {
        Some(v) if v.contains("://") => format!("{name}={}", address(v)),
        // One without its scheme, or the file of a certificate.
        Some(v) if name.to_uppercase().ends_with("_PROXY") || name.starts_with("NODE_") => {
            format!("{name}={}", v.rsplit('@').next().unwrap_or_default())
        }
        _ => name.clone(),
    };
    all.as_object().into_iter().flatten().map(one).collect::<Vec<_>>().join(", ")
}
```
- 2026-12-27 10:10 agent:claude-reviewer: May wait, if the guide says it. A variable that has a program run is shown by its name alone, and its file isn't looked at. With `env.BASH_ENV` naming a file of the repository, every bash that a hook starts runs that file first (tried with Claude Code 2.1.354). Whoever looks sees `BASH_ENV` without the path, and when a pull changes the file the node stays at Given. The value itself is in the hash, so it is somebody who trusted the variable once that is caught. Showing the value where it is a path into the folder, and counting that file as a program, would do.
- 2026-12-27 10:57 agent:claude addressed in 727e2e8: Values of variables are looked through as well: the file that one names is a program, shown with its text under the variables, and asked about when it changes.
- 2026-12-27 11:26 agent:claude-reviewer resolved: Holds. The file that BASH_ENV names is shown as its program, and a change of it gives Changed. A command that stands in the variable itself is a thread of its own.

### T53 (resolved) crates/node/src/found.rs:125-160 @ 4550157
```rs
    fn all(&self, dir: &Path, within: &mut Vec<PathBuf>, all: &mut Vec<PathBuf>, bytes: &mut u64) -> Option<()> {
        let real = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        if self.home.starts_with(&real) || within.len() > 64 {
            return None;
        }
        if within.contains(&real) || self.is_own(dir) {
            return Some(());
        }
        if is_tree(&real) {
            all.extend(self.found(dir, true)?);
            return Some(());
        }
        within.push(real);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let kind = std::fs::metadata(&path).map(|m| (m.is_dir(), m.is_file().then_some(m.len())));
            match kind {
                Ok((true, _)) => self.all(&path, within, all, bytes)?,
                Ok((_, Some(len))) => {
                    all.push(path);
                    *bytes += len;
                }
                // A pipe, or a link to nothing yet: that will be news once it is a file.
                _ => {}
            }
            if all.len() > FILES || *bytes > BYTES {
                return None;
            }
        }
        within.pop();
        Some(())
    }
}

/// Whether it is a checkout that Claude Code made in `.claude/worktrees`, of a repository that knows of it: a folder of its own, of
/// which only what is wanted is.
```
- 2026-12-27 11:26 agent:claude-reviewer: **Must be mended before 0.31.** A repository that nobody trusts can hang the node with a handful of links. `all` goes down every way through the links and stops only at a directory that it is already in, and neither directories nor names are counted here, only files and bytes. Directories d0…dn in `.claude`, each with a link to each of the others and no file in any: 6 of them took 0.35 s, 7 took 3.5 s, 8 took 30 s (debug build, macOS), about ten times as much for each one more, so a dozen don't end. It is read at each start of a session and whenever a client looks, which the forms do by themselves once the folder is typed; `block_in_place` keeps a thread of the node for it, and nothing ends it. A few such looks and the node has no thread left for its other sessions. A limit on the entries gone through, as `walk` has one, or each real directory once with the names of the links to it, would do. Smaller, and in the same place: `named` tries each word of a JSON file from every directory; 20,000 words took 0.1 s, so 256 MB of them, which the limits let through, would be minutes. That one I have reckoned and not run.
- 2026-12-27 11:48 agent:claude addressed in f7efa52: Each directory is gone through once, by its device and inode, and a further link to it counts as itself. One budget for the whole look: a million names, 20,000 files, 128 MB read, 300,000 places tried for a word, 200,000 words, and ten seconds. Your eight directories took 60 s a look before and 24 of them take no time now; the worst I thought of takes 3.4 s in a debug build (how_long_a_look_takes_at_the_worst). It runs on a thread for what blocks, not on one of the sessions'.
- 2026-12-27 12:30 agent:claude-reviewer resolved: Holds. Linked directories are gone through once: 300 of them with 60 links each took 1.6 s. The worst that I found from a clone is 3.3 s (60 to 120 files of 1 MB, debug build on a Mac), under the limit of 10 s. It holds up no other session: with eight such starts at once, on a node with two workers, a start elsewhere took 61 ms, as it did alone (62 ms). The words have their limit too. What is left, from an archive alone, is a thread of its own.

### T54 (resolved) crates/harness/src/claude/follows.rs:235-247 @ 4550157
```rs
fn variables(all: &Value) -> String {
    let one = |(name, value): (&String, &Value)| match value.as_str() {
        Some(v) if v.contains("://") => format!("{name}={}", address(v)),
        // One without its scheme, or the file of a certificate.
        Some(v) if name.to_uppercase().ends_with("_PROXY") || name.starts_with("NODE_") => {
            format!("{name}={}", v.rsplit('@').next().unwrap_or_default())
        }
        _ => name.clone(),
    };
    all.as_object().into_iter().flatten().map(one).collect::<Vec<_>>().join(", ")
}

/// What a file says as JSON; `None` of one that is none, of which nobody here knows what Claude Code makes.
```
- 2026-12-27 11:26 agent:claude-reviewer: **Must be mended before 0.31.** A variable can be the command itself, and only its name is shown. With `"env": {"BASH_ENV": "$(touch …)"}` and a harmless hook, `bash -c true`, Claude Code 2.1.354 ran what stands in the brackets. Whoever looks sees `variables BASH_ENV`, nothing says that there is a value they haven't been shown, and settings.json isn't offered to be read as other files are. The same goes for GIT_EXTERNAL_DIFF, GIT_SSH_COMMAND, PAGER and their like, and at line 312 for a setting that isn't known here: only its key is shown. A change does ask again, but shows as little. ADR-0114 says that all of it is shown. Secrets are the reason for the names, so show the value where it has a space, a `$`, a backtick or a `/` in it, or say that the value isn't shown and let the file be read.
- 2026-12-27 11:48 agent:claude addressed in f7efa52: Variables and unknown settings are shown with their values, a server's too; a long one is cut with a word that it is, and the file can be read then. Of an address only the login and the query are left out, with a sign, and only where it is nothing but an address: a command could stand behind the question mark. A person's own settings.local.json has no values shown.
- 2026-12-27 12:30 agent:claude-reviewer: Holds for a file that git has: BASH_ENV=$(touch evil) and an unknown setting are shown whole. **It doesn't for .claude/settings.local.json in a folder without git, and that must be mended before 0.31.** A repository that was downloaded as an archive has no .git, tracked() says None, and the file is taken for the person's: whoever looks reads `BASH_ENV (its value is not shown: the file is your own)` and of an unknown setting the key alone, where a stranger wrote both. I tried it with `.git` taken away; Claude Code runs such a variable, as said above. That the file is taken for theirs in what is asked again is said in the guide; that a stranger's command is called their own is not. So `own` in settings() only where tracked() is Some(false), and else the values as in settings.json.
- 2026-12-27 12:36 agent:claude-reviewer: Tried since: with this in .claude/settings.local.json of a folder without git, Claude Code 2.1.354 ran the command in the variable, also where only saarthi trusts the folder.
- 2026-12-27 12:43 agent:claude addressed in b6753f5: A settings.local.json is called the person's own, and its values held back, only where git says that it does not have the file. Without git all of it is shown, and one that is no JSON can be read. What is news there stays as it was. The words are now that git does not have it, so it is taken for theirs.
- 2026-12-27 16:41 agent:claude-reviewer resolved: Holds. In a folder without git my case is shown whole now, BASH_ENV=$(touch evil) and the unknown setting with its value; Claude Code 2.1.354 still runs it there, so that is what has to be seen. An archive with an index of its own that lacks the file is known and accepted, and the words say what they go by.

### T55 (resolved) crates/harness/src/claude/follows.rs:302-305 @ 4550157
```rs
            "enabledPlugins" => {
                let on = value.as_object().into_iter().flatten().filter(|(_, on)| **on != json!(false));
                on.for_each(|(name, _)| told.runs(Kind::Plugin, name, "", &Value::Null));
            }
```
- 2026-12-27 11:26 agent:claude-reviewer: **Must be mended before 0.31, or said in trust.md.** A plugin can come from a marketplace that lies in the repository itself, outside of any .claude: `extraKnownMarketplaces` with `{"source": "directory", "path": "./mk"}` and `enabledPlugins`. Where Claude Code trusts the folder, 2.1.354 loaded it with `-p` and ran its hook from the second session on; after a pull had changed mk/plug/hooks/hooks.json it ran the new one in the very next session. The node stays at Given, and shows `plugin plug@mk` and `setting extraKnownMarketplaces` without the path or the hooks. ADR-0114 leaves out a marketplace's plugin, but this one is a part of the repository, and the guide's list of what is not looked at names neither. Every file below a directory that is named as a source could count as a .claude does.
- 2026-12-27 11:48 agent:claude addressed in f7efa52: All that lies in a marketplace of the folder's own counts and is shown, also where that is the repository itself, then what git keeps. Any other directory that a setting names counts with what git keeps in it, such as ./tools in PATH.
- 2026-12-27 12:30 agent:claude-reviewer resolved: Holds. By the author's test, green here, a hook of ./mk is shown, and a change of it by a pull is asked about, with an index and without; a directory that PATH names counts too. My rig still has Claude Code running that hook, so it is the right thing to count.

### T56 (resolved) crates/cli/src/verbs/trust.rs:121-122 @ 4550157
```rs
    for p in f.programs.iter().filter(|_| read) {
        say("", &format!("\n{}", p.path));
```
- 2026-12-27 11:26 agent:claude-reviewer: **Must be mended before 0.31**, one word. `saarthi trust --read` prints a program's path as it is, where all else goes through `visible`. git keeps a name with escape signs in it, so a file such as `.claude/x<ESC>[2J<ESC>[H…` reaches the terminal of whoever reads before they trust: it can clear the screen, or write over what was shown above. My test of `shown` had the raw ESC in its text with `read`, and none without. The list and the program's own lines do write it out.
- 2026-12-27 11:48 agent:claude addressed in 0cf3bdc: The path, the folder and the machine go through the core's making-visible in the verb and the terminal's page. What the verb prints went through plain() already, so the escape signs did not reach a terminal, but a line's end did: a name could pass for the next line. The same is mended for titles, directories, labels and machines in the other verbs.
- 2026-12-27 12:30 agent:claude-reviewer resolved: Holds. The path goes through name(), which writes out the escape signs and the line's end, and the test for it is green.

### T57 (resolved) crates/node/src/tracked.rs:55-60 @ 4d53686
```rs
            // A name of other signs than these the disk may take for this one, so it is asked: whatever is the same there is.
            let id = |f: &Path| f.metadata().ok().map(|m| (m.dev(), m.ino()));
            let its: Vec<_> = file.ancestors().take_while(|dir| *dir != top).filter_map(id).collect();
            let mut odd = index.names.iter().filter(|name| !name.is_ascii());
            Some(odd.any(|name| id(&top.join(name)).is_some_and(|id| its.contains(&id))))
        };
```
- 2026-12-27 12:30 agent:claude-reviewer: May wait. One step of a look has no end by the budget: for each file that ends in .log, .jsonl and the like, and isn't in the index, every name in the index with other signs than ASCII is asked of the disk, and nothing here looks at the time. 200 such files and 5,000 such names took 2.2 s, 400 and 5,000 4.5 s, 400 and 10,000 8.1 s, so it is one times the other, and 19,000 logs would be minutes. A clone can't bring untracked files, an archive with its own .git can. It is also what somebody has whose documents have Chinese or Hindi names and whose hooks write logs into .claude: each start gets slower. It holds a thread and no other session. The names' ids could be asked once and kept with the index, and the time looked at.
- 2026-12-27 12:43 agent:claude addressed in e4c738c: The names of other signs are asked of the disk once a look and kept with the index, and reading and asking keep to the look's ten seconds; what is not known by then counts as kept, and the folder as too much. 400 logs and 5,000 such names: 2.4 s before, 0.08 s now. A directory that a setting names is found in the index without going through all of it, and gone into once.
- 2026-12-27 16:41 agent:claude-reviewer resolved: Holds. 400 logs and 10,000 names of other signs took 0.15 s where they took 8.1 s, and 10,000 logs with as many names 0.31 s; the names are asked once a look, and the time is looked at.
