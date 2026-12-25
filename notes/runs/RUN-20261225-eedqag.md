---
id: RUN-20261225-eedqag
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-cyez13
asks: "what musl and glibc say is left of the main thread's stack, and what Cedar makes of it"
found: "musl says 132 KB of a stack that may grow to 8 MB, 1024 KB once a megabyte was touched, and all of a thread's own; Cedar refuses with 87 KB left (recursion limit), which is what kept the static hub from starting"
protocols: []
status: done
created: 2026-12-25
author: agent:claude
script: spikes/34-release/run-2.sh           # executable that re-creates this run, relative to the repo root
commit: 27235048f57f06a8b0144759c3708ef2b0bd2ede
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-eedqag/cedar.log
    sha256: 961437fae31bf98b4f40249f13e5b599baadf9fc8ff29c86cca82c1c380b7826
  - path: notes/runs/RUN-20261225-eedqag/stack-aarch64-linux.log
    sha256: 2d447c447b89c6e05b41469df75bd509e247e5953ee2baf9b8e8a186cce2fe62
  - path: notes/runs/RUN-20261225-eedqag/stack-x86_64-linux.log
    sha256: c3241aa748d37d457a90b9d96eaaff7aafa1ee2fe9822fda1bf860fd506874fb
---

## Notes
Made because candidate B's hub ended with *error during entity deserialization* on every image, which was not predicted. `stack.c` asks as Cedar does
(`stacker`, `pthread_getattr_np`), on both kinds of Linux builder. `cedar/main.rs` gives Cedar the hub's schema and first entity in a program of
candidate B's, on the main thread, there under a frame of 40 KB, and on a thread of its own.

Before this script the probe was run a few times by hand in other forms, among them one with a wrong attribute.

## Reproduce
`script` at `commit`, on a Mac with an x86_64 and an aarch64 Linux builder. The numbers follow musl's version and the builder's kernel.
