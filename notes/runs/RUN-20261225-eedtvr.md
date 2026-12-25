---
id: RUN-20261225-eedtvr
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-cyez13
asks: "candidates C and D on aarch64: the list on five images, the tailnet on Debian and Alpine, the rate on Ubuntu"
found: "D does everything on all five; C on all but Alpine, where it does not start; both take in about 5000 events a second"
protocols: []
status: done
created: 2026-12-25
author: agent:claude
script: spikes/34-release/run-3.sh           # executable that re-creates this run, relative to the repo root
commit: 27235048f57f06a8b0144759c3708ef2b0bd2ede
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-eedtvr/aarch64.log
    sha256: edfe546e50fa8b255b745c910dcf13e5776c6d206a7c14e5453a7dae8f07defc
---

## Notes
In a NixOS machine in qemu on this Mac, each image a root of `bwrap`'s in it. A and B on aarch64 ran in builds on the aarch64 builders before: two of A's three
programs ended with SIGSEGV (its hub happened to start), and B's hub failed as on x86_64. Those logs are not kept, for this reason: **a build on
those builders shares its machine's network**. The hubs of the tries listened on the loopback of a machine in use for some seconds each, and the
node could not start, as the live one there had port 7777. The rate, which posts to that port, had not begun. Nothing was sent to
the live node. A namespace of its own in such a build was tried twice and did not come about, so the machine here took its place.

## Reproduce
`script` at `commit`, on a Mac with Apple silicon, 4 GB of memory for the machine. The rates depend on the Mac's load.
