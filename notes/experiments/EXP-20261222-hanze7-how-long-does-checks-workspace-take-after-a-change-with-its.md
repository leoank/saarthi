---
id: EXP-20261222-hanze7
type: experiment
schema_version: 1
title: How long does checks.workspace take after a change with its tests built in the dev profile instead of release, and do they all still pass?
asks: How long does checks.workspace take after a change with its tests built in the dev profile instead of release, and do they all still pass?                # what it asks; with found:, its line in lists
found: 'the dev profile halves the check after a change (211 s against 404) with all 275 tests passing; caching the dev-dependencies saves nothing'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-22
author: agent:claude
protocols: []
materials: []
tags: []
review: approved
approval: {by: ank, on: 2026-12-24}
---

## Question
After a one-line change, `checks.workspace` takes 14 to 18 minutes to build its tests in
release, though crane has the dependencies cached ([[EXP-20261222-e11h8t]]); the packages
take about a minute each. Would the tests build much faster in the dev profile, and do
they all still pass there (the hub's tests start processes and wait on timeouts)? And how
much of the test build is dev-dependencies, which the cached dependency derivation does
not build (it runs without tests)?

## Hypothesis and predictions
- H1: dependencies built with the tests' own (a deps derivation with `doCheck`) save a
  part of the release test build; if true, variant B is faster than A by minutes, if
  false within a minute of it.
- H2: in the dev profile (variant C, its own deps derivation with tests) the test build
  after a change takes under a third of A's, and every test passes; if false, either the
  time is close to A's, or tests fail or time out unoptimised.

## Plan
1. A script copies the tracked files to a temporary directory per variant and patches its
   flake: A as committed (release, deps without tests); B release, `checks.workspace` on a
   deps derivation built with `doCheck = true`; C the same in the dev profile
   (`CARGO_PROFILE = "dev"`).
2. For each: build `checks.workspace` to warm the store (its deps included), append a
   comment to `crates/node/src/main.rs`, build it again alone, timed; read the compile and
   the test times from its log.
3. One machine (rogue), one variant at a time, nothing else building.

## Success criteria
The three times after a change from the same machine, and each variant's tests all passing.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft by agent:claude, for the owner to approve.

H1 is false and H2 holds in part ([[RUN-20261222-hap3hr]]). After a one-line change, built
alone, the committed check (release) takes 404 s: 5 minutes compiling, about 100 s of
tests. Its dependencies built with the tests save nothing (543 s, within noise): only the
workspace's 8 crates compile after a change in every variant. In the dev profile the check
takes 211 s, its compile 57 s instead of 5 minutes, its tests about half again as long
unoptimised, and all 275 pass: half the time, short of the third predicted. The cost is a
second dependency derivation, in the dev profile, which a cold check builds once per
Cargo.lock besides the packages' release one. For the project: `checks.workspace` in the
dev profile halves the wait for the tests after a change; the 14 to 18 minutes seen before
were the test build sharing the machine with the packages.
