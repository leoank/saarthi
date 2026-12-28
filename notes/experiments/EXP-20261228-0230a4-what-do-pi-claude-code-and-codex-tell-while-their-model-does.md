---
id: EXP-20261228-0230a4
type: experiment
schema_version: 1
title: What do Pi, Claude Code and Codex tell while their model does not answer
asks: "what do the streams of Pi, Claude Code and Codex say while the model's server is silent, goes away midway, or refuses for a time?"
found: "failures that are tried again are told; silence is told by none of the three for five minutes, and by Codex for fifteen not; a long answer and a thought can be told from silence, a long prompt that is read cannot, but of Claude Code (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261227-ta95ky, EXP-20261225-eza01j]
created: 2026-12-28
author: agent:claude
review: pending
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

### Beside it: what looks the same and is no silence
Written on 2026-12-28, after the first cases and before these two were run. A model may read a long prompt for more than a minute before its first word, and may think for minutes and show none of it. A server says so to its client, if at all, with pings or comments in the stream.

- H9. None of the three hands on such a sign: while a prompt is read the stream is as silent as in (a). So a minute is too short for *nothing came yet*, whoever is asked.
- H10. A thought that is announced is told by Codex (`item/started`, *reasoning*) and, with the partial messages, by Claude Code, and then nothing for as long as it lasts. (The real Claude tells of `thinking_tokens` as it thinks: `notes/experiments/EXP-20261016-rq1401/run3-headless/stream.jsonl`, of October. The stand-in cannot show that.)

### Beside it: what Pi says when it has not what it needs
Written on 2026-12-28, before it was tried, for the start in a sandbox that failed on spirit. A sandbox has of `~/.pi/agent` what the profile names in `pi_files`, and nothing else.

- H7. With nothing of the person's, Pi ends at once for a model that is named, with words of its own on its error output (*ambiguous*, *Use /login*), and starts for none that is named; then the first prompt is refused with words of a key or a model. For a provider that it knows (`openai/…`) it starts, and says at the prompt that there is no key.
- H8. With `models.json` lent and an address that cannot be reached it starts, tries again a few times, and the turn ends with *Connection error*, which names neither the address nor the sandbox.

## Plan
`spikes/49-no-answer/quiet.py`: each agent by itself as the node starts it, confined, with a home of its own, and the stand-in model of `spikes/35-pi` behind a door that does the above to the first requests. All lines of the stream with their times. The silent cases for 100 s, one of each for 15 minutes.

## Success criteria
For each agent and case, the lines that came and when, beside the time at which the server had or had not answered.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft, on [[RUN-20261228-040tf1]]. macOS, a stand-in model, no login. No real model was asked.

| | Pi 1.11.0 | Claude Code 2.1.354 | Codex 0.180.0 |
|---|---|---|---|
| nothing comes | silent; after 300 s it hangs up and tries again, and says that | the same, after 304 s | **silent for all of the 15 minutes, and it does not hang up** |
| nothing more comes, after the first words | the same, 300 s after the last | hangs up after 300 s and asks again, and says so of the second time alone | hangs up after 300 s, and says it |
| a failure that is tried again | `auto_retry_start` with the words, up to 3 | `system/api_retry` with the status, up to 10 in about 4 minutes | `error`, `willRetry`, up to 5; **of the first try, and of a 529, nothing** |
| a 429 | tried 3 more times, 14 s | tried again as any other | the turn ends at once |
| an answer under way | each piece | nothing until it is whole; each piece with `--include-partial-messages` | each piece |
| the request was taken, no word yet (a long prompt) | `message_start` when the headers come | the server's `ping`, about every 20 s, with the partial messages | nothing |
| a thought that is not shown | (its provider did not have one here) | `message_start`, then the pings; the real one tells `thinking_tokens` | `item/started` of the reasoning, then nothing |

- H1 in part: nothing within a minute and a half, but Pi and Claude Code give up after five minutes and not ten, and Codex after five only once a server has begun to answer. **So the 84 s on spirit would have ended by themselves after 300**, and with Codex they may never have.
- H2, H3 held. H4 held but for the first try, of which Codex says nothing.
- H5 held: without the partial messages no answer cannot be told from a long one.
- H6 is not settled: here a server that goes closes its connections, and all three see it at once. What held the connection on spirit is not known.
- H7, H8 held. For a model of one that many providers have the word is *ambiguous*, and else *not found*.
- **H9 was wrong of Claude Code**, for the better, and held for Pi with a server that sends no headers, and for Codex. H10 held.

What follows: a line for a model that does not answer can be true for all three. **A minute is too short for *nothing came yet***, as a model of one's own may read a prompt for longer and neither Pi nor Codex can tell; two minutes is a choice and no measurement. A failure that is tried again is known for what it is, and a minute is enough. After the first word five minutes, as thoughts take minutes with some providers and are not shown.

Not tried: Linux; a real model; a connection that the network drops without a word, which is (a) by its kind; an agent within a session.
