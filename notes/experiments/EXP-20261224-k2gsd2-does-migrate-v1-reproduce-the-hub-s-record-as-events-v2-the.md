---
id: EXP-20261224-k2gsd2
type: experiment
schema_version: 1
title: "Does migrate-v1 reproduce the hub's record as events v2: the items, turns, usage, prompts and requests of every session of the live hub, and how long does it take?"
asks: 'does `migrate-v1`, over a copy of the live hub''s database, give every session the items, turn ends, usage, prompts, requests and History rows of today, in how long and in how many bytes'
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-j0e9jr, EXP-20261224-j0eeyq, EXP-20261019-ayya0c, EXP-20261216-jbnhg2]
created: 2026-12-24
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
EXP-B1 of `docs/cleanup-plan.md` (phase B item 1; section 3.2, "The move from the v1 log"). Does `migrate-v1`,
as a spike over a copy of the live hub's database, give what the hub and the core give today, session by session, and
how long does it take? And, from the sizes found by [[EXP-20261224-j0eeyq]]:
- the hooks are 575 MB of the record, PostToolUse 493 of it: how much of a PreToolUse or PostToolUse body is not in the
  transcript's lines too, and what reads it?
- health is 7,016,181 rows, 893 MB: what retention leaves today's charts as they are?
- the hub is stopped for as long as the migration takes: what dominates, and can most of it run beforehand?

## Hypothesis and predictions
Written before the spike. Seen before them: the sizes, the counts of hooks and lines by kind, the names of the keys in
hook bodies, that hooks carry a `prompt_id`, and by reading the code that nothing asks for health older than 24 hours.

From the plan:
- P1: identical items for at least 99.9% of sessions, differences only in tool kinds.
- P2: turn ends with their replies, usage, prompts and requests equal for every session.
- P3: a thinned session's rows untouched.
- P4: under ten minutes for the whole record; the database under 1.5 times its size with records kept apart.

The agent's own:
- P5: **P2 fails for turn ends, in a way that is the hub's defect and not the migration's**: a turn stopped at the terminal, or
  refused by the API, has no event, so `AwaitTurn` today answers its prompt with the next turn's end
  ([[EXP-20261224-j0e9jr]]). Every difference is of those two kinds; every end the hub holds today is there after.
- P6: the tokens on a turn's line, from usage kept once per message, differ from today's in under 5% of turns: the node
  counts a message by its first line, the hub by its largest output.
- P7: over 90% of the bytes of the PreToolUse and PostToolUse bodies are also in the lines, and nothing in the hub or a client
  reads either kind once stored. Only the hook has a call's duration and permission mode.
- P8: seven days of health is under half of the rows, and leaves every chart as it is.
- P9: under four minutes, most of it writing the records.

## Plan
`spikes/23-migrate-v1/`, a Rust workspace of its own on the hub's and the core's crates; built and run on ghost001 in `~/exp-b4`
at nice 19 with the hub beside it. Only counts, sizes and times are printed.
1. `migrate`: a new file with `records` (the harness's lines and hook bodies as they are), `events` (facts as protobuf, one
   row each, by session and seq), the tables that carry over, the search index, and health.
   - `facts()` is `conversation.rs`'s parsing moved; its helpers are copied, not called.
   - A turn's end is placed after its last item with the whole record in view: hooks join their turn by `prompt_id`.
2. `compare`, session by session: the core's own `Conversation` over v1's events against the items read back from v2's facts
   (each of its fields); for each prompt, what `AwaitTurn` answers, by the hub's own queries, against the first
   `Turn.ended` after that turn's start; `usage_messages` and `session_prompts` against rows made from the facts and lines; `pending`
   against the requests; History's title, usage and last reply.
   What is a `Turn` item today is a `Turn.ended` in v2, and is compared as one, its duration and its tokens apart.
3. Thinned sessions: the hub's own `prune` on a copy of the copy, then migrated and compared with the rows from before.
4. The hooks' bodies against the lines, key by key; the health tables against what the clients ask.
5. Times by phase, with the file in the page cache and dropped from it.

## Success criteria
As predicted by the plan (P1 to P4). A larger difference, a count that does not match, or a much slower run changes where
records are stored or how the migration reads v1: stop and report.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
