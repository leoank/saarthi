---
id: RUN-20261227-nyng7s
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261227-nxk3yk
asks: Each way in which a repository is checked out, read from its files and asked of git; and the kinds of the 41 checkouts on this machine
found: The files say what git says for all but an address that the user's own configuration rewrites and a remote that an include brings; six ways of writing one address come to one name
protocols: []
status: done # planned | in_progress | done | aborted
created: 2026-12-27
author: agent:claude
script: spikes/48-remote/remote.py           # executable that re-creates this run, relative to the repo root
commit: e272936d7c2218fa7f87df96b757acc89f48d2e4
host: rogue
outputs:
  - path: notes/runs/RUN-20261227-nyng7s/out.txt
    sha256: c5d7ad80d949abde79965a4640e14961c2b6cd2056ed80d63447942f1d9c87d2
---

## Notes
The second part went over `~/workspace/repos`, and counted alone.

## Reproduce
The first part needs git and nothing else. The second is this machine's, on this day.
