---
id: EXP-20261225-e3a6d1
type: experiment
schema_version: 1
title: Does the node's question tool reach a session begun at a terminal and resumed by the node
asks: "whether the prompt that tells of the node's question tool reaches a session begun at a terminal and resumed headless, and whether the session asks through the tool without it"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-5g9x6m, EXP-20261016-rq1404]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
A headless session has no `AskUserQuestion`, so the node gives each one it starts a tool of its own and tells of it
with `--append-system-prompt` (ADR-0061). [[EXP-20261225-5g9x6m]] found that claude sends a session the prompt it
recorded at its start and ignores one given later, for sessions begun with `-p`. A session begun at a terminal has
`AskUserQuestion` and is told of that. Resumed by the node, does it hear of the node's tool, and if not, does it ask
through it all the same, or in plain text, which no client shows as a question? The answer says whether `Bounds` in
step 9 of the plan has to mend this with it.

## Hypothesis and predictions
Written before any session. claude as deployed, haiku, through the deployed `saarthi run`; the first turn at a PTY, the
others `-p --resume` on copies of it, with a stand-in for the node's MCP server that says of the tool what the node's does.
- P1. The transcript of the terminal session has a `prompt_snapshot`, and a resume with the node's flags sends a
  request without the added prompt.
- P2. The tool is offered all the same, and a session asked to let the person choose calls it in at least two of
  three resumes without having heard of it: its description says when to use it, and `AskUserQuestion` is not there.
- P3. With the recorded prompt left out of the transcript the added one is sent, and the tool is called in three of three.

## Plan
`spikes/35-question-tool/run-1.py`: one session at a PTY, whose only turn says "ok"; then a resume of a copy of it for
each case, three times each: *today* (the node's flags), *dropped* (the same, the recorded prompt left out), and
*tool alone* (no added prompt). Asked: to help choose a colour, asking first. Read from the calls made, and from
the request that claude records, not from what it says. At most 12 turns.

## Success criteria
P1 and P2 hold: nothing is to be mended, and the node goes on as it is. If P1 holds and P2 fails, a session begun at a terminal
has its recorded prompt left out at its first resume by the node, when P3 holds, at the price of its prompt cache. If P1
fails there is no question.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
