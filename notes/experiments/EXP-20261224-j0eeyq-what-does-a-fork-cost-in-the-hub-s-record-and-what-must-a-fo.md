---
id: EXP-20261224-j0eeyq
type: experiment
schema_version: 1
title: What does a fork cost in the hub's record, and what must a fork that inherits its parent's lines survive?
asks: how many sessions of the live hub are forks and what they repeat, and whether a fork that inherits its parent's lines stays whole when the parent is deleted or thinned, or the lines come again
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: paused           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261019-ayya0c, EXP-20261214-rkr6pb, EXP-20261224-g67txn]
created: 2026-12-24
author: agent:claude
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

**Paused, 2026-12-24: the live hub's database was not read.** `/srv/saarthi` on ghost001 is the user
`saarthi-hub`'s, closed to others, and `sudo` there asks for a password. So steps 1 to 3 of the plan, and P1, P3 and P5, wait
for the owner to take the copy: `sudo bash take-copy.sh ank` with `spikes/22-fork-inherits/take-copy.sh`. Then
`inherit.py sizes`, `forks` and `cases` on it, on that machine. Step 4 ran ([[RUN-20261224-jace84]]).

Seen from the service's unit alone: hub 0.28.8, no `--retain-days`, so retention is off there.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

None yet. On a made database P2 and P6 hold ([[RUN-20261224-jace84]]); what forks cost in the real record is not known.
