---
id: EXP-20261216-qbhtsh
type: experiment
schema_version: 1
title: How does Claude Code's AskUserQuestion dialog take keys, so a wrapper can answer it by typing?
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-16
author: agent:claude
protocols: []
materials: []
tags: []
review: approved
approval: {by: ank, on: 2026-12-24, in: REV-20261214-rkgzms}
asks: How does Claude Code's AskUserQuestion dialog take keys, so a wrapper can answer it by typing
found: 'positive (draft): numbers pick and tick, → moves on from a multi-select, the last option takes typed words, Enter on Submit'
---

## Question
Once the node's hold on a question's hook has ended, Claude Code waits on its own dialog in
the terminal, and only keys typed there answer it (phase [[PHS-20261214-rk9bm8]] item 27).
For a session under `saarthi run` the wrapper can type into the terminal. Which keys pick an
option, tick options of a multi-select, move between questions, type an answer of one's own
and submit, so a client's answer can be turned into keys that give exactly that answer?

## Hypothesis and predictions
- H1: a number picks that option (and moves on in a single-select), space or a number ticks
  in a multi-select, Tab or → moves to the next question, Enter submits, and the last option
  ("Type something") takes text then Enter. Then the transcript's answer names exactly the
  options keyed, and a sequence can be built from (question, picks) pairs.
- If a number only moves the cursor, or a review screen comes after the last question, the
  sequence needs arrows and a final confirm; the run shows which.

## Plan
1. Run Claude Code (haiku) interactively under `saarthi run --claude-token mrclmb` inside a
   scripted pseudo-terminal; prompt it to ask two questions with AskUserQuestion: a
   single-select (Apple, Banana, Cherry) and a multi-select (Red, Green, Blue).
2. Drive the dialog with keys, a screen capture after each, in rounds: first exploring what
   one key does, then a full answer (Banana; Red and Blue), then an answer of one's own.
3. Read each round's answer from the transcript's `tool_result`.

## Success criteria
A key sequence that, from the dialog as it opens, gives a chosen answer (single, multi and
own words) every time, read back from the transcript; and what the dialog shows while it
waits, so the wrapper can tell it is there.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-16), for the owner to approve. H1 holds, with one difference:
Enter does not move on from a multi-select (it toggles), → does. From the dialog as it opens,
for each question in order: a single-select's picked option is its number, which moves on; an
answer in one's own words is the last option's number, the text and Enter, which moves on; a
multi-select's picks are their numbers, then →. After the last question the Submit tab is
reached and Enter submits. Both rounds' answers came back exactly as keyed. So a wrapper can
answer from a client's (question, picks) pairs. Untried and so refused by the node for now:
own words on a multi-select, and options past nine. The sequence assumes nobody has moved in
the dialog at the terminal.
