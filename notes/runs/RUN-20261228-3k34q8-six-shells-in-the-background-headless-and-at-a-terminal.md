---
id: RUN-20261228-3k34q8
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261228-39sbs7
asks: "six shells of Claude Code 2.1.354, headless and at a terminal: its stream, its transcript, its Stop hook and the files"                # what was tried; with found:, its line in lists
found: "the code is in the words of the notification and in a last line of the file, alike in both"               # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-28
author: agent:claude
script: spikes/52-shell-ends/run.sh           # executable that re-creates this run, relative to the repo root
commit: 711c5b75815f0c88af9623762ebfb50798ea32dd
host: rogue
---

## Notes
The script was tried in parts: headless first, then with `ONLY=terminal`, as the `claude` on this machine starts `saarthi run` at a terminal. `CLAUDE` has to name the program behind it. One at a terminal was started with `--dangerously-skip-permissions`, confined.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.

