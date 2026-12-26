---
id: EXP-20261226-7e2y5h
type: experiment
schema_version: 1
title: How long does Claude Code wait for an answer that does not begin
asks: "how long claude keeps a request open that gets no word back, what it does then, and what the person sees meanwhile"
found: "mixed (draft): three minutes and not ten, then once more by itself for ten; after both the turn ends with an error that blames the network; the second request is the first word for word, and claude's title, set anew every second, can carry what it waits for"
project: PRJ-0001
status: concluded
outcome: positive
review: pending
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
*A draft, for the owner to approve.* From five sessions of Claude Code 2.1.354. **Requests may take turns, if the hub answers within ten minutes and says itself what is waited for.**

- **P1 fails**: the first byte is waited for 182 s and not 600.
- **P2 holds**: it is sent again within a second, with 599 s this time. Nothing is shown of that at the terminal; headless there is an `api_retry`.
- **P3 fails in its count**: held for four minutes the turn ends as any other, with two requests and not one. For the hub the first is a caller that hung up.
- **P4 holds**: only the spinner with its time.
- **P5 holds**: the same body, byte for byte. So the second can be given the first one's place.
- **P6 holds**: a title every second while it works.
- After both are given up the turn ends with *No response from API (waited 3m, then 10m on the retry). If a proxy or gateway on your network holds responses …*, 13 minutes after it began. That would send people to look at their network, so the hub refuses a request that has waited nine and a half minutes, with its own words.

**Not tested**: an answer that has begun and then stands still; other versions of Claude Code; what tmux and each terminal show of a title; claude with its titles switched off.
