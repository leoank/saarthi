---
id: EXP-20261228-r1475x
type: experiment
schema_version: 1
title: Whose a local connection is, does macOS 27 tell a background program
asks: "on macOS 27, does net.inet.tcp.pcblist_n name another program's connection to a program that launchd runs, and does libproc?"
found: "macOS 27 leaves others' connections out of the list for some programs, by how they were started and not by launchd or a signature; libproc names the end of a program that is still there (draft)"
project: PRJ-0001
status: concluded
outcome: positive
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
Draft, on [[RUN-20261228-rfc5v3]].

- **H1 was wrong as it was put.** The probe as a job of launchd had the whole list, 4 of 4. By my own words that made it *something of the node itself*, and that was wrong too: the same script has only its own connections when it is run from inside a shell script.
- **What holds**: macOS 27.3.1 gives some programs the whole list and others their own connections alone. It goes by how a program was started, and neither by launchd nor by who signed it. **Which rule it follows is not known.** The node of 0.32.0 was among those that are told less, over ssh and under launchd.
- H2 was wrong in part: straight from a login shell the list is whole, from inside a script it is not.
- **H3 held** where it was tried: `lsof` named every `curl`, and the mended node, which was told less by the list, found it by libproc 40 of 40. Of Claude Code's own program it was not tried.
- H4 held: what is lacking is all that is not the program's own.
- H5 held: the two pythons do not differ.

**The surprise**: the test that was to decide it did not show the fault at all. A probe that asks what a program asks is not that program. What showed it was the node itself, and then its own walk of the list.

### What is lost with a program that posts and goes at once
libproc knows only programs that are there. Of 40 that went at once 40 were refused there, and with the list played as empty 196 of 200 here. From the code:

- **Claude Code's hooks are of type `http`, sent by itself, and it waits for each answer.** It keeps one connection for all of a session's hooks (H7 of [[EXP-20261226-sazn08]]), and whose that is is looked up once, as it is taken, about 3 ms. So a hook is lost only if Claude Code is gone within those milliseconds of a **new** connection: killed, or crashed. Its last one, `SessionEnd`, waits 1.5 s by its page, and mostly goes over a connection that was let in long before.
- **A `SessionEnd` that is lost all the same**: one that the node started ends with its process, which the node sees; one at a terminal leaves Claude Code's registry, which is read every two seconds (`apply_registry`), and is ended then. What it held for a person is let go as its connection ends. Lost is the hook's record. A session that no scan ever saw stays as live: it lived for less than two seconds.
- A `SessionStart` that is lost: the registry has the session at the next scan. A tool's hook: the transcript has the call. A `PermissionRequest`: who asked is gone.
- **Sandboxed sessions are not touched**: theirs post by `curl` to a unix socket of their own, which this does not look at.
- What somebody posts by hand as `curl … &` waits for its answer as well. A program that writes and exits without reading is lost on such a Mac, and was heard before.

### Not tried on macOS 27
The mended node under launchd; Claude Code itself; a program of another user, who has to be refused. The first two are to be seen in a session after the release. That a stranger is refused rests on the code, and on the test of another user's id on macOS 26.
