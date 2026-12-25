---
id: RUN-20261225-cgwwkx
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-bey1ps
asks: "a turn with a tool and a turn interrupted in a tool, of real claude over stream-json, under bwrap and under mxc's backend, egress closed"
found: "both ran the turn, all hooks came over the unix socket, and the interrupt ended the tool in both; claude wrote its registry entry as 2.json with pid 2 in both"
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/33-confinement/f2_turns.py           # executable that re-creates this run, relative to the repo root
commit: 8d8a4c36c2e353079c8e5f56a1ded2160a98a9fc
host: box33
outputs:
  - path: notes/runs/RUN-20261225-cgwwkx/out.log
    sha256: b331f2d794a9efc588510b1add6f6e557a1e282af84d65871ce0c8d67cbb46a5
---

## Notes
haiku on claude 2.1.318 (nixpkgs'; rogue has 2.1.354). The API socket of the deployed `saarthi run` on rogue was carried into the VM by ssh, so the VM held only the dummy.

The first two lines are of an earlier form of `turn.py`, which asked for a bare `sleep` as its second turn; claude refuses that (`Blocked: standalone sleep`), so the interrupt was asked again by itself. Two tries before these printed nothing, by a fault of the script, and cost four turns.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs, but for ids, times and the model's words. `DIR=<vm.sh's folder>` with the VM up and `vm.sh push` done, arguments `direct:turn mxc:turn direct:interrupt mxc:interrupt`; it needs an account of the hub's with quota left.
