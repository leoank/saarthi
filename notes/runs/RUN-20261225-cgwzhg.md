---
id: RUN-20261225-cgwzhg
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-bey2j1
asks: "a turn of real claude in each arm, with a listed and an unlisted host"
found: "both turns completed; the listed host answered 200, the unlisted one did not resolve (TUN) or got a 403 (forwarder); claude itself asked for api.anthropic.com and ran on without it"
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/33-confinement/f2_turns.py           # executable that re-creates this run, relative to the repo root
commit: f313b749eb2bf0fefaeee759e28cac51704966bd
host: box33
outputs:
  - path: notes/runs/RUN-20261225-cgwzhg/out.log
    sha256: 3e4811d903838eb979460aa826a6a3e9be055fe824d6012ecb0b8a605c8dbced
---

## Notes
haiku on claude 2.1.318. Its session had no WebFetch tool (`has_webfetch`), so that was not tried. sandhi's own count: 56 queries for names not on the list and nothing that says which.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs, but for ids, times and the model's words. `DIR=<vm.sh's folder>` with the VM up and `vm.sh push` done, arguments `tun:turn forwarder:turn`; it needs an account of the hub's with quota left.
