---
id: AGS-20261216-ja3azw
type: agent_session
schema_version: 1
title: Reconnect resend backlog, per-session account split of usage, exact per-account accounting at the node's proxy
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-16T16:40+00:00
finished: null
created_entities: [AGS-20261216-ja3azw, EXP-20261216-jbnhg2, RUN-20261216-jbp8fd, EXP-20261216-jz81e0, RUN-20261216-jzaz7e]
edited_entities: [PHS-20261214-rk9bm8]
outcome: pending          # done | failed | aborted | pending
created: 2026-12-16
author: agent:claude
---

## Task
The owner, 2026-12-16: the reconnect backlog another agent found in rogue's node log first,
then a session's usage split by account (item 21), then an experiment toward charging each
answer to the account that served it (item 22). Midway: an account switch that did not
survive the saarthi update (item 23).

## What happened
- Backlog ([[EXP-20261216-jbnhg2]], [[RUN-20261216-jbp8fd]]): rogue's log shows 55,117 to
  resend two seconds after the 15:59 restart and 32,226 still unacked ten minutes later. A
  restart re-reads every live transcript from byte 0: 264k lines, 831 MB now. Over loopback
  the node and hub drain 6,000–15,000 events/s and SQLite with the hub's schema stores
  7,800–17,000/s, so neither the code nor the hub's writes make the 38/s seen; the path to
  ghost001 does, unexplained. Fixed by not resending (4871f5c, ADR-0090): the node keeps
  how far each file was acked. Read ghost001's hub journal and disk facts read-only over ssh
  (cloud block volume, ext4, 23 GB); nothing changed there.
- Account switch (a4fe09d): three sessions moved to mrclmb at 16:18–16:26 said bodygram at
  their hello after the 16:44 restart; their wrappers are `saarthi run` 0.23.0 and 0.25.0,
  older than ADR-0086. The node now keeps switches itself. Those three need moving once more
  after the fixed node runs.
- Item 21 (8a22cdc): `StatsRequest.session_id`; the core refuses an answer covering more than
  one session, which an older hub would give.
- Item 22 ([[EXP-20261216-jz81e0]], [[RUN-20261216-jzaz7e]]): the machine's own login had
  expired, so the probe went through `saarthi run --claude-token mrclmb`; one gzip-compressed
  event stream whose `message_start` id is the transcript's. Building waits for the owner.
- Decided myself: marks on the node rather than asking the hub (ADR-0090's alternatives);
  switches keyed by the wrapper's pid, re-applied only when it says the account it was moved
  from.
