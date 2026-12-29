---
id: EXP-20261229-92dmrt
type: experiment
schema_version: 1
title: Whether a second Claude Code can be held from starting any process, on macOS and on Linux, and still say its commands
asks: Whether a second Claude Code can be held from starting any process, on macOS and on Linux, and still say its commands                # what it asks; with found:, its line in lists
found: "yes on both: a limit of one process on macOS and a seccomp filter on Linux, under which it starts nothing whatever the settings are, and says its commands all the same (draft)"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261229-7p3mmd]
created: 2026-12-29
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
[[EXP-20261229-7p3mmd]] found settings with which a second Claude Code runs nothing of anybody's. A review of what was built on it found two ways past them: three more clouds whose helpers ran, and one wrong value in the person's `skillOverrides`, by which Claude Code drops all of our settings. A list of what to switch off is never whole. Can the system itself keep it from starting a process, so that it holds whatever the settings are, and does the list still come?

## Hypothesis and predictions
Written on 2026-12-29. The review tried macOS already, so H1 is no prediction of mine.
- H1. macOS, `RLIMIT_NPROC` of 1 between fork and exec: with none of our settings nothing is started, and the list is whole but for `/schedule`.
- H2. Linux counts threads there, so the same limit stops Claude Code itself. A seccomp filter that answers `clone` without `CLONE_THREAD`, `fork` and `vfork` with EAGAIN and `clone3` with ENOSYS lets it start its threads, as glibc then takes `clone`. The list comes, on x86_64 and aarch64.
- H3. Under the filter and with none of our settings no trap of a process runs. Claude Code does not end by it, as a hook that cannot be started is an error to it like any other.
- H4. Without our settings a hook that is a web request is still made, on both systems; with them it is not.
- H5. The set that is built, on Linux without any limit, runs nothing in the plain case, as on macOS; `awsAuthRefresh`, `gcpAuthRefresh` and `awsCredentialExport` run with the three clouds that were forgotten.

**What the building rests on**: H2 and H3. If one fails there is no menu for `saarthi run` on Linux.

## Plan
`spikes/58-beside/alone.py` puts the filter on itself and becomes the program. On Linux it runs in a build of nix's, which is a sandbox without a network, on x86_64 and aarch64, with Claude Code 2.1.354 as it is released. The traps are those of the reviewer. The same traps are run again through `saarthi run` once it is built.

## Success criteria
For both systems a table: each way in which something could run, with no limit, with the limit alone, and with the limit and our settings.

## Runs
- [[RUN-20261229-98tjy7]]

## Conclusion
Draft, for the owner to approve. All five predictions held, H1 with one thing otherwise: `/schedule` is missing by the project's `apiKeyHelper` and not by the limit. On Linux Claude Code does start its threads by `clone` when `clone3` is not there.

So the system holds it, and our settings stay for what needs no process: web requests by a hook, metrics, and the search for a cloud.
At each new version of Claude Code: `run.sh traps run` on a Mac and `linux.nix` with `run`, whose limits and settings are the product's own.
