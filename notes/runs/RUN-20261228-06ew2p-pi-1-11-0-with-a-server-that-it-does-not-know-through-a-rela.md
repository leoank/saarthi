---
id: RUN-20261228-06ew2p
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261228-058fy4
asks: "the real Pi, confined, with a stand-in for the server and the relay of spikes/45: starts, levels, cuts, refusals, the key's ways out, and a models.json that says otherwise"                # what was tried; with found:, its line in lists
found: "16 of 16 checks; a model's name that is not in the list is sent as it is"               # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-28
author: agent:claude
script: spikes/49-own-model/run.sh           # executable that re-creates this run, relative to the repo root
commit: 5e7d771d590b34c382a62a876d0d798cabf361ab
host: rogue
---

## Notes
The first try ended at once: Pi looks at each directory above its home, which the confinement of spikes/35-pi refuses below a home. This spike lets it look, and read nothing. The second ended at P7, as Pi itself ends on a bare name that it does not know, and the script had not thought of that.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.

