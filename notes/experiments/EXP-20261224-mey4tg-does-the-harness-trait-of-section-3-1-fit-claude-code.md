---
id: EXP-20261224-mey4tg
type: experiment
schema_version: 1
title: "Does the Harness trait of section 3.1 fit Claude Code, with the node's and the hub's suites as the judge?"
asks: "with everything that knows Claude Code behind a `Harness` trait, do the node's and the hub's suites pass unchanged, what does not fit the trait as drafted, and which of its methods could only Claude Code implement"
found: 'positive (draft): both suites pass with no test changed, 294 of 294, and 11 new; the trait fits after eleven changes, nine more than the plan foresaw; one method, the messaging socket''s, is Claude Code''s alone'
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-j0e9jr, EXP-20261224-k2gsd2, EXP-20261224-g67txn, EXP-20261222-e14df0, EXP-20261209-m72qv9]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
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

[[RUN-20261224-n1wbjh]]: the suites, and what was changed. [[RUN-20261224-n1x07t]]: the facts, the turns and a restore over recorded data.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

**The trait fits Claude Code, after changes.** The plan's criterion is met: every test of the node, the hub and the rest passes on the spike, none
changed. ADR-0100 has the trait as it ended.

| | predicted | found |
|---|---|---|
| P1 | `act` loses its ladders, no test changed | yes: 206 lines to 136; three kinds of `SessionControl`. 16 private functions tests call are kept as stand-ins |
| P2 | two things do not fit: the model switch, background tasks | both, and nine more |
| P3 | seven more, by reading | all seven, and two only by building: a driver has to know its launch, and `restore` takes lines pushed in, as they come from an async stream |
| P4 | a `Task` upsert is not enough | yes: starts, ends and whole lists |
| P5 | `restore` needs one thing that is not in the line at hand | yes, the memory's old name: 15 of 110 transcripts. It goes when the place says it |
| P6 | the core's items for every session | all 102,593 |
| P7 | the turn rule as a machine without a clock places all 107 | yes, once the registry is told to it at every scan |
| P8 | at most two methods are Claude Code's alone; ACP and Codex need one more | one, the messaging socket (`letter`); they need three: `open`, `Say` and `Ready` with their name for the session |

**How the hard parts ended**
- *A model switch typed at a terminal*: the keys and pauses are data, and with them the file they change and a pure function that puts it back.
- *A turn's end*: no source knows it. Each says a mark, and one machine, no harness's, makes turns of them in the session's tailer, where the lines
  are read, so that what outruns them waits for them.
- *A gate*, from a hook, a stream or the node's question tool, is one type in and one decision out; who opened it encodes the answer.
- *An account switch* asks nothing of a harness. *Usage* from four places is a fact of a line, two of the stream, and the relay's, which is the
  provider's and not the harness's.
- *Files* a harness wants read it asks of the node, so the crate has no IO and the hub can link it.

**What it means for the build**: items 6 and 7 can start from the patch. The registry's word while a dialog waits at the terminal has to be looked at before the
turn rule is built (rule 3 of ADR-0101 would end such a turn if it says `idle`).

Not covered: a real claude on the spike, Linux, the hub or a client on facts, a real Pi, Codex or ACP agent. P8 rests on the plan's Appendix A.4 and
on what the agent knows of those protocols, whose documents were not read again. The parsing in `facts.rs` is the core's own, moved, so P6 tests the facts' shape and not that parsing.
