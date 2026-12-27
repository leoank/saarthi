---
id: EXP-20261224-k2gsd2
type: experiment
schema_version: 1
title: "Does migrate-v1 reproduce the hub's record as events v2: the items, turns, usage, prompts and requests of every session of the live hub, and how long does it take?"
asks: 'does `migrate-v1`, over a copy of the live hub''s database, give every session the items, turn ends, usage, prompts, requests and History rows of today, in how long and in how many bytes'
found: 'positive but for one gated prediction (draft): every session''s items, usage, prompts, requests and History come out the same, in 145 s and 0.83 times the size; turn ends differ for 161 of 3,505 prompts, where today''s AwaitTurn answers with a later turn''s end'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-j0e9jr, EXP-20261224-j0eeyq, EXP-20261019-ayya0c, EXP-20261216-jbnhg2]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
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

[[RUN-20261224-mdwc2c]]: the migration and the comparisons. [[RUN-20261224-mdx0xh]]: the hooks' bodies and the health. All on ghost001, on the owner's copy.
[[RUN-20261224-t53h63]]: the same with the hub's own `migrate-v1` and store, once they were built.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

**One gated prediction failed: turn ends are not equal for every session.** 54 of 306 differ, 161 of 3,505 prompts. In each the
lines show that today's hub is wrong and the facts right: it answers a prompt whose turn was refused, interrupted at the terminal or
taken back with the end of a later turn. No end the hub holds is lost. Whether that counts as passing is the owner's to say.

| | predicted | found |
|---|---|---|
| P1 | identical items for 99.9% of sessions | all 306, 115,447 items |
| P2 | turn ends, usage, prompts, requests equal for every session | usage, prompts, requests yes; **turn ends no** |
| P3 | a thinned session's rows untouched | yes, once the daemon's last usage report is carried to the session's row |
| P4 | under ten minutes, under 1.5 times the size | 145 s cold, 64 s warm; 0.83 times, or 1.00 with all of the health |
| P5 | the turn ends that differ are those stopped at the terminal or refused | 160 of 161; one finished and its Stop never came |
| P6 | tokens on a turn's line differ in under 5% | 0.6% (13 of 2,063) |
| P7 | over 90% of the tool hooks' bodies in the lines, and nothing reads them | about 97%; nothing |
| P8 | seven days of health under half of the rows, no chart changed | 29%; no client asks for more than 24 hours |
| P9 | under four minutes, most of it writing the records | yes; cold, reading v1 takes as long as writing |

**What it means for the build**
1. *The cut-over* stops the hub for about two and a half minutes on ghost001, or for one if the file is read into the page cache first
   (`cat hub.db >/dev/null` while the hub still runs). Nothing has to be migrated beforehand. It writes a new file, so the old one is the way back,
   and needs 3 GB free.
2. *Records* need no body of PreToolUse or PostToolUse: that is 600 MB of 2,756, and as much less over the link. A call's
   duration and permission mode go on its item. Kept: the lines, and the bodies of Stop, UserPromptSubmit, SessionEnd and
   Notification, which facts are read from.
3. *Health* can be deleted past seven days, at full resolution: the network charts divide each sample by the time since the one
   before, so thinning would change them.
4. *History's usage* must be a column on the session, carried over, not only the sum of facts.
5. *Turns.* Besides the rule of [[EXP-20261224-j0e9jr]]: a prompt can join a running turn as a line of its own, under another id than its
   hook's, so a new prompt's line ends a turn only after a closing line or with the same parent; the marker can share a line with a tool's
   result; and claude begins turns by itself, from a line marked `isMeta` or after a `!` command.
6. *What a prompt is* must be decided: today's statistics count 161 compactions' summaries among 3,123 prompts, and 115 copies
   made by forks (defect 18). By the facts there are 3,040, copies included.

Not covered: the order of facts from two nodes; `answer_accounts` against requests; the search index beyond its size (18,126
lines by the facts, 18,959 today); a reader of v2 in the real clients. The helpers of `facts.rs` are `conversation.rs`'s own, copied, so
the comparison tests the facts' shape and the migration, not that parsing.

**2026-12-25, with the hub's own `migrate-v1`** (agent:claude, draft; [[RUN-20261224-t53h63]]). It holds: items, usage and requests are the
same for every session, 159 prompts get another turn's end than today and in each the lines say why, 150 s cold, 0.64 times the size. What
was not covered above is: the search index lacks lines that are nobody's words, and the 12 turns whose tokens differ by every count
closed while a restarted node had begun its totals again. Point 4 went further than was said: a thinned session must keep its answers too
where a fork still has their lines.
