---
id: RUN-20261227-ecj3kc
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261227-cyfak7
asks: The change by both releases' modules on two virtual machines, the hub first, the machines first and both in one switch, and back and there again
found: Nothing is lost or twice in 21 switches, every request that was held is allowed afterwards; the hub is away for 0.5 s, 2 to 3 s where it is stopped by hand for the guide's line
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-12-27
author: agent:claude
script: spikes/47-to-0.31-nixos/run.sh           # executable that re-creates this run, relative to the repo root
commit: 2d9515e4adf4498b196c2ba11f241dfd163d2b2b
host: spirit
env:
  OLD: v0.30.3 at d6c9803ee66b4aa666235adc575e08767ab92132
outputs:
  - path: notes/runs/RUN-20261227-ecj3kc/hub-first.txt
    sha256: d78b134f108370ced9ae60a840a8208b0d7cb4580736dad5aa36fd29f47087e1
  - path: notes/runs/RUN-20261227-ecj3kc/nodes-first.txt
    sha256: a8601f3ab39b672b95ebd32ca99475cd8944c4e1f5a2a67424bd602738a175b8
  - path: notes/runs/RUN-20261227-ecj3kc/together.txt
    sha256: f92e3d06666514eb9530feab8971b007e761fedd45235d9e95f5054e1536d80a
---

## Notes
Each part on a builder, two at a time on `spirit` and `oppy`, five to seven minutes each once the programs are built. `*.txt` has what the steps say.

Tries before this one were made with the same parts as they were written, and found what was mended (the experiment's *Conclusion*): in the first the hub was away for 2.2 to 3.1 s, as a switch stopped it before all else, and the nodes' directories and a new record could be read by whoever could enter the directory above.
Three of the test's own faults were mended too: how it rejoined a shell, a wait that failed without a line to read, and that a hub of 0.30.3 has a notice and no field for a folder that is not trusted.

## Reproduce
From the repo root, `spikes/47-to-0.31-nixos/run.sh`, with a builder for x86_64 Linux that runs virtual machines. 0.30.3 had no tag yet, so `OLD` was a clone that has d6c9803e: `git+file://<clone>?rev=<all of it>`. Ids, times and counts of tries are others each time, so the files are not the same byte for byte; each has to end in *all of it as it should be*.
