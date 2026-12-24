---
id: EXP-20261222-e11h8t
type: experiment
schema_version: 1
title: How much of saarthi's build after a change does crane save, with the dependencies built once for both packages and the tests?
asks: How much of saarthi's build after a change does crane save, with the dependencies built once for both packages and the tests?                # what it asks; with found:, its line in lists
found: 'the packages rebuild 2.5 to 2.8 times faster with crane (58 s, 43 s), but with the tests'' release build the total did not improve (1044 s, 1200 s)'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: inconclusive             # null | positive | negative | inconclusive | infra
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
saarthi's two packages (`saarthi`, `saarthi-hub`) and `checks.workspace` are each a
`buildRustPackage`, so each compiles every dependency again, and a change to one crate
rebuilds all three from scratch. yajna found its rebuild after a change fell from 48 s to
28 s with crane once its release profile had no LTO ([[yajna/EXP-20261218-crmb4p]]).
saarthi's profile already has none. How much does crane save here, after a change to one
crate, with the dependencies built once and shared by both packages and the tests?

## Hypothesis and predictions
H1: with crane, rebuilding both packages and the workspace's tests after a one-line
change to the node takes well under half the time it takes today, because the
dependencies (most of the graph) are not compiled again, three times over.
If H1 is true we expect the crane rebuild under 40 % of today's; if false, within 70 %
of it, and the workspace's own crates dominate the build.

## Plan
1. A script copies a commit's tracked files (or the working tree) to a scratch
   directory, builds `saarthi`, `saarthi-hub` and `checks.workspace` from it (warming
   the store), appends a comment to `crates/node/src/main.rs` and times the rebuild of
   all three.
2. Run it on 470c528 (today's flake) and on the working tree with crane.
3. Same machine (rogue), nothing else building.

## Success criteria
Both rebuild times measured on the same machine, each from a warm store; the crane
build's tests pass and its binaries run (`saarthi --version`).

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft by agent:claude, for the owner to approve.

H1 is false ([[RUN-20261222-e5azs4]]): after a one-line change to the node, rebuilding both
packages and the workspace's tests took 1044 s with today's flake and 1200 s with crane,
one noisy sample each, the three building side by side. crane did what it promises, no
dependency compiled again, but the total is held by the tests' release build (14 to 18
minutes either way). The packages alone, as neusis builds them, are another matter
([[RUN-20261222-h08hq7]]): each rebuilt on its own, `saarthi` took 58 s with crane against
143 s, `saarthi-hub` 43 s against 119 s. So crane is worth keeping for the packages
(every machine's neusis rebuild after a saarthi bump that leaves Cargo.lock alone), and it
drops the hand-kept hash of the yajna-serve pin; it shares nothing with other projects'
Rust builds, its dependencies being saarthi's own. The tests' release build is the lever
left for `checks.workspace`: building it in the dev profile is the next thing to measure. Separately, the run found
`checks.workspace` failing on macOS before any change: the hub's exec tests need a HOME and
a node test lsof, which the check now gets either way.
