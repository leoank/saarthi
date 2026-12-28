---
id: EXP-20261228-39sbs7
type: experiment
schema_version: 1
title: What Claude Code says of the end of a shell in the background
asks: What Claude Code says of the end of a shell in the background                # what it asks; with found:, its line in lists
found: "the code stands at the end of the summary's words and in a last line that Claude Code itself writes into the file (draft); one killed by a signal is told as 1, one that was stopped has none"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261209-m72qv9]
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: [shells]
---

## Question
"Selecting a single shell, doesn't really show much" (the owner, 2026-12-28). The new page wants to say how a shell ended: with which code, and well or not. [[EXP-20261209-m72qv9]] looked at how shells are listed, and not at what is told of their end. What does Claude Code say of it, in a session that the node drives and in one at a terminal: a code, a status, a time? And what does the file with its output have at its end?

## Hypothesis and predictions
Written before anything was run; what `claude/tasks.rs` reads today is a status and no code.
- P1. In the stream `task_updated` has a status, `completed` or `failed`, and `task_notification` one too, with a `summary` in words that names the exit code of one that failed. No field of its own has the code. What I am least sure of.
- P2. The transcript has the same words in a `<task-notification>`, with `<summary>`, in both kinds of session, as Claude is told by it.
- P3. The file has what the shell wrote and nothing of Claude Code's: no code, no time.
- P4. One that is stopped by `TaskStop` is `killed` or `stopped`, with no code.
- P5. One that ends by a signal of its own (`kill -9 $$`) is `failed`, with 137 or with no code.
- P6. One that ends while nobody prompts is told at once in the stream; at a terminal it is in the transcript as soon as Claude is told of it, which begins a turn.
- P7. Its file is written to as the shell writes: when that was changed last is when it last wrote.

## Plan
`spikes/52-shell-ends/`: Claude Code as it is on this machine, confined, with a home of its own and the model that does what a prompt says; no account and no other host. Six shells: one ends well, one with 3, one by a signal, one stopped, one that writes for a while, one whose last line has no end. Once headless as the node starts one, once at a terminal of its own.

## Success criteria
Whatever is found decides what is shown: a code only where one is said.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261228-3k34q8]]: Claude Code 2.1.354, headless and at a terminal, six shells each.

| | |
|---|---|
| P1 | Holds: no field has the code. The summary ends in `completed (exit code 0)` or `failed with exit code 3`, after Claude's own description of it in quotes. |
| P2 | Holds, with the same words in both kinds of session. |
| P3 | **Fails**: Claude Code writes a last line of its own into the file, `[exited with code 3]` or `[killed]`, after an empty one where the shell had ended its last. So the file says the end too, and is last changed as the shell ends and not as it last wrote. |
| P4 | Holds: `killed` in one message and `stopped` in the next, with no code. |
| P5 | **Fails in the code**: one that ended by `kill -9 $$` is told as 1, not as 137. What is said is the code that is told, and no word of a signal. |
| P6 | Holds. |
| P7 | Holds while it runs. |

**What it means.** The code is taken from the end of the summary, and else from the last line of the file of a shell that is over. When it last wrote can be said of one that runs, and of no other. The first of an entry in the `Stop` hook's list is always one that runs: of its end the hook says nothing.

Found beside it: the `claude` on a machine of the owner's is a program that starts `saarthi run`, which looked for this machine's node. The confinement refused it. The script is to be given the program itself.
