---
id: RUN-20261225-rzvdyn
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-rwyvtp
asks: "which of this machine's addresses are refused from a seatbelt box, with the rules as they were and as they are, and which order of rules holds"
found: "the rules as they were let 127.0.0.1 answer when it is written as an IPv6 address; four rules by protocol, the refusals last, refuse every address that an interface has"
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/38-containment/addresses.py           # executable that re-creates this run, relative to the repo root
commit: 32bae876eca84745d9ecbea8cd0e2541a56bf466
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-rzvdyn/out.log
    sha256: 4fa94c5b79ff4aac5f4873798eb3ce7865049e5877ed744c817f346010a587f4
---

## Notes
The last part of `out.log` is `order.py`'s. The machine's own addresses are left out of the log.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.
