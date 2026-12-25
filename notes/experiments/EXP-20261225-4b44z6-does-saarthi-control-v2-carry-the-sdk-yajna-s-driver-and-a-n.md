---
id: EXP-20261225-4b44z6
type: experiment
schema_version: 1
title: Does saarthi.control.v2 carry the SDK, yajna's driver and a node answering for itself
asks: "whether the drafted saarthi.control.v2 carries the SDK's example, yajna's teacher driver and a node that answers for its own sessions, and what each shows to be wrong in it"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261126-f3e5a9, EXP-20261224-mey4tg]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [api]
---

## Question
C1 of `docs/cleanup-plan.md` decides the client API before anything serves it (ADR-0103). Three users of it
are known: the SDK's example of the plan's section 4, yajna's driver (`learn/driver/saarthi.rs`, 642 lines on
v1), and the node answering for its own sessions while the hub is away (section 5.7). Written against the
generated types, do they fit, and what do they show to be wrong?

## Hypothesis and predictions
Written after the first draft of the definitions and before any of the three.
- P1. The example (connect, start with a label, wait, follow, send, interrupt, watch, allow) is under 30
  lines, `main` and imports included.
- P2. yajna's driver, every method of its trait kept, is under 200 lines without its tests, and reads no
  event of a session.
- P3. Of the calls section 5.7 gives the node, each can be answered from what the node holds today, the
  names of whose functions can be written beside it; none needs something only the hub has.
- P4. A refusal's typed detail comes through tonic whole, from a call and at the end of a stream.
- P5. A client that follows a session from the hub to the node and back, by the cursor alone, ends with the
  same items as one that never changed sides.
- P6. At least two fields or calls of the draft turn out wrong or missing. (If none does, the sketches were
  written to fit.)

## Plan
1. The draft of `crates/proto/proto/saarthi/control/v2/`, generated.
2. `spikes/29-control-v2`, a crate of its own on the generated types: a small SDK with the example, the
   driver, and a `LocalControl` over a node made up of the state a real one holds; a stand-in hub.
3. A run that starts both ends on loopback, puts the example and the driver through them, and counts lines.
4. What was wrong is changed in the definitions, the run made again, and each change told in the ADR.

## Success criteria
P1 to P5 hold on the definitions as committed. Where P3 or P5 fails, the plan's 5.7 rests on something
that is not so: stop and say it.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
