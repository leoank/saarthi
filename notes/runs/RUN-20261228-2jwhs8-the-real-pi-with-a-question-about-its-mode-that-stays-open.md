---
id: RUN-20261228-2jwhs8
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261228-2d5kb5
asks: "turns, held calls and switches beside the open question, five prompts and five answers that try to change it, and where the word is to be found"                # what was tried; with found:, its line in lists
found: "20 of 20 checks, on macOS"               # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-28
author: agent:claude
script: spikes/51-pi-mode/run.sh           # executable that re-creates this run, relative to the repo root
commit: c2d344b2e696980b7b4ff79afa7ec38fb737d942
host: rogue
---

## Notes

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.

