---
id: RUN-20261225-cgwxaf
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-bey1ps
asks: "whether the sparks close user namespaces to programs without an AppArmor profile"
found: "a spark has kernel.apparmor_restrict_unprivileged_userns = 1 and a NixOS builder has no such setting; bwrap ran inside a Nix build on both, which does not say that it runs from a user's session"
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-25
author: agent:claude
script: spikes/33-confinement/builders.sh           # executable that re-creates this run, relative to the repo root
commit: f313b749eb2bf0fefaeee759e28cac51704966bd
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-cgwxaf/out.log
    sha256: ef2056879fc0997580427da7c9bd87dd05adbd1a97db70c66e46689d0092a1f9
---

## Notes
Read by a derivation, as rogue's builds go to these machines anyway; nobody logged in. A build is not a user's session: it is started by the daemon, under another AppArmor label.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs, but for ids, times and the model's words. Which builder takes it is Nix's choice.
