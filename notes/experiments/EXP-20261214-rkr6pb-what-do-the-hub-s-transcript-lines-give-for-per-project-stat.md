---
id: EXP-20261214-rkr6pb
type: experiment
schema_version: 1
title: "What do the hub's transcript lines give for per-project statistics: tokens by account and model, session time, turn lengths?"
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-14
review: pending
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
Phase [[PHS-20261214-rk9bm8]] item 3: tags on sessions and per-project statistics — tokens
by project split by account and model, time in sessions, turn lengths (how long the agent
worked on its own, with how many tokens, which agent at what settings). The hub keeps every
transcript line a node sends (assistant lines with their usage, user prompts) and a running
`usage` total per session. Before designing tables: what do those lines actually give, and
how must they be counted? An assistant message is split over several lines; subagents run
in transcripts of their own; a turn's end is not marked by a line of its own; the account is
known only to the hub.

## Hypothesis and predictions
- H1: an assistant message spread over several lines repeats the same usage on each, so
  tokens must be counted once per message id; counting lines overcounts.
- H2: subagent (sidechain) usage is a large share of some sessions' tokens and lives in
  other files; a per-project total that misses it undercounts.
- H3: a turn's length, from a person's prompt to the last assistant message before the next
  prompt, is mostly minutes, with a long tail; wall time of a session from first to last
  message is dominated by idle time, so "time spent" needs active time (the sum of turns),
  not first to last.
- H4: the transcript names no account under a hub token, and under the node's own login only
  through `session-owner` lines, so the account must come from the hub's own record per
  request or per switch.

## Plan
1. A script over rogue's own transcripts of the last 30 days, the same lines the hub keeps:
   per project directory (hashed in the record), sessions, tokens by kind counted per message
   id, by model; turns with their time, messages, tool calls and tokens; repeated-usage lines
   and sidechain messages counted; lines naming an account counted.
2. Read alongside the hub's schema (`events`, the `usage` daemon events, `sessions`) to see
   which statistics the hub can compute from what it already has.

## Success criteria
- Counts for each hypothesis, and a list of the statistics that are computable from the
  hub's record as it is, and those that need something recorded first.

## Runs
One line per run after its link, what was tried and what it showed; `yajna validate`
rejects a bare link here. Metric runs also land in results.tsv.
- [[RUN-20261214-rm2tp5]] rogue's last 30 days: usage repeated on every line of a message
  (counted once per message id), subagents 2.5 % of tokens overall but all of some projects',
  turns of 2 minutes at the median and 21 at the 90th percentile, active time 317 h against
  8 332 h first to last, and no account named under a hub token
- [[RUN-20261214-tb96qm]] the built migration over rogue's last 30 days: its triggers and its
  backfill agree exactly, in about a second for 176 k lines, and 5.6 % of answers are copies
  a fork or resume made, now counted once
- [[RUN-20261214-rm2tp5]] compute run, not yet described
- [[RUN-20261214-tb96qm]] compute run, not yet described

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-14), for the owner to approve. H1 true: counting tokens per line
would roughly double them; per message id is right, as the node's running totals already do.
H2 partly: subagents are 2.5 % of tokens overall, small, but all of a project's output in one
case, and the hub has them (the node tails their files), so a total by project includes
them. H3 true: wall time is idle time (8 332 h against 317 h of turns), so "time spent" is
the sum of turns, with the wall span shown beside it. H4 true: the account must come from the
hub's own record, per session and per switch.

The statistics the hub can compute from what it already keeps: tokens by kind and model per
session, per tag and over time (assistant lines, once per message id, main and sidechain);
turns with their length, API calls, tool calls, output and model; active time; sessions per
machine and per launcher. What it needs recorded first: which account served a session from
when (one row per start, resume and switch), and the tags. A turn's settings: the model and
effort are on each assistant line, the permission mode on the session (from hooks).
