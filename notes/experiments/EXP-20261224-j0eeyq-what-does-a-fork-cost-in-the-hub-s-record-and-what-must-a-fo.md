---
id: EXP-20261224-j0eeyq
type: experiment
schema_version: 1
title: What does a fork cost in the hub's record, and what must a fork that inherits its parent's lines survive?
asks: how many sessions of the live hub are forks and what they repeat, and whether a fork that inherits its parent's lines stays whole when the parent is deleted or thinned, or the lines come again
found: 'positive (draft): 15 forks repeat 3.56% of the transcripts'' bytes, nearly all of it in one; a fork that inherits stays whole when its parent is thinned or deleted and when its lines come again, on the live record''s copy and on a made one'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261019-ayya0c, EXP-20261214-rkr6pb, EXP-20261224-g67txn]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
protocols: []
materials: []
tags: []
---

## Question
EXP-B4 of `docs/cleanup-plan.md` (phase B item 4; section 3.4, defect 18). How much of the hub's
record is lines repeated by forks, and, with a fork that inherits its parent's lines in place of
storing them again, does each child stay whole when its parent is deleted, when retention thins its
parent, and when a node that lost its marks sends the child's copied lines again? What must the
tables allow?

## Hypothesis and predictions
Written before the database was seen. From the plan:
- P1: forks are few today and repeat most of their parents.
- P2: each of the three cases leaves every child whole.

The agent's own:
- P3: the repeated lines are under 5% of the record's bytes, as few forks were made.
- P4: a line's id is not enough to know a line along the whole line of descent: some id
  appears in two sessions neither of which descends from the other (siblings of a fork made in a
  terminal, whose parent the hub guessed or does not have).
- P5: some forks' parents are not in the record (deleted, another node's, or never sent), so
  they cannot inherit and keep their own lines.
- P6: reading a child through its parent costs under twice a plain read of the same length.

## Plan
On ghost001 only, on a copy taken with SQLite's own backup at low priority into a directory of mode
0700; `claude_secrets` and the token tables dropped from the copy at once. Only counts and sizes
leave the machine. Script in `spikes/22-fork-inherits/`.
1. Sizes: the file, rows per table, sessions, sessions thinned, stored policies.
2. Forks: sessions with a `parent_id`; for each, how many of its line ids its parent has, and
   the bytes of those; the same over every pair of sessions sharing a line id, parent or not.
3. On a second copy, records and events reshaped so that each fork keeps the parent, the point and
   only its own lines, read through its ancestors. Then, each on the state the last left:
   the child's copied lines sent again; a parent thinned by retention; a parent deleted. After each,
   every child's sequence of line ids and payload hashes against the one before inheriting, and the
   transcript `rebuild` makes of it.
4. A made chain of forks (a fork of a fork, two forks of one session, a point in the middle) through
   the same cases, for what the record may not have.

## Success criteria
Every child opens with its whole conversation and restores elsewhere (the same rebuilt
transcript) after each case.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

[[RUN-20261224-jace84]] on a made database, for what the real one does not hold (chains of forks, a point in the
middle, a parent thinned before, subagents' lines in the parent); [[RUN-20261224-k0741p]] on the live hub's copy, which stayed on ghost001.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

The plan's criterion is met: after each of the three cases every child opens with its whole conversation and gives claude the
same conversation to continue from, 15 of 15 on the live record and 14 of 14 on the made one, with a control that fails.
"Restores elsewhere" was checked as the chain of lines a restore writes, not by starting claude.

| | predicted | found |
|---|---|---|
| P1 | few forks, repeating most of their parents | 15 of 306 sessions. The one that matters repeats all of its parent; the 14 small ones half of theirs |
| P2 | each case leaves every child whole | yes |
| P3 | under 5% of the record's bytes | 3.56% of the transcripts', 1.6% of the file |
| P4 | some lines are shared by sessions with no known link | yes: 22 pairs |
| P5 | some forks' parents are not held | **no**: all 15 are |
| P6 | reading through the parent under twice a plain read | 1.03 times, at 53,048 lines |

So inheriting saves little today. It is for the use to come, where each fork of the large session would
otherwise add 327 MB.

**What the tables must allow**
1. `records` at (session, seq), unique by (session, id). A lineage row with the parent that History shows, apart from whom
   the session inherits from and up to which seq, as the first outlives the second.
2. A session reads its own records and each ancestor's up to the least point on the way; its own seqs start after its point.
3. Before a parent is thinned or deleted, its lines are copied to each child **at the seqs they have there**: then no
   client's cursor moves, nor the point of a fork of the fork. The copy goes past ingest, which would count prompts again.
4. A line is known along the descent, and only at or before the point: a parent's line that reached the hub after the fork
   is still stored for the child. The query must be held to the index by id.
5. The migration lets a fork inherit its first lines as far as the parent holds them, in order, and leaves it the rest.
   Sessions that share lines with no link known keep theirs.

**Left to the ADR**
- An inherited line has the parent's bytes: another session id (nothing reads it there but the search of
  whose line it is, which wants the parent's), and for a fork into another directory the parent's paths, so a restore must move
  them again.
- A child now also shows the parent's subagents, which its copy left out.
- Deleting a parent with ten forks writes ten copies. One child could take the lines and the others inherit from
  it; not tried.
