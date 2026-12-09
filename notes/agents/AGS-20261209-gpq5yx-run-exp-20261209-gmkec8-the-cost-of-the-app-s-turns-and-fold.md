---
id: AGS-20261209-gpq5yx
type: agent_session
schema_version: 1
title: "Run EXP-20261209-gmkec8: the cost of the app's turns and folded rows from saarthi_core over uniffi"
model: "claude-opus-5-5"
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-09T15:12+00:00
finished: 2026-12-09T15:35+00:00
created_entities: [RUN-20261209-gqgmw3]
edited_entities: [EXP-20261209-gmkec8, PHS-20261209-gmam6v, PRJ-0001]
outcome: done             # done | failed | aborted | pending
created: 2026-12-09
author: agent:claude
---

## Task

The owner: commit the phase plan and start [[EXP-20261209-gmkec8]].

## What happened

- Committed the plan (3dfd350). Created [[RUN-20261209-gqgmw3]] and its script before any
  code, then wrote the spike: `crates/core/src/fold.rs` (a port of `entries`, `turns`,
  `folded` and the app's rows, keys and prompt map, as `fold_rows` and `FoldView`, with a
  seeded synthetic session) and `FoldBench`, a bare `Instrumentation` in the agents
  module's test APK with the Kotlin copied verbatim (no test library needed; the agents
  module names it as its instrumentation runner).
- Chose a real fixture from one of the owner's own long transcripts, kept out of git and
  removed from the emulator after; only user, assistant and system lines, the ones that
  become items.
- First run: the port panicked (an eager `unwrap_or(body[0])`); fixed with a unit case.
  A 67 MB recording as a Java string ran out of memory; the core now reads the file.
- Result: all agree row for row; at 5 000 items a view in the core costs about 1 ms per
  change against the Kotlin's 3 to 8 ms, the whole-list function about 150 ms. Drafted the
  conclusion (positive, `review: pending`), ticked phase item 1.
- Not committed: the spike and the run's record wait for the owner's word; the run's
  `commit` is `unknown` until then.
