---
id: EXP-20261226-7e2y5h
type: experiment
schema_version: 1
title: How long does Claude Code wait for an answer that does not begin
asks: "how long claude keeps a request open that gets no word back, what it does then, and what the person sees meanwhile"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-qemdsq]
created: 2026-12-26
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
Near the end of a quota requests are to take turns (ADR-0111, 4): one that finds no room but for those under way waits at the hub's relay, with nothing sent back. How long may that last before Claude Code gives the request up, what does it do then, and what does somebody at a terminal see until then?

## Hypothesis and predictions
Written before any request was held. Known: ADR-0051 found that a hub gone in the middle of an answer for up to 90 s costs one retried request, and some 145 s an API error; that was after an answer had begun. Its client library waits ten minutes by default, as far as I know of it.
- P1. A request that gets no byte is given up after 600 s, within 10 s, headless and at a terminal.
- P2. It is then sent again by itself, and not shown as an error at once.
- P3. One held for four minutes and then answered ends its turn as any other, with one request in all.
- P4. A terminal shows the spinner with its running time all along and no word of what it waits for.

Added on 2026-12-26 after the first run and before the second, as the owner takes turns only where the session shows that it waits:
- P5. The second request has the same body as the first, byte for byte.
- P6. Claude sets the terminal's title itself, at the start of a turn and again and again while it works. So a title that somebody else sets once is written over within seconds, and one that is to stay has to be set after each of claude's.

## Plan
`spikes/39-refusal/case.py` with a new way, `held<seconds>`: the stand-in takes the main session's request and sends nothing for so long, then answers. In the same sandbox, with no login and no request that leaves the machine. Four sessions of the installed program: `held240` and `held3000`, headless and at a terminal; the last two are followed for 25 minutes.

Then one more session at a terminal, `held200`, with the title sequences (OSC 0 and 2) noted as they come and a hash of each request's body.

## Success criteria
Waiting is good enough when a wait of two minutes ends as if nothing had been, and what is given up is asked for again by itself. Otherwise the hub has to answer before claude gives up, or must not let anybody wait.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
