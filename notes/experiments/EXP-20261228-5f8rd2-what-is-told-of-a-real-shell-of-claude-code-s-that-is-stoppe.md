---
id: EXP-20261228-5f8rd2
type: experiment
schema_version: 1
title: What is told of a real shell of Claude Code's that is stopped through the hub
asks: What is told of a real shell of Claude Code's that is stopped through the hub                # what it asks; with found:, its line in lists
found: "it is gone at once with what it had started, and is told as stopped; the session goes on (draft)"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded            # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261228-39sbs7]
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness, shells]
---

## Question
*Stop it* on a shell in the background was tried with a stand-in for Claude Code alone. What becomes of a real one: is its process gone, and what do the session, the list of its shells and its output say then?

## Hypothesis and predictions
Written before anything was run; from [[EXP-20261228-39sbs7]], where Claude's own tool stopped one.
- P1. The call goes, and the process of the shell is gone within five seconds, what it had started with it.
- P2. The session tells the shell as `stopped`, with when, and no exit code. None is made up from the file, though it may say one.
- P3. The list has the last line that it wrote, and its output ends as Claude leaves the file. What Claude adds there is no line of the shell's own in the list.
- P4. The session itself goes on: it takes the next prompt.
- P5. A second stop of the same shell is an error in words, or nothing, and ends nothing else.

## Plan
The ignored test `a_real_shell_is_stopped` of `crates/hub/tests/tasks.rs`: a hub and a node of its own, the program behind the wrapper that `CLAUDE` names, in the confinement of `spikes/35-pi/confine.sb` with no host but loopback, and the stand-in for the model. macOS.

## Success criteria
P1, P2 and P4 hold. If not it is mended before 0.32.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261228-5fyrdg]]: P1 to P5 hold, and nothing had to be mended. Of a shell under `saarthi run`, at a terminal, nothing is said here: there Claude is asked in words to stop it. Nor of Linux.
