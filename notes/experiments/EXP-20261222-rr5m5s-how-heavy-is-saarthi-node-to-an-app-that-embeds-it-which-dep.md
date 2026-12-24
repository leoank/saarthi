---
id: EXP-20261222-rr5m5s
type: experiment
schema_version: 1
title: How heavy is saarthi-node to an app that embeds it, which dependencies make it so, and how light does it get with them behind cargo features?
asks: how heavy saarthi-node is to an app that embeds it, what makes it so, and how light it gets with those parts behind cargo features
found: 'without its optional parts the node is 131 crates and a 10 MB app instead of 244 and 46 MB, needs no native library and still runs a session; libtailscale is 22 MB of it, yajna-serve 10'
project: PRJ-0001
status: concluded
outcome: positive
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
An app embeds a node with `saarthi_node::node` ([ADR-0080](../../docs/decisions/ADR-0080-the-node-as-a-library.md)),
and gets the daemon's whole dependency set with it: yajna-serve (a session's changes),
libghostty-vt (the shell holder's screen), libtailscale (a tailnet identity), and smaller
ones nobody named. An embedded node serves no shells and polls no usage. What does the crate
cost such an app in crates, build time, binary size and libraries it must provide? Which
dependencies account for that? With them behind cargo features, what is left, and does a node
without them still run a session?

## Hypothesis and predictions
- H1: libtailscale (a Go archive) is most of the binary, and yajna-serve and the sandbox's
  mxc-sdk most of the crates that can go. If true, an app without the optional parts is under
  half the size and builds under two thirds of the crates; if false, what is left (tonic,
  axum, tokio) is the bulk and features buy little.
- H2: reqwest, and with it rustls and ring, serves only the usage poll and a sandboxed
  profile's own token, so it can go too. If false, a session under a hub token fails or the
  crate does not compile without it.
- H3: without the features an app needs neither `LIBGHOSTTY_VT` nor `LIBTAILSCALE_LIB_DIR`
  to build, and cargo fetches no yajna. If false, the features are for the linker only and
  an app outside the flake still cannot build it.

## Plan
1. An app outside the workspace: `crates/node/examples/app.rs` (an embedded node and a hub
   client in one process) as a package of its own in a temporary directory, depending on the
   crate by git from a one-commit copy of the tree, with its own lock file, target directory
   and cargo git cache, so what cargo fetches is seen.
2. Before: the crate as it is. The build without the two libraries' variables (does it
   build at all?), then with them: crates compiled, release build time, binary size as built
   and stripped.
3. After: the crate with a feature per part, the same measures for no features, for each
   feature alone and for all of them.
4. The app built without features runs a job end to end against a hub on loopback, with a
   script standing in for `claude`, as `crates/hub/tests/example_app.rs` does.

## Success criteria
The measures before and after on one machine; the light app built with no libraries set; its
job's reply collected from the hub.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft by agent:claude, for the owner to approve.

All three hypotheses hold. As it was ([[RUN-20261222-rr5m88]]) the crate brought an app 244
crates and 46.4 MB, and did not build without libtailscale and libghostty-vt. With its parts
behind features and none on ([[RUN-20261222-rvq3c7]]) it is 131 crates and 10.0 MB (7.2
stripped), needs neither library, fetches no yajna, and an app built so ran a session end to
end against a hub. libtailscale is the largest part of the binary (22 MB), yajna-serve next
(10 MB); the sandbox brings the most crates (72) and little size; libghostty-vt costs only
having to be there. reqwest and rustls served only the usage poll and a sandboxed profile's
own token, and go with them. The cold build is a third faster (25 s against 38, one sample).
Decided on it: ADR-0094.
