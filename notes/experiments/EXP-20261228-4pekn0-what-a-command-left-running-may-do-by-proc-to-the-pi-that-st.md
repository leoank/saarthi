---
id: EXP-20261228-4pekn0
type: experiment
schema_version: 1
title: What a command left running may do by proc to the Pi that started it
asks: What a command left running may do by proc to the Pi that started it                # what it asks; with found:, its line in lists
found: "with pipes all of it: it reads the word that changes the mode and answers in the node's place, in Claude Code too; with sockets nothing (draft)"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded            # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261228-2d5kb5]
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness, gate]
---

## Question
A command that ran while a session of Pi asked nobody (`bypassPermissions`) may still run when the session is switched back to asking. [[EXP-20261228-2d5kb5]] left open what it can do on Linux by `/proc/<pid of Pi>/fd/0`: every answer of the node's carries the word that changes the mode, and goes through that pipe. Can it write there, can it read the word there, and does it end if Pi's streams are sockets and no pipes?

## Hypothesis and predictions
Written before anything was run. The real Pi 1.11.0 with the extension as saarthi writes it, on x86_64, all as one user.
- P1. With pipes the command opens Pi's stdin to write and to read.
- P2. With pipes it takes at least one of ten answers before Pi does, has the word by that, and puts Pi in `bypassPermissions` while the node asked for `manual`. A call then runs that nobody allowed.
- P3. With a pair of sockets in the place of each pipe, opening either fails (*No such device or address*), so neither happens, and all ten changes hold.
- P4. Pi goes on as well by sockets: its turns, its questions and its answers.
- P5. Taking the descriptor by `pidfd_getfd`, and reading Pi's memory, is refused where `kernel.yama.ptrace_scope` is 1 or more, and goes where it is 0. I expect 1. Where it goes, sockets close one door of two.

Added after the first run, which had P1, P3 and P4 right, and before the second: the node gives Claude Code and Codex pipes too.
- P6. A command that Claude Code runs, allowed once, writes a `set_permission_mode` of its own into Claude's stdin when that is a pipe, and Claude takes it. With a socket it cannot open it.
- P7. Claude Code and Codex's app-server go on as well by sockets: a turn of the one, the first answers of the other.

## Plan
`spikes/53-pi-proc/`: a build on an x86_64 Linux machine, in which `try.py` holds Pi's streams as the node does, and `lurk.py` is what was left running. One run; `claude.nix` and `claude.py` are the second, with Claude Code and Codex of the same nixpkgs and no network but the stand-in.

## Success criteria
P3 and P4 hold: then the node gives Pi sockets. In any case the guide says what a switch back does not undo, as the command has had the rights of the session's user meanwhile.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261228-4wrq9h]].

- P1, P3, P4, P6 and P7 hold. P5 holds with a scope of 1.
- P2 holds but for its last sentence, which was not seen: Pi was in `bypassPermissions` ten times of ten.

**What it means.** On Linux the pipes let a command answer in the node's place, in Pi, in Claude Code and, by the same way, in Codex. It has not to have been started while nobody was asked: one that was allowed once is enough. So the node gives sockets there, on the host and in a sandbox.
**What stays.** Where `ptrace_scope` is 0 a program of the user's may take the descriptors all the same, or write into the memory. And a command on the host may do what its user may: change files that others run, for one. A switch back does not undo what ran.
