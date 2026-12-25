---
id: EXP-20261225-1brvhb
type: experiment
schema_version: 1
title: Does claude take a fork's notice as a line of its transcript, across machines, back again and inside a cut turn
asks: "whether claude reads the notice a fork's transcript ends with, and still marks a cut call as interrupted with it after"                # what it asks; with found:, its line in lists
found: "positive (draft): claude reads the notice as a line of the transcript, across machines and back, but leaves out an open call that comes before it, so the restore has to give that call a result itself" # what came of it, written when it is concluded
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive           # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-g67txn]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [fork]
---

## Question
B10 of `docs/cleanup-plan.md` ends a fork's transcript with a line of saarthi's own (ADR-0099): a user
line marked `isMeta`, with where the conversation took place and where it goes on. Nobody has seen claude
resume from such a line. [[EXP-20261224-g67txn]] found that a transcript cut inside a turn resumes, with the open
call marked as interrupted; there the call was the last line, and now a line comes after it. And the
new code has not made a fork across machines yet, nor a fork of one with each part moved from its own
author's place.

## Hypothesis and predictions
Written before any session. The files are written by the node's own code (`restore::write`, `fork::notice`);
the model is haiku.
- P1. All three resume without an error: onto ghost001, that fork back onto rogue, and one onto ghost001
  cut at a call with no result.
- P2. Asked where the conversation has been, the model names rogue then ghost001 in the first, and rogue,
  ghost001, rogue in the second, and the directory it is in now each time.
- P3. It gives the number of uncommitted changes that the notice names for the place before.
- P4. In the cut one it says that its last command was interrupted or that its outcome is not known, and
  gives no output for it.
- P5. The lines claude adds are chained to the notice's.
- P6. The recorded system prompt that claude writes names the target's memory directory and platform, and in the
  second, which comes back to where the first part was written, no line names ghost001's directories but the notices
  and what was said there of them.

## Plan
`spikes/28-notice/run-1.py`: one source turn on rogue (a word to remember, one Bash command), then one turn for each
fork, four in all, each machine's session in a scratch config directory as in `spikes/19-fork`. The lines given to
the second fork are what the hub would give: the first author's as they were written, then the second's own.

## Success criteria
P1, P2 and P4. If P1 fails the notice cannot be a line, and if P4 fails a cut turn must end with something
other than it; either is reported before the code is kept. P3, P5 and P6 are recorded.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft (agent:claude, 2026-12-25), for the owner to approve.

The notice can be a line of the transcript, but not by itself where a call is open.

| | | |
|---|---|---|
| P1 | every fork resumes | yes, 7 of 7 ([[RUN-20261225-1cewm7]], [[RUN-20261225-1dm1st]], [[RUN-20261225-1g3b9w]]) |
| P2 | the model names the machines in order, and where it is | yes, there, back, and where it was |
| P3 | the uncommitted changes the notice names | yes |
| P4 | a cut call is said to be interrupted | **no**, 2 of 2: claude leaves it out, and the model says that it ran nothing. Yes, 2 of 2, once the restore writes the call's result itself |
| P5 | claude goes on from the notice | yes |
| P6 | no path of the other machine but in the notices; the memory's directory is the target's | yes |

P4 was one of the success criteria. The restore was changed for it: before the notice it gives each open call
a result, in the words claude uses for one that it finds last. The outcome is called positive for the forks
as they are written now, not as they were when the predictions were made.

Not tried: another model than haiku; a real turn with two calls cut between their results; a session at a terminal;
a fork through a deployed hub and two nodes, which the hub's tests do with a stand-in for claude.
