---
id: EXP-20261224-rb1yjt
type: experiment
schema_version: 1
title: "What do keys the node types do at a dialog: does a prompt's Enter allow the call that waits, and what does the registry say in time to stop it?"
asks: "What do keys the node types do at a dialog: does a prompt's Enter allow the call that waits, and what does the registry say in time to stop it?"                # what it asks; with found:, its line in lists
found: 'positive (draft): a prompt of one character, `1`, lets a call run at a permission dialog, and any prompt''s Enter picks a question''s first option; a longer one passes a permission dialog and is sent. The registry says `waiting` within 10 ms of the hook'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-n6p7bs, EXP-20261016-rq1401, EXP-20261209-m72qhj, EXP-20261222-e14df0]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
protocols: []
materials: []
tags: []
---

## Question
A session under `saarthi run` is typed at: a prompt is its text, a second's pause and Enter. [[EXP-20261224-n6p7bs]] has the registry say `waiting` at a
dialog, and the node gave a prompt sent at once no look at it. What does claude do with a prompt typed while a permission dialog or a question waits; with one whose text
came before the dialog and whose Enter comes after it; with the interrupt's keys and a prompt after them; and with what else the node types, Shift+Tab for the mode and
`/model`? And is there a word of the dialog early enough to hold the keys back?

## Hypothesis and predictions
Written before any session was started.
- P1: a prompt typed at a permission dialog allows the call: the letters do nothing, Enter takes the first choice, *Yes*, and the prompt is lost.
- P2: at a question, the same keys pick the first option, and the prompt is lost.
- P3: a prompt whose text went to the box while the turn ran, and whose Enter comes a second later at a dialog that opened in between, allows the call too.
- P4: Escape, the pauses, Ctrl-U, a prompt and Enter refuse the call, end the turn and start the prompt's own.
- P5: Shift+Tab at a permission dialog for Bash does not allow the call.
- P6: while claude's own *Switch model?* waits, the registry says `waiting` too.
- P7: the registry says `waiting` within 50 ms of the PermissionRequest hook, and the hook comes before the dialog can take a key.

Added after the first run, before the second. P1 and P3 were wrong: the text took the box from the dialog and its Enter sent it. So:
- P8: a prompt that begins with a digit is a choice at a permission dialog: `1` allows the call, `2` allows more than it.
- P9: the switch's keys, `/model sonnet`, Enter and 1.5 s later an Enter by itself, allow the call with that last Enter when a permission dialog waits.
- P10: a prompt that begins with `y`, and one of two lines, go to the box as the first did.

Added after the second run, before the third. P8 and P9 were wrong too, P10 right. What is left is a prompt that is one key:
- P11: the prompt `1` allows the call, by its text alone, before the Enter; the Enter then finds an empty box.

Added after the third run, before the fourth. P11 was right.
- P12: a prompt whose text is in the box when a question opens, and whose Enter comes after, picks the question's first option with that Enter.

## Plan
`spikes/26-keys-at-dialog/session.py`, from `spikes/25-registry-at-dialog`: claude 2.1.354 on Haiku under the deployed `saarthi run`, a config directory of its own, the mode `default`, no
tool allowed beforehand; the only tool call is `python3 -c 'print(…)'`. The keys are the node's: text, 1 s, Enter; Escape, 2 s, Ctrl-U, 1 s, text, 1 s, Enter. Whether a call was allowed is its
PostToolUse hook; whether a prompt was sent, its UserPromptSubmit. Two sessions, about 14 turns:
1. *Prompts*: typed at a permission dialog, twice, once held by the hook; at a question; its text before the dialog and its Enter after.
2. *Others*: the interrupt with a prompt at a permission dialog and at a question; Shift+Tab at one; `/model` after a turn, then Escape.
3. *Beginnings* (after the first run): at a permission dialog, prompts that begin with `1`, with `2`, with `y`, and one of two lines; the model switch's keys.
4. *One key* (after the second): the prompt `1` at a permission dialog, twice.
5. *Between* (after the third): the text in the box before a question opens, its Enter after, twice.

## Success criteria
For each kind of key, whether the call ran and whether the prompt was sent. If P1, P2 or P3 holds, the node types nothing at a dialog but an answer to it, and looks again before the Enter.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

[[RUN-20261224-rjrbmd]], [[RUN-20261224-rjrxgs]], [[RUN-20261224-rjs2bj]], [[RUN-20261224-rjs5jd]]

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

**The node types nothing at a dialog but its answer.** Not every prompt does harm there, but some do, and which is claude's to change.

| | predicted | found |
|---|---|---|
| P1 | a prompt allows the call | no: it takes the box, and is sent behind the call |
| P2 | at a question, the first option | yes |
| P3 | text before a permission dialog, Enter after: allows | no: sent |
| P4 | the interrupt refuses, and its prompt goes | yes |
| P5 | Shift+Tab does not allow a Bash call | yes: it does nothing |
| P6 | *Switch model?* is `waiting` | yes, for `dialog open`, which tells it from the others |
| P7 | `waiting` within 50 ms of the hook | yes, 10 |
| P8 | a prompt that begins with a digit is a choice | no |
| P9 | the switch's Enter by itself allows | no |
| P10 | `y…` and two lines go to the box | yes |
| P11 | the prompt `1` allows the call | yes, both times |
| P12 | text before a question, Enter after: first option | once in two: only when the text came as the question opened |

What it means: the node's check is the request it holds, known before the dialog is drawn, and the registry entry, read as it types and 10 ms behind. What is left is a dialog that
opens in the milliseconds between the look and the text; the second between the text and its Enter did no harm once the text was in the box.

Not tried: `2` as a whole prompt, a dialog for an Edit (where Shift+Tab may be a choice), plan mode's, the trust dialog, any claude but 2.1.354.
