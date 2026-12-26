---
id: AGS-20261225-sg78ek
type: agent_session
schema_version: 1
title: "X1 and X2: the move of a fresh copy of the live record to 0.30, there and back, and of a node"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T23:13+00:00
active: 2026-12-26T00:03+00:00
finished: 2026-12-26T00:03+00:00
created_entities: [EXP-20261225-sg6681, RUN-20261226-0090xq, RUN-20261226-009psm]
edited_entities: []
outcome: done
created: 2026-12-25
author: agent:claude
---

## Task
From the coordinator of the cleanup ([[PHS-20261224-fy1g33]], X1 and X2): move a fresh copy of the live hub's record, made by the owner on ghost001 with its secrets emptied, by the guide's words, there, back and there again, and compare it by a
script that shares nothing with the migration; then move a scratch node with stand-in sessions the same way. Say how long the hub is down, what the guide lacks, and whether anything is lost. The live hub is not to be touched, and nothing of the record's content is to leave the machine.

## What happened
- The copy moved whole at the first try, with 8.5 GB of memory where I had foretold less than 2: the move held every line of three long sessions as JSON. Mended, 3 to 4 GB. Less is possible (one session at a time) and was left.
- `spikes/40-cutover/compare.py` found nothing that is not explained, after four of its own mistakes in telling why a thing differs were mended.
- The way back failed at first, in a way the owner would have met: an old hub started right after the copy.
- The lists were slow by 40 ms for how TCP sends the last piece; mended in the hub. The commit was made before its build was read and did not compile; the next one mends it, as nothing is amended here.
- The guide has a section for NixOS now, written by reading the module and the live machine's unit, not by a switch.
- On ghost001 only `~/exp-0.30` was written to; all but the owner's copy is gone again.
