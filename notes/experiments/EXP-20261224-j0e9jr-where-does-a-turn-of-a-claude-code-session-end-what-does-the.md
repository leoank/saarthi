---
id: EXP-20261224-j0e9jr
type: experiment
schema_version: 1
title: "Where does a turn of a Claude Code session end: what does the transcript hold when the Stop hook arrives, and which line closes the turn?"
asks: when the Stop hook arrives, what does the transcript hold, and which line closes the turn, for a session started by hand, under `saarthi run`, and spawned
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1402, EXP-20261025-25f8mm, EXP-20261128-rjdjkt, EXP-20261224-g67txn]
created: 2026-12-24
author: agent:claude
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

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
