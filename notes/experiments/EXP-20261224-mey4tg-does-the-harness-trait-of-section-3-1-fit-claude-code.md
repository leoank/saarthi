---
id: EXP-20261224-mey4tg
type: experiment
schema_version: 1
title: "Does the Harness trait of section 3.1 fit Claude Code, with the node's and the hub's suites as the judge?"
asks: "with everything that knows Claude Code behind a `Harness` trait, do the node's and the hub's suites pass unchanged, what does not fit the trait as drafted, and which of its methods could only Claude Code implement"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-j0e9jr, EXP-20261224-k2gsd2, EXP-20261224-g67txn, EXP-20261222-e14df0, EXP-20261209-m72qv9]
created: 2026-12-24
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
EXP-B2 of `docs/cleanup-plan.md` (phase B item 2; section 3.1). With a `crates/harness` that holds what is Claude Code's, and
one `SessionControl` in three kinds in place of `link::act`'s ladders, do the node and the hub pass their suites with
no test changed? Where does the trait as drafted not fit, and what shape does? And would the shape that fits Claude Code
hold for Pi's RPC, Codex's app-server and ACP (Appendix A.4, on paper)?

## Hypothesis and predictions
Written before any code of the spike, after reading the node, the core's `conversation.rs` and the trait. From the plan:
- P1: `link::act` loses its ladders with no test changed; both suites pass.
- P2: two things do not fit cleanly, the model switch typed at a terminal with its settings restore and background tasks read
  from three sources; they need `keys()` and a `Task` fact.

The agent's own:
- P3: P2 names too few. These do not fit as drafted either, each seen by reading:
  - `discover(config_dir)`, `keys()` for an open question and the suggested prompt each read a file, in a crate with no IO;
  - `decision(d)` cannot answer a question: the hook's reply is the tool's input with the answers in it;
  - `Driver::encode` gives lines and no way to know their `Reply`, and `decode` cannot send (the context asked for after each
    turn; ACP's handshake);
  - a bare session's prompt, over its messaging socket, has no method;
  - `facts(record, state)` cannot say a turn's end: it takes a hook, the registry and time besides the lines;
  - where the records are is asked of `Observer`, and a spawned session has records too;
  - `caps()` takes nothing, and what can be done differs by how the session was started.
- P4: a `Task` upsert is not enough: the Stop hook and the stream give the whole list, and a task left out of it has ended.
- P5: `restore` works line by line but for one thing, the memory's old name, which is in the recorded prompt, on a
  line after some that name it.
- P6: over rogue's own transcripts `facts()` gives the core's items for every session.
- P7: the end-of-turn rule as a machine with no clock of its own, fed the recorded arrivals of [[RUN-20261224-j8mwnp]], ends
  each of the 107 turns once and after its last item.
- P8: on paper, at most two methods are Claude Code's alone, the messaging socket and the settings put back after typed keys;
  ACP and Codex need one the draft lacks, since their agent names the session and not the caller.

## Plan
A clone of this repository in the scratch directory, with a target directory of its own. v1's protos stay; facts are not sent.
The riskiest first: what may not fit is built before what is only moved.
1. The suites on the clone as it is, as the baseline.
2. `crates/harness`, no IO and no tokio: the trait, `claude/`. The node on it, by `SessionControl` with `Spawned`, `Wrapped` and
   `Bare`, one part at a time with the node's tests between: the stream, hooks and decisions, keys, tasks, restore, records.
3. `facts()` against the core's own items, on rogue's transcripts, counts only; the turn rule against the recorded arrivals.
4. A gate from a stream through the same `Pending` as one from a hook, with a made driver, as Claude Code has none in use.
5. The whole workspace's suite. The tests' text compared with the baseline's.
6. The trait against Pi, Codex and ACP on paper, method by method.

Not covered: any client or the hub on facts; a real claude; sending facts; moving the parts that only move.

## Success criteria
The node's and the hub's suites pass on the spike, no test changed. A part that fits only with a method no other harness could
implement is named as such.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
