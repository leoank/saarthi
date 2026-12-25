---
id: RUN-20261225-cmyzqz
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-bey3n3
asks: "the workspace's tests with the node patched to give each session of a profile a state directory of its own, with a test of the flows and one of the finding"
found: "history, resume in place, resume from the hub's copy and a fork onto another node pass with the directories apart, and so does the rest of the workspace on Linux; at 1,000 sessions the scan takes 8 ms on Linux and 22 ms on macOS, the list 20 and 40, making one under 1 ms"
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/33-confinement/f5.sh           # executable that re-creates this run, relative to the repo root
commit: 054174abac6d9f8f74e2c735b29249fa881ec68b
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-cmyzqz/out.log
    sha256: 4e3558b7ad3f47f7361f15859cafe198729674bbe5fe1aa86e7014ebffeeeec1
---

## Notes
The patch is of `crates/node` (see its stat) and a test file. Its sandboxed profile runs on the host, as a Nix build can hold no other sandbox: the directories are what is tried, not the walls. The seatbelt tests, which run on macOS outside a build only, were not run; one of them asserts the shared directory and would have to change.

The whole workspace ran on x86_64-linux; on rogue the two new tests only. The first try failed by a fault of the patched stand-in for claude, in all of `lineage.rs`. On Linux the files are in memory.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs, but for ids, times and the model's words. `DIR` names a scratch folder; it needs an x86_64-linux builder.
