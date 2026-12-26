---
id: EXP-20261226-qc8ea6
type: experiment
schema_version: 1
title: Does the change from 0.30.1 to 0.31 go hub first, then machine by machine, the app last, with nothing lost, nothing twice and a way back at each step
asks: Can the owner's fleet go from 0.30.1 to 0.31 hub first, then machine by machine, the app last, or in another order, with nothing lost and nothing twice, how long is the hub away, and is there a way back at each step
found: "positive (draft): in either order, back at each step and there again, nothing is lost, doubled or somebody else's; the hub is away for the length of a restart, 0.1 s of its own with 3.6 GB; headless sessions end with their node, as before; a machine with a token file does not go on alone when the hub is away, on 0.31 too"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive          # null | positive | negative | inconclusive | infra
review: pending
influenced_by: [EXP-20261225-sg6681]
created: 2026-12-26
author: agent:claude
protocols: []
materials: []
tags: [cutover, record]
---

## Question
0.31 adds tables to the record and calls to the protocols, and changes what a session starts with. The guide says that hub and nodes need not go together and that no copy is needed for the way back. Is that so for a record that a real 0.30.1 wrote, with everything in it
that the owner uses, while sessions run on several machines? What is not there until a machine is upgraded, and what does whoever asks for it read?
The fleet does not go hub first by itself: rebelfleet's deploy branches bring a new saarthi to the canary machines at once and to ghost001, where the hub is, a day later. So the other order is asked too.

## Hypothesis and predictions
Written before anything was run. By reading the code: the eight migrations after the first add tables only; `Register`, `Grant` and the messages of control v2 have new fields only; a node of 0.30 brings no `instance` and no session's socket.
- P1. A hub of 0.31 starts on 0.30.1's file without a step by hand. Every row of 0.30.1's tables is as it was, but for what a start itself writes. With a record of 1.3 GB it answers within 3 s of its start; the time does not grow with the record by more than a second a GB.
- P2. Nodes of 0.30.1 link to it within some seconds, and all goes on: prompts, turns, holds, stops, forks, sessions under the hub's accounts, terminals. The command line, the terminal UI and `ctl` of 0.30.0 and 0.30.1 work as before. Of the new things on a machine of 0.30.1: a request
  of it is held to a quota; a session has no socket, so `saarthi` inside is the machine's person's or nobody's; who joins by an invite needs 0.31 on that side.
- P3. The other order holds too: a node of 0.31 at a hub of 0.30.1 starts, asks and answers as one of 0.30.1. `saarthi` inside a session is refused there in words, and not as somebody else.
- P4. A node that is upgraded ends the headless sessions it had started; they can be resumed, and no line of them is lost or doubled. A `saarthi run` of 0.30.1 goes on at a node of 0.31, its account's requests too. The shells that the holder of 0.30.1 keeps are there afterwards.
- P5. A request that is held when the *hub* is changed is open at the new one, can be allowed there, and the session goes on. One held when its *node* is changed is over: a headless session's goes with it, a terminal's falls back to its own dialog.
- P6. The hub's way back at any step is the guide's one `DELETE` with the hub stopped; 0.30.1 has then all that came in between. A node goes back by its old program alone, with the state that 0.31 left, and nothing is sent twice.
- P7. A session under a sandbox's profile as the owner has it (macOS, open network, a `token_file`, a `denied` line, `env`) starts and resumes on 0.31 as on 0.30.1.
- P8. What fails is in what a session starts with: a variable that a service's file gave the node is missing in the session.

## Plan
On the Mac, loopback, homes of their own, a stand-in for Claude Code (`spikes/44-to-0.31/claude`), which keeps transcripts, posts hooks, asks for permission and sends its request to the API by the socket it is given; one for the API. Nothing of the machine's is read, and no real harness is started.
1. *The record.* The release's own 0.30.1: a hub with token files and tokens of the page, two people, an account of a file and one of the page, a stored policy, a label rule, a draft; three machines (a server, a laptop, one that sleeps through the change). On them sessions under an account and on the machine's own login, live and ended, a fork, one deleted, one in a
   sandbox's profile, one held at a request, one under `saarthi run`, a terminal in the shell holder.
