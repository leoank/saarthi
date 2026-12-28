---
id: EXP-20261228-0230a4
type: experiment
schema_version: 1
title: What do Pi, Claude Code and Codex tell while their model does not answer
asks: "what do the streams of Pi, Claude Code and Codex say while the model's server is silent, goes away midway, or refuses for a time?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261227-ta95ky, EXP-20261225-eza01j]
created: 2026-12-28
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
In [[RUN-20261228-006wpr]] a session of Pi was busy for 84 s with nothing said, as the model's server had been started anew under its request. Whoever looks sees a session that works. What do the three agents tell on the streams that saarthi reads, while

- (a) a server takes the request and says nothing, at all or after its first event;
- (b) it goes away: before a word, in the middle of an answer, or altogether;
- (c) it answers 429 or 529, for a time or for good, and they try again?

And in a turn where all is well: what tells that the model is answering, when the answer is a long one? Without that a long answer cannot be told from none.

## Hypothesis and predictions
Written on 2026-12-28 before any was run. Pi 1.11.0, Claude Code 2.1.354, Codex 0.180.0.

- H1. (a) None of the three says anything within a minute and a half. Each has a limit of its own after which it tries again: Codex five minutes by its pages (`stream_idle_timeout_ms`), the others ten or none.
- H2. (b), (c) with Pi: `auto_retry_start` with the attempt, the most, the wait and the words of the error, after each failure; `auto_retry_end` once it goes well or is given up.
- H3. (b), (c) with Claude Code: a line of `system` with the subtype `api_retry`, with the attempt, the wait and the status, for each; for a stream that is cut as well.
- H4. (b), (c) with Codex: a notification `error` with `willRetry: true` and *Reconnecting… 1/5*; for a 429 it does not try again and the turn ends.
- H5. A long answer that comes piece by piece: Pi (`message_update`) and Codex (`item/agentMessage/delta`) say each piece; Claude Code, as we start it, says nothing before the message is whole, so there it looks like (a). `--include-partial-messages` would change that.
- H6. A server that dies closes its connections, so what was seen on spirit is (a) and not (b): something between them kept the connection. **What I am least sure of.**

**What the building rests on**: that no answer can be told from a long one by what the stream says. If H5 is worse than said, for one of the three, the line can only be *nothing heard for*, and not *no answer*.

## Plan
`spikes/49-no-answer/quiet.py`: each agent by itself as the node starts it, confined, with a home of its own, and the stand-in model of `spikes/35-pi` behind a door that does the above to the first requests. All lines of the stream with their times. The silent cases for 100 s, one of each for 15 minutes.

## Success criteria
For each agent and case, the lines that came and when, beside the time at which the server had or had not answered.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
