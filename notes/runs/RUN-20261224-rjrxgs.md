---
id: RUN-20261224-rjrxgs
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261224-rb1yjt
asks: 'five permission dialogs: prompts that begin with `1`, `2` and `y`, one of two lines, and the model switch''s keys'
found: 'all go to the box and are sent, whatever they begin with; the switch''s Enter by itself allows nothing'
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-24
author: agent:claude
script: spikes/26-keys-at-dialog/run-2.sh
commit: 6550b0e76590aee49bef09dbe4008e9c436eed32
host: rogue
outputs:
  - path: notes/runs/RUN-20261224-rjrxgs/run.log
    sha256: 524739b5010181a33db9b41e8a18ca8d5c127d7f103543cf5bdb6a8718ea5106
---

## Notes
On rogue, 2026-12-24, claude 2.1.354, `saarthi run` 0.28.8, Haiku. The page was made after the run; its script and predictions were committed before.

- The text came in one write, as the wrapper's does: claude took it for text, not for keys.
- `/model`, Enter and an Enter by itself 1.5 s later left the call waiting; the command ran once the dialog had been refused.

Log: `run.log`, kinds and times, no text.

## Reproduce
`spikes/26-keys-at-dialog/run-2.sh <scratch dir>`; it needs a node with a Claude account behind `saarthi run`, and claude 2.1.354. Same outcomes, not the same times.
