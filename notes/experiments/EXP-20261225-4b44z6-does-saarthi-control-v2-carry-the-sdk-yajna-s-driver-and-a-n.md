---
id: EXP-20261225-4b44z6
type: experiment
schema_version: 1
title: Does saarthi.control.v2 carry the SDK, yajna's driver and a node answering for itself
asks: "whether the drafted saarthi.control.v2 carries the SDK's example, yajna's teacher driver and a node that answers for its own sessions, and what each shows to be wrong in it"
found: "positive with gaps (draft): the example is 21 lines, yajna's driver 162, or 239 in its own format; a client changes sides without losing a fact; a node can answer 22 kinds of call once it keeps its turns' ends, says its refusals by kind and tells a second reader"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive            # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261126-f3e5a9, EXP-20261224-mey4tg]
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* On [[RUN-20261225-4jn00q]], which is on the definitions as committed.

- **P1 holds.** 21 lines.
- **P2 holds in part.** 162 lines as this repository's formatter breaks them, and it reads no event; 239 as yajna's
  does (100 columns, its defaults), where the driver of today has 534. Phase C's "under 200" is not met in
  yajna's format. A quarter of the rest is `check`, which says what a start would meet: that belongs in the
  client crate, as any app asks it.
- **P3 does not hold as written.** Every call of 5.7 has its answer in a function that the node has, and none needs
  something of the hub's. But the node lacks three things: an end of a turn, which it forgets once the hub has it,
  and which a stream opened afresh, a `Wait` without a cursor and a fork at the last finished turn all need; a
  second reader of its outbox; and the kind of a refusal, which it gives as words. Each is small, and 5.7 stands.
- **P4 holds**, for a call and at a stream's end, 82 bytes.
- **P5 holds**, begun at either side, with lines and turns' ends falling while the sides change. The stand-in keeps every
  turn's end; a real node has to first (P3).
- **P6 holds.** Changed in the definitions: a watch that begins with ended sessions; the promise that a prompted
  session has been told of as busy (the driver's own guess overwrote the end of a short turn, as yajna's
  does today); what the first event of a stream carries; a filter that cannot be judged is refused;
  `Await` renamed; `Kill` and `Unqueue` say in a field that there was nothing left to do.

Not shown: what a real hub takes to keep `can` right for each watcher, and whether Claude Code holds a session to
`Bounds` through a resume. The second is an experiment of its own, before C2 builds it.
