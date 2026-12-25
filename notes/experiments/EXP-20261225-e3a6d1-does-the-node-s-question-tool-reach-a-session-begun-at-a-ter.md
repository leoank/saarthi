---
id: EXP-20261225-e3a6d1
type: experiment
schema_version: 1
title: Does the node's question tool reach a session begun at a terminal and resumed by the node
asks: "whether the prompt that tells of the node's question tool reaches a session begun at a terminal and resumed headless, and whether the session asks through the tool without it"
found: "no (draft): claude sends such a session the prompt recorded at the terminal and not the one added at the resume, and it asks in plain text; with the recorded prompt left out it is told and asks through the tool"
project: PRJ-0001
status: concluded
outcome: negative          # null | positive | negative | inconclusive | infra
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261225-e4a44e]].

- **P1 holds.** The terminal session's transcript has its prompt recorded, and none of the six resumes that kept it sent the
  added one.
- **P2 fails.** The tool was offered in all of them and never looked for: the model called `AskUserQuestion`, which the
  recorded prompt speaks of, was told that there is no such tool, and asked in plain text, 3 of 3 with the node's flags
  and 3 of 3 without the added prompt. No client shows that as a question, and nobody is told that one waits.
- **P3 holds.** With the `prompt_snapshot` lines left out the added prompt was sent, and the tool was loaded and called, 3 of 3.

So the defect is real: a session begun at a terminal and gone on with from a phone cannot put a question today. By the criteria, the
node leaves the recorded prompt out when it resumes a session whose recorded prompt is not one that the node added to,
once, at the price of that session's prompt cache. The same takes a `Bounds` prompt to such a session.

Not tried: a session that goes back to a terminal after that, which has no `AskUserQuestion` prompt recorded then but
the node's.
