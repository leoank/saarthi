---
id: AGS-20261226-5bynzn
type: agent_session
schema_version: 1
title: X1 once more with the released hub, and the hunts for done_once's rare failures in the notebook
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T04:53+00:00
active: 2026-12-26T05:01+00:00
finished: 2026-12-26T05:01+00:00
created_entities: [RUN-20261226-5byq1m, ANA-20261226-5bytsq]
edited_entities: [EXP-20261225-sg6681, PHS-20261224-fy1g33]
outcome: done
created: 2026-12-26
author: agent:claude
---

## Task
From the coordinator of the release of 0.30.0 ([[PHS-20261224-fy1g33]]): find the two rare failures of `done_once` and mend them before the tag; then move the owner's copy of the live record once more with the released hub, as the first migration had changed; and bring the night into the notebook.

## What happened
- The two failures were faults of saarthi's, and a third was found on the way: [[ANA-20261226-5bytsq]]. Six commits, 8d8721b0 to 95d27af0.
- No experiment was written before the hunts. This page and the analysis were made after them.
- I first took the second failure for a node that stood still. It was a node that could not start, whose panic the test's harness had kept to itself; its words are in the log now.
- Chosen without asking: a lock that belongs to the process, in place of a longer wait, since the children that held the old one never went away; the columns in the first migration, as nothing had been released with it.
- A command that would have stopped builds picked by a pattern was refused by the permission check, rightly: it could have met another agent's. Nothing was stopped by it.
- The record's move with the released hub is the same as before in every count: [[RUN-20261226-5byq1m]]. On ghost001 only `~/exp-0.30` was written to, and all but the owner's copy is gone again.
