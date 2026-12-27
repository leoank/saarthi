---
id: EXP-20261224-t30xka
type: experiment
schema_version: 1
title: Does claude's registry say that a question waits from the first key of an answer to its last, over several questions?
asks: Does claude's registry say that a question waits from the first key of an answer to its last, over several questions?                # what it asks; with found:, its line in lists
found: 'positive (draft): yes, without a gap, so the look before each key does not stop an answer half typed; a question by itself is over at its digit'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261216-qbhtsh]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
protocols: []
materials: []
tags: []
---

## Question
The node types a question's answer key by key, 0.4 s apart, and from T10 of the review of 0.29.1 on looks before each: claude's registry must say `waiting` for `input needed`,
within 200 ms, and the transcript have no result of the call. Does the registry say so without a gap from the first key to the last when the dialog has several questions, a
multi-select, or words of one's own? A gap longer than the look would stop an answer half typed.

## Hypothesis and predictions
Written before any session was started.
- P1: with two questions, one of them a multi-select, the registry says `waiting`, `input needed` from the dialog to the last Enter, with no other word between.
- P2: the same with words of one's own (the last option's number, the words, Enter).
- P3: a question by itself takes its pick at the digit, and its result is in the transcript before 400 ms are over.

## Plan
`spikes/27-answer-keys/run-1.sh`, from main's `spikes/26-keys-at-dialog`: claude 2.1.354 on Haiku under the deployed `saarthi run`, a config directory of its own, three turns: two questions answered
as the node's keys do (`2`, `1`, `3`, right, Enter), the same with own words for the first, one question by itself (`1`, then nothing). The registry entry is read every 10 ms and each
change stamped.

## Success criteria
P1 and P2 hold: no other status between the first key and the last. If there is a gap, its length, and the look is made longer than it or taken from the transcript alone.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

[[RUN-20261224-t3mg23]]

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve. P1, P2 and P3 hold, one try each. The look before each key stays as it is. The Enter that hands several answers in has nothing to
do after one question by itself, and is not typed then.

Not tried: more than two questions, a person moving in the dialog meanwhile, any claude but 2.1.354.
