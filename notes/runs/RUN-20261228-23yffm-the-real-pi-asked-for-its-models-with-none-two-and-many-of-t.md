---
id: RUN-20261228-23yffm
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261228-23xen5
asks: "the list and the state, with nothing there, with two servers of one's own, with three made-up keys, and after a change"                # what was tried; with found:, its line in lists
found: "8 of 9 checks; with nothing there the model that it takes is called unknown"               # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-28
author: agent:claude
script: spikes/50-pi-models/run.sh           # executable that re-creates this run, relative to the repo root
commit: dbb3c27f8602bd59c4b2d261a66be176561db8ef
host: rogue
---

## Notes

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.

