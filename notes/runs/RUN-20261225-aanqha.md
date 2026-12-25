---
id: RUN-20261225-aanqha
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-aahh6q
asks: 'a session at a terminal, its transcript looked at every 5 ms through an interrupt, a compaction, a rewind and a resume' # what was tried; with found:, its line in lists
found: 'none of them: in 8,908 looks the file always began with all it had before' # what it showed
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/32-shorter/run-2.py # executable that re-creates this run, relative to the repo root
commit: f670f5a6005a3905c6768b65f59d56c20460fa28
host: rogue
---

## Notes
On rogue, haiku, six turns (agent:claude, 2026-12-25). As P2 has it: a turn, one interrupted while it answered, a prompt taken back
before an answer, `/rewind` with "restore conversation" and a turn after it, `/compact`, and a resume. The file grew from 0 to 125 lines and
was never anything but what it had been with more behind it. An answer whose stream fails half way could not be brought about.

## Reproduce
`spikes/32-shorter/run-2.py <scratch directory>`, with the deployed `saarthi run`; the menu of `/rewind` is steered by keys and may change.
