---
id: EXP-20261216-jz81e0
type: experiment
schema_version: 1
title: Can the hub's API relay read each answer's message id and usage, for exact per-account accounting?
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-16
author: agent:claude
protocols: []
materials: []
tags: []
review: pending
---

## Question
Statistics charge a session's answers to the account active at each answer's time, by when
a switch was recorded (ADR-0086, phase [[PHS-20261214-rk9bm8]] item 22), so a request in
flight at a switch, or clocks apart, can put an answer under the wrong account. The hub's
relay (ADR-0051) adds the token to every request and passes every answer back, so it knows
which account served each one. Can it read, from the bytes it relays, each answer's message
id (to match `usage_messages.message_id`) and its usage, as Claude Code's requests come?
The relay passes the request's headers through, `accept-encoding` included, so the answers
may be compressed.

## Hypothesis and predictions
- H1: every answer that costs tokens is a stream (`text/event-stream`) whose
  `message_start` carries `message.id` and input usage and whose `message_delta` carries the
  output count, and its ids are those the transcript writes. Then the hub can record
  (message id, account) as answers pass, and statistics can look the account up exactly.
- If answers come compressed (`content-encoding: gzip` or `br`), the relay must decompress
  a copy to read them; if some answers that cost tokens are not streams (a JSON body), their
  `id` and `usage` must be read from the body instead.

## Plan
1. A local forwarder logs, for each request Claude Code sends, its path, `accept-encoding`
   and whether it asks to stream, and for each answer its status, `content-type`,
   `content-encoding`, and the message ids and usage it carries (decompressing as needed).
2. Run one short turn, `claude -p` on haiku, with `ANTHROPIC_BASE_URL` at the forwarder.
3. Compare the logged ids with the `message.id`s in the transcript that turn writes.

## Success criteria
For every answer that cost tokens the log has its message id and usage, and each matches a
transcript `message.id`: then exact accounting at the relay is sound, and the encodings seen
say what the relay must do to read them.

## Runs
One line per run after its link, what was tried and what it showed; `yajna validate`
rejects a bare link here. Metric runs also land in results.tsv.
- [[RUN-20261216-jzaz7e]] one haiku turn through the hub's relay: a gzip-compressed event stream whose message_start names the transcript's message id and usage
- [[RUN-20261216-sc6nqa]] the same turn again, the answer's request-id header logged: it is the transcript's requestId for that answer, so no body need be read
- [[RUN-20261216-sc6nqa]] compute run, not yet described

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-16), for the owner to approve. Positive, with a condition: the
answer that cost tokens came as an event stream whose `message_start` names the message id
the transcript records and its input usage, and whose `message_delta` gives the final
counts; but it came compressed (gzip), as Claude Code accepts gzip, deflate, br and zstd.
So the relay can record which account served each answer, exactly, if it decompresses a
copy as it passes and keeps `accept-encoding` to what it can decode (gzip, or none). A
plan: the relay tees each `/v1/messages` answer, reads `message_start` for its id, and
stores (message id, node, account, time); statistics charge an answer to the account
recorded for its id, and fall back to the switch times for answers from before, from the
machine's own login, or whose answer could not be read. Seen on one `-p` turn only: the
side requests of an interactive session (titles, suggestions) were not, and non-streamed
answers would need their JSON body read the same way.

Added (agent:claude, 2026-12-16, after [[RUN-20261216-sc6nqa]]), for the owner to approve: no
body need be read at all. Each answer's `request-id` response header is the `requestId` Claude
Code writes on that answer's transcript lines, so the relay records (request id, account) from
the headers it already reads for the rate-limit windows, and statistics join it to the
transcript's `requestId`. Nothing is decompressed, and the answer passes as before.
