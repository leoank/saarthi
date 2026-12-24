---
id: EXP-20261211-j444nn
type: experiment
schema_version: 1
title: How long does the CLI's own tailnet identity take to reach the hub from saved state, and can two processes use one identity at once?
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-11
review: approved
approval: {by: ank, on: 2026-12-24}
author: agent:claude
protocols: []
materials: []
tags: []
asks: How long the CLI's own tailnet identity takes to reach the hub, and whether two processes can share it
found: 'positive (draft): about a second from saved state, and two processes on one identity knock each other off, so one per-user agent carries every command (ADR-0085)'
---

## Question
The owner chose (2026-12-11) that `saarthi tui`, `ctl`, `connect` and `cp` reach the hub through
a tailnet identity of the CLI's own by default, as the app does (ADR-0049), with `--direct`
for the local network; the CLI must work on a machine with no node. Two things decide how:
how long a process takes from start to its first answer from the hub through an identity
started from saved state (every `ctl` command and every call rsync or git makes to `saarthi
connect` would pay it), and what happens when two processes run one identity's state at once
(the TUI open while `connect` runs elsewhere).

## Hypothesis and predictions
- H1: a start from saved state reaches the hub (a `ListNodes` answered) in under a second.
  If true, each process can start the identity itself; if it takes seconds, a per-user agent
  holding one identity for all of them is needed.
- H2: two processes cannot run one identity's state at once: the second fails to start, or
  the two keep displacing each other on the tailnet (calls failing in turns), as both
  present the same node key. If true, a per-user agent (or a device per process) is needed;
  if both run cleanly side by side, a lock is not even needed.

## Plan
1. A probe (`crates/core/examples/tailnet_probe.rs`) on the core's own path, the app's
   (`Hub::connect_via_tailnet`): it starts the identity in a state directory with the node's
   auth key from a file (never printed), as device `saarthi-cli-exp`, calls `ListNodes`
   through it, and prints the time to tailnet up and to the first answer; with `--hold` it
   then calls every 2 s for a given time and counts answers and failures.
2. A cold join (an empty state directory), then five starts from saved state in turn.
3. Two probes on the same state directory at once, each calling for 60 s; and a third case,
   the second started while the first is mid-run.
4. Against the owner's hub on its tailnet (`saarthi-hub:7700`), from rogue.

## Success criteria
- Timings for the cold join and the five warm starts, to the first answer.
- For two processes on one identity: whether each started, and answers and failures for
  each over the minute.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.
  on saved state to the first answer (1.2 s cold); two processes on one identity at once
  stall each other (one 21 s, the other never), and a second started mid-run knocks the
  first off the tailnet

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-11), for the owner to approve. H1 false, narrowly: a start from
saved state reaches the hub in about a second (1.0 to 1.15 s), a cost every `ctl` command and
every call rsync or git makes to `saarthi connect` would pay. H2 true: two processes on one
identity displace each other on the tailnet, so the TUI open in one terminal would cut a
`connect` in another. The CLI's identity belongs in one long-lived process per user, a
`saarthi` agent started on demand that every command reaches over a local socket: the second
paid once, one device per machine, no displacement ([[RUN-20261211-j47j61]]). This led to
ADR-0085.
