---
id: AGS-20261222-rr5mvw
type: agent_session
schema_version: 1
title: "Embed the node in an app without yajna-serve, libghostty or libtailscale: cargo features for its heavy parts"
model: claude-opus-5-6
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-22T22:31+00:00
finished: 2026-12-22T22:42+00:00
created_entities: [EXP-20261222-rr5m5s, RUN-20261222-rr5m88, RUN-20261222-rvq3c7]
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-22
author: agent:claude
---

## Task

The owner is embedding `saarthi-node` in an app and finds it too heavy: it brings yajna-serve,
libghostty and libtailscale. Make each optional, and what an app takes very light.

## What happened

- Measured from an app outside the workspace ([[EXP-20261222-rr5m5s]]): 244 crates and 46 MB
  before, 131 and 10 MB with no features, which still runs a session against a hub.
- Built as ADR-0094: features `tailnet`, `changes`, `sandbox` and `shells`, all in the default
  `daemon`. Beyond the three the owner named, the sandbox, the usage poll, clap and the log
  subscriber can be left out too.
- Decided without asking: the daemon's set stays the default, so an app writes
  `default-features = false`; `node::Hub` is `#[non_exhaustive]`.
- The shell holder moved to `shells/holder.rs`; the node's client of it is not behind a feature.
- `a_wrapper_says_hello_again_to_a_restarted_daemon` (crates/cli/tests/run.rs) failed once with
  the suite's groups run at once, and passed 6 of 6 alone: it rebinds a socket whose old
  descriptor a child forked by another test can still hold. Not touched here.