2. *Hub first* (`rehearse.py`): the hub is changed with all of that running; then each machine; then the command line. After every step the same list of checks (`checks`): who is linked, each session's lines against its transcript, once and in order; a prompt to each; a permission; a start under an account and on the own login; a fork; what 0.30's command line says.
3. *Back at every step*, from a copy of the whole state at that step: the hub alone, a machine alone, all.
4. *Nodes first*: the same with a machine before the hub.
5. *The size.* A record of 1.3 GB made by copying the rows of the first; the time from the stop of one hub to the first answer of the other, cold and warm, and the way back.
The hub is built from its release's source where sessions ask the API, as no flag names another (`hub.rs`), and is the release's own program for 5. Nodes and command lines are the releases' own; 0.31's are this commit's.

## Success criteria
Any line, session, token, label, policy, draft, account or request that is lost, there twice, or somebody else's after a step stops the change and is mended. So does a session that a change of the hub ends. What is not there meanwhile has to say so in words. The hub's being away for over a minute changes the plan (an hour is to be named).

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261226-r01gwb]] (the hub first), [[RUN-20261226-r02y8k]] (a machine first) and [[RUN-20261226-r037mz]] (the size). **Nothing stands in the way of the change, in either order, in what was tried.**

| | predicted | found |
|---|---|---|
| P1 | no step by hand; rows as they were; up within 3 s with 1.3 GB | holds: 0.06 to 0.14 s from the stop to the first connection with 1.3 GB and with 3.6 GB. A list, a search and the statistics are as fast as before. The file was in the page cache; from a cold disk it was not timed |
| P2 | all goes on with nodes of 0.30.1 and with the command line of 0.30.0 | holds, also for a turn that asks the API while the hub is changed. A quota holds on an old machine. A terminal UI of 0.30.0 that was open went on by itself; a passkey and a sign-in of the page outlived the change |
| P3 | a node of 0.31 at a hub of 0.30.1 works; `saarthi` inside is refused in words | holds: *the hub is older than sessions that call it as themselves … Nothing was done, by nobody else either* |
| P4 | headless sessions end with their node and are resumed; terminals and shells go on | holds, there and back. A turn at a terminal that was at work when its node was changed ended as it would have |
| P5 | a held request outlives the hub's change and not its node's | holds |
| P6 | the hub's way back is one line, a node's none | holds, twice over in one go; 0.30.1 without the line says that the record is of a newer hub, and does not start |
| P7 | a sandbox's session under the owner's kind of profile | holds on macOS |
| P8 | what fails is in what a session starts with | holds: a variable of the service is not in a session of 0.31. Nothing else failed |

**What was not foreseen**
- A machine that is started with `--hub` and `--token-file`, as all of the owner's are, has no socket of its own at 0.31 either, so it does not go on alone. An identity in their place does it, and the hub has it as the same machine (tried by hand).
- To a hub of 0.30 `saarthi ls --person` of 0.31 would have shown everybody's sessions, and `saarthi invite machine` was answered by *name who the invite is for*. Both now say that the hub is too old.
- The fleet takes the machines first and ghost001 a day later. That order was tried because of it.

**By hand, beside the runs**: the page with a virtual passkey over a change of the hub; what the command lines of each release say at the other's hub; the identity in place of a token file; rebelfleet evaluated, not built, for ghost001, rogue and curiosity with this commit in place of its saarthi.

**A slip**: in a first try, before the runs, the session in the sandbox asked the real Claude API once, with a made-up token, as a profile's own token goes there and no flag says otherwise. It was refused with a 401. The stand-in asks nothing there since.

**Not known from this**: Linux, systemd and launchd, a tailnet, the app itself, real Claude Code and its retries, a record on a cold disk, the usage probe, push notifications.
