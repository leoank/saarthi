---
id: RUN-20261227-bxarxx
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261227-b85b7e
asks: "the installed Claude Code by a real node after the rule for trust was turned round: does it still follow a trusted folder, and nothing of one that is not?"
found: "as before: untrusted neither the hook nor the server ran, trusted both did, on the host and in both sandboxes"
protocols: []
status: done
created: 2026-12-27
author: agent:claude
script: spikes/44-repository/box.sh           # executable that re-creates this run, relative to the repo root
commit: d7e7a9dbc934c9cd962f7e8866ab57a745b6ed35
host: rogue
outputs:
  - path: notes/runs/RUN-20261227-bxarxx/box.jsonl
    sha256: 33cf5c3026a919579905bbd50cf366f8c2599c227f0246ad51befc55f91fe8cd
---

## Notes
It ran on the tree of the commit after the one named here, which has the turned rule.

## Reproduce
macOS with Claude Code. Not run on Linux.
