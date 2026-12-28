---
id: EXP-20261228-r1475x
type: experiment
schema_version: 1
title: Whose a local connection is, does macOS 27 tell a background program
asks: "on macOS 27, does net.inet.tcp.pcblist_n name another program's connection to a program that launchd runs, and does libproc?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: planned           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261226-sazn08]
created: 2026-12-28
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
On a Mac with macOS 27.3.1 the node of saarthi 0.32.0 refuses every request on its hook port: for each connection the list of `net.inet.tcp.pcblist_n` has none with its ends ([[EXP-20261226-sazn08]] chose that list, on macOS 26). What does macOS 27 say of a local connection, and to whom?

- (a) Has the list another program's connection, asked at a terminal, and asked by a job that launchd runs?
- (b) Has it the asking program's own?
- (c) Does libproc (`lsof`) name the end of another program of the same user, in both cases?

**What was known before this page was written**, 2026-12-28. The probes below came before the page, by the coordinator and by the owner of that Mac, so nothing here predicts them:

- On that Mac the node, run by launchd and signed ad hoc, refused all, also a `curl` that was still waiting. Its trial at the start, on a connection of its own, had passed, as the log does not say otherwise.
- The same walk of the list, in Python, run there over ssh **as another user**, found a `curl` 12 of 12 times, with Apple's python and with nix's. So the layout of the list is as we read it.
- On a Mac with 26.5.2 nothing was ever refused.
- The headers of Claude Code 2.1.354 have nothing that is refused.

The probe was written by the coordinator, with a suspicion that is H1. Its result was not known to whoever writes this.

## Hypothesis and predictions
Written before the result of the probe came.

- H1. As a job of launchd, the list **lacks** another program's connections and has the job's own. That is the suspicion, and the only one that I know which fits the trial that passed. I hold it for likely, at two to one.
- H2. At a terminal the list has them, as over ssh. If it lacks them there too, being a background job is not what matters.
- H3. libproc names the end in both cases, where the asking user is the owner of the other program. **What the mend rests on.** If it does not, no mend by libproc works, and the port needs something that is not asked of the system.
- H4. What is lacking is lacking as a whole: no socket of any other program is in the job's list, whoever's user it is, rather than some of them.
- H5. Apple's python and nix's do not differ. If they do, what counts is who signed the program.

What would prove H1 wrong: the job finds the `curl` in the list, 4 of 4. Then it is something of the node itself (its signature, its launchd domain, its length of life), and the probe must be done by the node's own binary.

## Plan
`saarthi-probe.py` of the coordinator, on that Mac, by its owner: a listener of its own; one connection of its own; four of `/usr/bin/curl`, that waits; each looked up in the list and by `lsof`. At a terminal, then as a job by `launchctl bootstrap gui/<uid>`, with each python. It prints users as numbers and no address but this machine's.

## Success criteria
For each of the three ways to run it, whether the own and the other's connection were found, by the list and by `lsof`, and of how many users the list has connections.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
