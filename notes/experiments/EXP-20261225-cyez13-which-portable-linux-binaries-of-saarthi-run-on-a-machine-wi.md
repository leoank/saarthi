---
id: EXP-20261225-cyez13
type: experiment
schema_version: 1
title: Which portable Linux binaries of saarthi run on a machine without Nix
asks: "which build of the three programs, static on musl or on an old glibc, starts, links, keeps a shell and runs a session on Linux distributions that have no Nix"
found: "static on musl, started by 20 lines of C of ours, does everything on Debian, Ubuntu 20.04, Fedora and Alpine, x86_64 and aarch64 (draft); on glibc 2.28 it does on all but Alpine; musl breaks Go's start and Cedar's stack check, not libghostty-vt"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261016-rq1406, EXP-20261112-rq8kgc]
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261225-eecy1a]] (x86_64), [[RUN-20261225-eedtvr]] (aarch64) and [[RUN-20261225-eedqag]] (the
stack). A fourth candidate came of the second: **D is B, whose constructor also touches a megabyte of the main thread's stack.**

| | A | B | C | D |
|---|---|---|---|---|
| Debian 12 and 13, Ubuntu 20.04, Fedora 45 | does not start | no hub | all | all |
| Alpine 3.25 | does not start | no hub | does not start | all |
| the tailnet | | no hub | joined and linked | joined and linked |

- **P1 holds**: SIGSEGV before `main` in every program on x86_64. On aarch64 one of the three started, by what happened to be in its registers.
- **P2 fails as it was said, twice.** B's programs start, but its hub does not serve: Cedar refuses to work with under 100 KB of stack, and musl says of
  the main thread's only what is mapped, 132 KB. D repairs it. And the change is not a file of Go's replaced, but a constructor of ours in
  C, as Go takes the environment from the same place and has to be given it: about 20 lines, and none of Go's.
- **P3 holds**: libghostty-vt needed its target and nothing else; a shell is left and taken up with its screen.
- **P4 holds**: OpenSSL is the one library built for the target. H6 is not needed for this.
- **P5 holds**: C asks for GLIBC_2.28 at most, and Alpine has no loader for it.
- **P6 holds for C and D, not for B.**
- **P7 holds, and more**: D is not slower than C (4500 to 5300 events a second against 4500 to 4700 on x86_64). The poster may be the
  limit of both, so this says that musl is good enough, not that it is as fast.
- **P8 holds**: 53 MB as `tar.gz` with both, 41 as `tar.zst`.

**By the criteria D is the one to release**: it alone does everything everywhere. C is the way back, should the 20 lines become a burden.

What this rests on for later:
- A test of a static build has to start Go, not only the program: `--version` was right with a Go that never ran.
- The hub's start is a deep place of the main thread. Were `main` of the hub run on a thread of its own, with a stack of a known size, the megabyte
  would not have to be touched; that is a change in `crates/hub`, not made here.

Not tried: an old kernel, as a container has its host's; musl's name lookup on a real network, with mDNS or a user from LDAP, which it does
not know; memory over days; real claude; a real Tailscale tailnet.
