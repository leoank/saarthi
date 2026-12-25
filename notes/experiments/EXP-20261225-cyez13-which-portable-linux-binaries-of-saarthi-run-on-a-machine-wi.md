---
id: EXP-20261225-cyez13
type: experiment
schema_version: 1
title: Which portable Linux binaries of saarthi run on a machine without Nix
asks: "which build of the three programs, static on musl or on an old glibc, starts, links, keeps a shell and runs a session on Linux distributions that have no Nix"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1406, EXP-20261112-rq8kgc]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [release]
---

## Question
EXP-H1 of `docs/cleanup-plan.md`. The Linux binaries of `nix build` name the store's loader and libraries, so they run nowhere
else. Which way of building `saarthi`, `saarthi-node` and `saarthi-hub` for x86_64 and aarch64 gives files that run on a machine
without Nix, and what do the things in them that are not Rust make of it: libtailscale (Go, a c-archive), libghostty-vt
(Zig), SQLite and OpenSSL (C)?

## Hypothesis and predictions
Written before any build, from the source of Go 1.27.3's runtime, `crates/*/build.rs` and the flake. Three candidates, all with
zig as the C compiler and linker:

| | libc | Go's runtime |
|---|---|---|
| A | musl, static | as it is |
| B | musl, static | told that its archive gets no `argv` (a file replaced by `go build -overlay`) |
| C | glibc 2.28, dynamic | as it is |

- P1. **A builds and does not start**: each of the three ends with SIGSEGV before `main`, `--version` too. Go's c-archive takes `argc`
  and `argv` from the registers its constructor is called with. glibc passes them; musl calls constructors with nothing, and
  `sysargs` walks whatever is there. The plan took libghostty-vt for the risk; I take Go for it.
- P2. B starts on all of the images, on both processors. The change to Go is under 15 lines.
- P3. libghostty-vt builds for both targets with only its `-Dtarget` changed, and a shell opens, is left and is taken up again
  with its screen.
- P4. SQLite (bundled by its crate) builds by itself; OpenSSL, which only the hub needs, has to be built for the target
  by us, statically, and is the only library that has to be. H6 (the admin page behind a feature) is then not needed.
- P5. C starts on Debian, Ubuntu 20.04 and Fedora and not on Alpine. The highest symbol version in it is GLIBC_2.28 or lower.
- P6. B and C both do the whole list below, also a tailnet joined by the hub and by the node (against a control server of our
  own), wherever they start.
- P7. B is slower where it allocates: musl's allocator takes a lock. The hub takes in hook events from the node at more than
  half of C's rate. If it is under half, musl is not good enough for the hub.
- P8. The three together are under 60 MB compressed for a processor.

## Plan
`spikes/34-release`. Builds and tries run in Nix builds on the Mac's configured Linux builders; no machine is logged in to.
1. `portable.nix`: the three candidates for both processors, from the flake's own pins.
2. `images.nix`: the official images of Debian stable, Debian 12, Ubuntu 20.04, Alpine and Fedora, by digest, unpacked. None has Nix.
3. `try.py`, in a build: for each image and candidate, `bwrap` with the image as its root, the three programs and a stand-in
   `claude` (a `sh` script) under `/opt`, and nothing of `/nix` inside:
   `--version`; the hub on loopback; the node linked with a token; `ctl nodes`; a command run by `connect`; a shell on a pty, left and
   taken up again, its screen there; a session started, a prompt and its answer, a kill; the hub's admin page over TLS.
4. The tailnet: headscale on loopback in the same build, as in `spikes/20-tailnet-crate/with-headscale.sh`; the hub and the node
   join it in Debian and in Alpine, and the node links over it.
5. The rate: 3000 hook events posted to the node, the time until the hub has them all, three times, B against C on Ubuntu.

A container has the builder's kernel, so an old kernel is not tried. A stand-in for claude says nothing of claude's own binary.

## Success criteria
A candidate that does steps 3 and 4 on every image and both processors is the one to release; of two that do, the one that
needs less of us at each update of Go. If only C does, Alpine is named as not supported. If neither does, stop: H2 has nothing to
release for Linux, and `nix bundle` is asked next.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
