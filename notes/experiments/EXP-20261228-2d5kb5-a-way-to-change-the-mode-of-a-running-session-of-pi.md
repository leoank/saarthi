---
id: EXP-20261228-2d5kb5
type: experiment
schema_version: 1
title: A way to change the mode of a running session of Pi
asks: A way to change the mode of a running session of Pi                # what it asks; with found:, its line in lists
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-eza01j, EXP-20261209-m72qhj]
created: 2026-12-28
author: agent:claude
protocols: []
materials: []
tags: [harness, gate]
---

## Question
"I can't see/select permission mode. It says not know yet. And i can't change it either" (the owner, of a session of Pi, 2026-12-28). The modes of Pi are our extension's, which is told one at the start and keeps it. How can it be told another while the session runs, by the node alone and by nothing that the session itself, its model, its tools or a prompt can do?

## Hypothesis and predictions
Written before anything was run. The way that is tried: the extension keeps a question of its own open at whoever holds Pi's stdin (`ctx.ui.input("saarthi:mode")`), and each change is the answer to it. The first answer is a word that the node makes and that is in no file, no argument and no variable; every later answer has to begin with it.
- P1. A question that stays open for the whole session holds nothing up: turns begin and end, other questions of the gate are asked and answered beside it, an interrupt works, Pi ends as its stdin closes.
- P2. An answer in the middle of a turn changes the mode for the next call of that turn.
- P3. A call that is held can be let go by the extension when the new mode allows it, by a signal of its own, and the turn goes on.
- P4. A prompt that has the shape of an answer, one that begins with `/`, and what the model says are none: they come as `prompt`, or as text, and the mode stays.
- P5. A tool finds the word nowhere that it can read: not in the extension's file, the arguments, the variables or the session's file. **On Linux it may open Pi's stdin by `/proc/<pid>/fd/0`** and write there; without the word that changes no mode.
- P6. The word that `allow` has now is in the extension's file, so a command that runs could answer the calls after it, on Linux. With the new word in its place it cannot. What I am least sure of is whether the write arrives at all.

## Plan
`spikes/51-pi-mode/`: the real Pi with the model that does what a prompt says (`spikes/35-pi/model.py`), confined as before, and a small extension with this one way. P5 and P6 on Linux in the machine of `checks.boxes`.

## Success criteria
P1 to P4 hold: it is built so. If P5 fails in its first half, it is not.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
