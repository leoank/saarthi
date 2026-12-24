---
id: EXP-20261214-rkr4j5
type: experiment
schema_version: 1
title: Can one conversation move between two Claude accounts between turns, and what does the move cost?
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-14
review: approved
approval: {by: ank, on: 2026-12-24, in: REV-20261214-rkgzms}
author: agent:claude
protocols: []
materials: []
tags: []
asks: Can one conversation move between two Claude accounts between turns, and at what cost
found: 'positive (draft): it goes on whole, the new account writes the conversation to its cache once, and no line names the account, so the hub records it (ADR-0086)'
---

## Question
Phase [[PHS-20261214-rk9bm8]] item 1: switch a running session to another of the hub's
Claude accounts. A session under a hub token already sends every API request through the
hub, which adds the token by name (ADR-0051), and Claude Code holds only a dummy, so
switching could be as small as changing the name the node's relay sends, between two
requests, with no restart. Before building that: does the conversation carry on whole
under the other account, what does the first request under it cost (the prompt cache is
kept per organization), and does anything in Claude Code's own record name the account?

## Hypothesis and predictions
- H1: the conversation continues under account B as under A: Claude answers from what was
  said under A, and nothing in claude complains. If false (an error, or a lost context),
  switching needs more than a changed name.
- H2: the first request under B reads nothing from the cache (cache read near 0, the whole
  context written to B's cache), and the next request under B reads it; going back to A
  within the cache's life reads A's cache again. If true, a switch costs one full prompt
  write per switch, and frequent switching (per request, by load) is a bad idea; switching
  on a limit or by the owner's choice is fine.
- H3: under the dummy, the transcript records no account (no `session-owner` line with an
  account), so the hub's record is the only place that knows which account served a turn.

## Plan
1. Through the owner's hub, on rogue's node: a session spawned headless under the hub
   token `mrclmb` on Haiku, in a new scratch directory under the spawn root; two turns.
2. The process ended and the session resumed under `bodygram` (a restart stands in for the
   switch: the API sees the same thing, one conversation's next request under another
   token); two turns. Then resumed under `mrclmb` again for one turn.
3. Each turn's API usage (cache read and creation) read from the transcript on rogue, and
   any line naming the account. Token names only; no value is seen.

## Success criteria
- Every turn answers from the conversation (4711, 4712, 4713).
- Cache read and creation for the first request of each turn, under each account.
- Whether the transcript names an account.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.
  then mrclmb: answered whole across both switches; the first request under the other
  account wrote the conversation's part of the prompt to its cache again (12.6 k of 24.6 k
  here) and read the shared static head; switching back found the first account's cache warm;
  the transcript names no account

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-14), for the owner to approve. H1 true for what the run did: the
conversation went on whole under the other account across a restart and resume, which
stood in for a switch in one process. That a running claude, holding only the dummy, takes
the next request's account without noticing is likely (the API sees the same thing) but
was checked only against the hub tests' fake claude; a switch in a real running session
is left for the owner to see once the fleet runs ADR-0086.
H2 nearly: a switch costs one write of the conversation-specific part of the prompt to the
new account's cache (Claude Code's static head, identical across sessions, is usually cached
there already); switching back within the cache's life costs nothing more. On a long
session, 100 k tokens and more, that one write is a real charge against the new account's
limits, so a switch is worth it on a limit or by the owner's choice, never per request for
load. H3 true: the transcript names no account under a hub token, so the hub must record
which account served the session from when, for usage and statistics.

Pros of switching on the fly: no restart, so no lost turn and no `--resume` cost; a session
near one account's limit moves to another; the owner can move a long job off a busy account.
Cons: the cache write per switch; the two accounts' 5-hour and 7-day windows both carry the
session; a switch mid-turn lands between two API requests of the turn (harmless, the API is
stateless). Only sessions under a hub token can switch: one under a machine's own login has
its credential inside claude.
