---
id: RUN-20261225-aannan
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-aahh6q
asks: 'what the program has that cuts a transcript, and which of the hub''s lines are gone from the transcripts here' # what was tried; with found:, its line in lists
found: 'the program has a function that takes a line out by its id and reports it as tombstone_persisted_removal; of 230,599 lines of 194 sessions 34 are gone, all of one session, in two blocks of whole turns' # what it showed
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/32-shorter/run-1.py # executable that re-creates this run, relative to the repo root
commit: f670f5a6005a3905c6768b65f59d56c20460fa28
host: rogue
---

## Notes
On rogue, 2.1.354 (agent:claude, 2026-12-25). The binary holds its code compiled, so only its strings can be read: `remove-by-uuid`,
`remove-uuids-and-append`, `replace-all`, `ftruncate`, and an event `tengu_tombstone_persisted_removal`. So it can take a line out of a file
that is written already (P1, as far as strings tell; when it does was not seen).

The hub's ids (a copy of its record of 24 December) against the files here: 34 of 230,599 are gone, 1 in 6,800, so P3 fails by a little.
They are no single answers: 26 lines are all that was said on 12 November from 22:08 to 22:17, and 8 are one turn of 23 November, in one session of
53,048 lines, and no line that is there follows from one of them. What took them out is not known; saarthi's own resume, which writes a
transcript anew from the hub's when it is behind, may have. Lines that a file has and the hub lacks before the last both have: none in 199,981.

## Reproduce
`spikes/32-shorter/run-1.py program <claude's .claude-wrapped>`, and `run-1.py missing <table>`, the table being `session_id|line_id|kind` of the
record's lines. It changes with the files in `~/.claude`, of which it reads ids alone.
