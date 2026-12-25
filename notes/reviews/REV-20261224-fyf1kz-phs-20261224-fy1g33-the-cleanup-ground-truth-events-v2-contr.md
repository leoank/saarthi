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
head: 621632433b45a2af5036276d1e55d75c62ab5743
rounds: [ee5c77c04973fdc823a27b0510dc87467f52011a, cc6634faa2cb8ed4d5106bd7b0e37fcdad686f9d, ba4b11a2e911abbc8965302f4367fb98f2db28cc, a0108652b51405d8cd29ebdaceddf849d7dc234c, 1308ac6010c22f9e09158d9b7092bf1add883690, 293d6aa2d291f9242bdf8380be1020afa16f9f55, 88801049a1a2b6739610bab90d30b3496f96291c, 66696bace4c1489d7ab26f430582138e60c60bca, 67647f5c916b03a94274142ab9e7b4e92f8b0855, 102c43a63d253b1ace098aa92c88b8de8bd5d70e, adf4f246109227bb7055eeb8b96b726438818dbc, 48bf0407b7b0187ccb51b5fb2990bd90d0de5e27, 1965de169a59d0cea049c4ab719176beaece9900, 9285e46aafe93c1cf9812229c0f1c27e77450111, 1ef1345287282d74514751a16721288d6d171bb8, fa7186ee213d97ee7da33f6f3c43e17b14ef56e4, f52d1f2ce3b4e32681834ae27d72b34324fc3eb8, 7bb41d6d3ef90c5db2311ffc1be2376c3734c35d]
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

### T16 (open) crates/node/src/awake.rs:125-126 @ 6216324
```rs
        let busy = enabled.load(Ordering::Relaxed)
            && sessions.snapshot().await.iter().any(|s| s.ended_ms.is_none() && s.status() == SessionStatus::Busy);
```
- 2026-12-24 23:21 agent:claude-reviewer: (0.29.1: db8d6ab, sessions.rs status; same here on main.) A session left at a dialog now keeps the machine awake for as long as nobody answers. The registry's `waiting` became Busy, and the keep-awake hold is taken while any session is Busy; in 0.29.0 `waiting` was no status and held nothing. So a laptop on battery with a permission dialog open at a terminal overnight does not sleep, where ADR-0031 has it stay up "until the turn ends, then sleeps as usual". It may be what the owner wants, since a phone can answer only a machine that is awake, but no commit, guide page or ADR says so. Read in the code, not run. Decide it and write it down, or leave sessions at a dialog out of the hold.

### T17 (addressed) crates/node/src/wrapper.rs:498-508 @ dfade0f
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
