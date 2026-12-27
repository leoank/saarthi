---
id: EXP-20261224-j0e9jr
type: experiment
schema_version: 1
title: "Where does a turn of a Claude Code session end: what does the transcript hold when the Stop hook arrives, and which line closes the turn?"
asks: when the Stop hook arrives, what does the transcript hold, and which line closes the turn, for a session started by hand, under `saarthi run`, and spawned
found: 'positive (draft): a rule ends each of 107 turns after its last item: `turn_duration`, the marker or the error''s line in a terminal, the `result` line when spawned; four predictions failed in part, and a prompt interrupted before any answer is known only from claude''s registry'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1402, EXP-20261025-25f8mm, EXP-20261128-rjdjkt, EXP-20261224-g67txn]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
protocols: []
materials: []
tags: []
---

## Question
EXP-B3 of `docs/cleanup-plan.md` (phase B item 3; section 3.2's turn invariant, defect 13). The
node is to say `Turn.ended` after every item of the turn. When the Stop hook reaches it, what
does the transcript hold, what follows, and which line closes the turn? For three kinds of session
(by hand, under `saarthi run`, spawned), with tool calls, thinking, background tasks, interrupts,
prompts typed while it works, and a compaction.

## Hypothesis and predictions
Written before any turn or count. From the plan:
- P1: the hook comes before the turn's last line in most turns of a terminal session.
- P2: a `turn_duration` line follows every finished turn within a second.
- P3: an interrupted turn leaves the marker line (`[Request interrupted by user…`) and no
  `turn_duration`.
- P4: a spawned session's `result` line comes after all of its turn's lines.

The agent's own:
- P5: the reply's line is already in the file when the hook arrives, in every turn; what is
  missing is only what claude writes after the hooks return (`stop_hook_summary`, then
  `turn_duration`), as [[EXP-20261224-g67txn]] saw in 6 turns of `-p`.
- P6: a `-p` session writes no `turn_duration`, so P2 holds in a terminal only.
- P7: a background task that ends after its turn starts a turn of its own, with no
  UserPromptSubmit hook, and with a Stop and a `turn_duration`.
- P8: a prompt typed while a turn runs joins that turn: two prompts, one Stop, one
  `turn_duration`.
- P9: `/compact` fires no Stop and writes no `turn_duration`; its last line is the command's own.
- P10: of the finished turns in the transcripts already on rogue, over 98% of a terminal
  session's are closed by a `turn_duration`.

## Plan
Scripts in `spikes/21-turn-end/`. About 100 short turns on Haiku.
1. Each session has a config directory of its own (`CLAUDE_CONFIG_DIR`, set inside `--command` as
   `spikes/19-fork` does; the scratch project trusted in that directory's own `.claude.json`), so
   the deployed node does not see it. A recorder takes the node's hooks over HTTP, as the node does,
   and answers at once; on a Stop it notes the transcript's length before it answers. It reads
   the transcript every 5 ms and stamps each line.
2. *Under `saarthi run`*: the recorder's PTY is the wrapper's terminal. *By hand*: claude in a
   tmux of its own, with no wrapper between it and its terminal; it is still a descendant of
   `saarthi run`, which is what gives it an account, as this machine has no login. *Spawned*: the node's own arguments
   (`spawner.rs`), pipes for stdin and stdout, `result` lines stamped.
3. At most four sessions at a time, two of each kind; between turns the driver waits long
   enough to see what follows the Stop.
4. Rogue's transcripts: counts only, by kind of session, of the turns that finished and of those
   with a `turn_duration` before the next prompt.

Not covered: a claude with its own login and its telemetry of a real terminal; an interrupt sent
by the node itself (its key sequence is typed instead).

## Success criteria
A rule that places the end of every one of the turns after its last item, checked by replaying the
recorded arrivals. If no line closes a finished turn reliably, the rule falls back to the reply's
text and the two-second wait, and 3.4's default point says "the last turn known to be whole".

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

107 turns and 3 compactions on Haiku ([[RUN-20261224-j8mwnp]]); the counts over rogue's transcripts
([[RUN-20261224-j8n457]]).

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

A line closes a finished turn reliably, so the plan's fallback is not needed as the rule, only as a guard. But it is
not the same line for each kind of session.

| | predicted | found |
|---|---|---|
| P1 | the hook comes before the last line in most terminal turns | all 56 |
| P2 | `turn_duration` within a second of every finished turn | in a terminal: 56 of 56 in 123 ms, 99.7% of 2,655 on rogue. **Spawned: never written** |
| P3 | an interrupted turn leaves the marker and no `turn_duration` | 17 of 21. **Not for a prompt interrupted in a terminal before any answer** (4 of 4): no line at all |
| P4 | the `result` line comes after all of a spawned turn's lines | 35 of 35 |
| P5 | the reply is in the file when the hook arrives | spawned 27 of 27; **terminal 2 of 56** |
| P6 | `-p` writes no `turn_duration` | none of 27, nor of 211 on rogue |
| P7 | a background task's notice starts a turn with no UserPromptSubmit | the turn yes; **the hook does fire** |
| P8 | a prompt typed during a turn joins it | yes, with a UserPromptSubmit of its own |
| P9 | `/compact` fires no Stop and writes no `turn_duration` | yes; nor a UserPromptSubmit |
| P10 | over 98% on rogue closed by `turn_duration` | 99.7% |

**The rule.** A turn opens at a UserPromptSubmit when none is open. It ends once, on the first of these:

*A session in a terminal, by hand or under `saarthi run`*, at a line the tailer has read:
1. `system/turn_duration`: finished.
2. A `user` line whose text starts `[Request interrupted by user`: interrupted.
3. After a `StopFailure` hook, the assistant line with `isApiErrorMessage`: error.
4. No line: claude's registry says `idle`, no Stop nor StopFailure came for this turn, and two seconds pass with none
   of the above: interrupted, the prompt taken back. Under `saarthi run` the node knows its own
   interrupt and need not wait.
5. Two seconds after a Stop with no `turn_duration`: finished, possibly early (8 of 2,655 on rogue).
6. SessionEnd, or the process gone: read to the end of the file, then ended.

*A spawned session*: the `result` line on its stdout. The node reads the transcript to its end, then says the end:
finished for `success`, error for `success` with `is_error`, interrupted for `error_during_execution` after the
node's interrupt (else error). Nothing in the transcript closes it, and no waiting is needed.

Two conditions, each found by getting it wrong in the replay: a Stop, a StopFailure and a `result` make the
tailer read at once, as a short turn's hook outruns a 500 ms poll; and only a UserPromptSubmit clears what a hook has
said, not the prompt's line, which can be read after it.

What it means for section 3.2:
- The node must ask for the `StopFailure` hook; it does not today, so a refused turn never ends for `AwaitTurn`.
- The reply's text is not a safe mark by itself: in 19 of 56 terminal turns an earlier answer had the same
  text and this one's line was not there yet. If it is used, only among lines after the turn's prompt.
- "After every item of its turn" cannot hold for a subagent left in the background: its items, with a `parent`,
  come after the end. The invariant is for the main thread's items.
- 3.4's default point, the end of the last finished turn, stands.

Not tried: a claude with a login of its own; an interrupt sent through a node; a Stop hook that blocks and makes
claude go on; a turn that ends as another prompt is being queued; a session at a permission dialog; a machine other
than rogue; any claude but 2.1.354 live.
