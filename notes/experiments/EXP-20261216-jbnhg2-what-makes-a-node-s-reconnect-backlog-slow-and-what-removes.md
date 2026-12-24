---
id: EXP-20261216-jbnhg2
type: experiment
schema_version: 1
title: What makes a node's reconnect backlog slow, and what removes it?
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-16
author: agent:claude
protocols: []
materials: []
tags: []
review: approved
approval: {by: ank, on: 2026-12-24, in: REV-20261214-rkgzms}
asks: What makes a node's reconnect backlog slow, and what removes it
found: 'positive (draft): a restart resends 831 MB the hub has, while the node and hub drain 6,000+ events/s locally, so the node must not resend; the slow path to ghost001 is open'
---

## Question
After rogue's node restarted at 15:59:18 on 2026-12-16 it registered with 55,117 events to
resend, and ten minutes later 32,226 were still unacknowledged: about 38 events a second,
while live updates waited behind them. The node follows every live transcript from byte 0
when it starts (`transcript.rs`, `Follow { offset: 0 }`), and the hub stores each event in
its own statement (`Db::store_event`, autocommit, WAL with sqlx's default `synchronous`).
Which costs the time, and so which fix removes it: not resending what the hub has, or the
hub storing faster?

## Hypothesis and predictions
- H1, the wire: the resent transcripts are hundreds of MB, and the link over the tailnet
  moves them at a few MB/s. Then the total bytes divided by ~600 s is near the backlog's
  rate, and storing locally is far faster than 38 events/s.
- H2, the hub's writes: one commit per event costs ~25 ms (an fsync each). Then a local
  replay with one commit per event runs near 38/s and a batched one hundreds of times faster.
- Duplicates (a line already stored) should cost little either way: no row is written.

## Plan
1. Count the lines and bytes of the live sessions' transcripts on rogue, subagent files
   included: what a restart resends.
2. Build a scratch database with the hub's migrations; replay real transcript lines as
   events (a) new, one commit each, (b) new, in one transaction, (c) duplicates, one commit
   each; with `synchronous` FULL and NORMAL. Time each.
3. Compare the rates with 38/s and the bytes with what the tailnet could carry in 600 s.

## Success criteria
The step that dominates is named with numbers: either the bytes and a local store rate far
above 38/s (H1), or a per-commit store rate near 38/s (H2). The fix follows from it.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-16), for the owner to approve. Neither H1 nor H2 as stated:
the node and the hub drain a link at 6,000–15,000 events/s over loopback, and SQLite with
the hub's schema stores 7,800–17,000/s per commit, so the hub's write pattern is not what
makes 38/s. What is slow is the path from rogue's node to ghost001's hub (or that machine),
at ~120 KB/s, and not yet found. But the volume alone settles the fix: a restart resends
831 MB of lines the hub already has, which takes over a minute even at 10 MB/s and hours at
today's rate, with live updates queued behind it. So the node must not resend what the hub
has; the hub's writes need no change. The slow path is a separate question, worth its own
experiment (the two tsnet instances' route, DERP or direct, and ghost001's block volume).
