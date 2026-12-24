---
id: EXP-20261128-rjdjkt
type: experiment
schema_version: 1
title: "What Claude Code writes and which hooks fire when a session compacts: does Stop fire for /compact, and what is its last_assistant_message?"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-11-28
author: agent:claude
protocols: []
materials: []
tags: [compaction, hooks, await-turn]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: What a compaction writes and which hooks it fires
found: 'positive (draft): a `/compact` fires PreCompact, SessionStart and PostCompact but no Stop, so it never ends a turn or becomes `AwaitTurn`''s reply, and its summary is only on the `user` line with `isCompactSummary`'
---

## Question
saarthi now treats a turn's end as the Stop hook and its reply as the hook's
`last_assistant_message` (`AwaitTurn`, phase PHS-20261126-f3e51h item 13), and shows every
transcript `user` line without `isMeta` as something the person typed. A compaction writes
a `system` line with subtype `compact_boundary` and a `user` line with `isCompactSummary`
(seen in a real transcript, 25 times). When a session compacts by `/compact`: which hooks
fire (UserPromptSubmit, PreCompact, PostCompact, SessionStart, Stop), and is a Stop's
`last_assistant_message` the summary, the reply before it, or absent? And does the next
turn's Stop carry the real reply?

## Hypothesis and predictions
H1: `/compact` fires no Stop, so a compaction never ends a turn for `AwaitTurn`, and the
next turn's Stop carries that turn's reply. If false, a Stop fires for `/compact`: if its
`last_assistant_message` is the summary (or empty), `AwaitTurn` would answer an app with it
and the hub must recognise a compaction's Stop; if it is the reply from before, it is
stale but harmless.

H2: the summary line is the only `user` line a compaction writes, marked
`isCompactSummary: true`, and no assistant line carries the summary. If false, the
assistant-only `last_reply` could also pick it up.

## Plan
1. In a temporary directory, run `claude -p` with `--setting-sources local` and a
   `--settings` file whose hooks (UserPromptSubmit, PreCompact, PostCompact, SessionStart,
   Stop, SessionEnd) only append their input to a log, so the owner's own hooks and node
   see nothing.
2. Turn 1: "Reply with exactly: ALPHA". Turn 2: `/compact` on the same session (`--resume`).
   Turn 3: "Reply with exactly: BETA".
3. Record the hook log (event names, `last_assistant_message`, `source`/`trigger`) and the
   transcript's line types and markers.

Auto-compaction is not triggered (it needs a full context); a manual compaction's lines
are compared with the auto ones already in a real transcript.

## Success criteria
The hook log shows, for turn 2, whether Stop fires and what its `last_assistant_message`
is; for turn 3, that Stop's message is BETA; the transcript shows the compaction's lines
with their markers. Any of these missing (a run that fails to compact) is `infra`.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.


## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-11-28), for the owner to approve. H1 and H2 hold. A manual
compaction fires PreCompact, SessionStart (`source: compact`) and PostCompact but neither
UserPromptSubmit nor Stop, so it never ends a turn and never becomes `AwaitTurn`'s reply;
the next turn's Stop carries that turn's reply. The summary is only on the `user` line with
`isCompactSummary: true` (also `isVisibleInTranscriptOnly`), after the `compact_boundary`
line, so it is told apart by that flag and must not count as something the person typed
(a session's title, search, the app's turns). One consequence: an app that sends
`/compact` as a prompt and waits for the turn waits until its timeout, unless the hub
counts a manual PostCompact as the end. Auto-compaction was not triggered; its lines in a
real transcript carry the same two markers.
