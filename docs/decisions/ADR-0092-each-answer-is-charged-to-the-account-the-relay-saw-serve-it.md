# ADR-0092: Each answer is charged to the account the hub's relay saw serve it

Status: accepted (ank, 2026-12-24); amended by ADR-0108, ADR-0111
Date: 2026-12-16

## Context
Statistics charged a session's answers to the account it was on at each answer's time, from
the times switches were recorded (`session_accounts`, ADR-0086 and ADR-0088). An answer under
way at a switch, or clocks apart between the node and the hub, could land under the wrong
account (phase [[PHS-20261214-rk9bm8]] item 22). The hub's relay (ADR-0051) adds the account's
token to every request of a session under a hub token, so it knows which account served each
answer, if it can tell the answers apart. [[EXP-20261216-jz81e0]] found that each answer's
`request-id` response header, which the relay already reads with the rate-limit windows, is
the `requestId` Claude Code writes on that answer's transcript lines.

## Decision
- **The relay records** (request id, node, account, time) in `answer_accounts` for each answer
  with a `request-id` header, off the answer's path; the answer passes as before, its body
  neither read nor decompressed.
- **`usage_messages` keeps each answer's `requestId`** from its transcript lines.
- **Statistics charge an answer** to the account recorded for its request id, and fall back to
  the switch times for an answer with none: from before this, under the machine's own login
  (which does not pass the relay), or one whose transcript line names no request.

## Alternatives considered
- **Reading the message id from the answer's body**: it needs a decompressed copy of every
  answer (they come gzip-compressed) and parsing its events; the header gives the same tie
  with nothing read.
- **Recording at the node's proxy**: the node would have to report it to the hub; the relay
  already holds the account and the headers.
- **Switch times only**: off by about one answer per switch.

## Consequences
- Usage under a hub account is exact per answer from this version on; older answers keep the
  switch-time attribution.
- `answer_accounts` grows by one small row per API answer, kept like statistics' own rows.
