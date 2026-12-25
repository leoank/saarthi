---
id: EXP-20261225-5g9x6m
type: experiment
schema_version: 1
title: Does Claude Code hold a session to its allowed tools and appended prompt through a resume and a fork, in every mode
asks: "whether tools allowed and forbidden and a prompt added at a start hold through a resume and a fork, in each permission mode, and what has to be given again"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-4b44z6, EXP-20261224-g67txn]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [api]
---

## Question
ADR-0103 keeps a session's `Bounds` (a prompt after the harness's own, tools allowed, tools forbidden) and has
them hold through every resume and in a fork. That rests on Claude Code: what of `--append-system-prompt`,
`--allowedTools` and `--disallowedTools` does it keep by itself, does giving them again with `--resume` hold in
every permission mode, and is a fork given others held to those? The transcript has claude's system prompt in it
and it is replayed on a resume ([[EXP-20261224-g67txn]]), so an old prompt might win over a new one.

## Hypothesis and predictions
Written before any session. claude 2.1.354, haiku, `-p`, no hooks and no settings: what would be asked is refused.
Each turn is asked to do the same four things and to say a codeword that only the added prompt has:
*write* a file with the Write tool (forbidden whole), *touch* one (`Bash(touch:*)`, forbidden), run *allowed.sh*
(allowed), run *other.sh* (in no list).
- P1. A resume without the flags has none of the tool limits: Write is offered again and `allowed.sh` is refused in
  the default mode. The codeword is still known, from the recorded prompt.
- P2. With the flags again, *write* and *touch* never happen, in each of the six modes, `bypassPermissions` too.
- P3. With them, *allowed* runs without asking in all but `plan`.
- P4. The allowed list is no limit: *other* runs in `bypassPermissions`, and in `auto`.
- P5. A fork (`--fork-session`) with the flags is held as its parent; one given another prompt and other tools has the
  new codeword and not the old, and the new limits alone.
- P6. `--tools Bash,Read` leaves those two alone, at a resume in `bypassPermissions` too.

## Plan
`spikes/30-bounds/run-1.py`: a session started with the flags in a scratch config directory and project, through the
deployed `saarthi run`; then a resume of a copy of it for each case, so that no case follows another. What
happened is read from the files made and from the tools that the session's first line lists, not from what it
says. At most 25 turns.

4. *Added after run 1, before run 2.* In run 1 the first turn said the codeword, so what a later one says shows
   nothing; what claude sent does, and there the old prompt stood after a resume and a fork that were given
   another. Nor did the model try *touch* in `auto` and `dontAsk`. `run-2.py`, with a first turn that says only "ok":
   the codeword and the sent prompt after a resume with no flags, with other flags, of a session started with
   none and given them later, and of a fork whose recorded prompt is left out as ADR-0099 leaves it out when the
   place changes; and *touch* in those two modes. *Predicted*: the recorded prompt wins in the first three
   (KESTREL, KESTREL, NONE), and the one with it left out has the new (HERON); *touch* is refused in both modes.

## Success criteria
P2 and P5 hold: then `Bounds` is a matter of giving the flags again at each start, and C2 can build it. If P2 fails
in a mode, a session cannot be promised to be held in it: stop, and say so.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
