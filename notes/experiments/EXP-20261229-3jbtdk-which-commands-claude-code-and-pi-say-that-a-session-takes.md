---
id: EXP-20261229-3jbtdk
type: experiment
schema_version: 1
title: Which commands Claude Code and Pi say that a session takes
asks: Which commands Claude Code and Pi say that a session takes                # what it asks; with found:, its line in lists
found: "both say them at any time without a change to the session: Claude Code with hints and whose they are, Pi without hints (draft)"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded            # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261229-26appq]
created: 2026-12-29
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
A menu at `/` is to show the commands that this session's agent takes ([[EXP-20261229-26appq]] has what each command does). Pi says some of its own by `get_commands`, and a headless Claude Code names its by `init`, with no word of what they are. The Agent SDK begins with a control request `initialize`, which we never send. What does it answer, what does asking cost, and when is a list out of date?

- (a) Claude Code 2.1.354, `initialize`: its shape; whether it gives descriptions, hints for arguments and the kind of a command; the same for a skill, a command file of the person's and of the project's, and a prompt of an MCP server.
- (b) Does asking change the session: before the first prompt, after a turn, while a turn runs, twice; its mode, its hooks, its model, its records?
- (c) Does the list change while the session runs: a skill and a command file that are added, an MCP server that comes late?
- (d) Pi 1.11.0, `get_commands`: the shape, the hints of a template and of a skill, whether what is added is there, whether it answers in a turn.
- (e) How large is the answer, with a hundred skills whose descriptions are long, or have control characters in them?

## Hypothesis and predictions
Written on 2026-12-29 before any was tried. **Read before**: our own code and the runs of [[EXP-20261229-26appq]].

- H1. `initialize` answers in the first second with `commands`, each with `name`, `description` and `argumentHint`, and other things beside (models, the account, output styles). There is no kind in it.
- H2. Skills and command files, the person's and the project's, are in it with the description of their front matter and `argument-hint`; one without a description has its first line.
- H3. **Asked before the first prompt it changes nothing** that we rely on: the hooks run, the mode is that of the arguments, no line comes into the record and no turn begins.
- H4. **It is answered once only.** A second one, or one after the first prompt, is an error (*Already initialized*). This is what the building rests on most, and I am least sure of it: with an error there it has to be asked at the start, and kept.
- H5. The list does not follow: a skill that is added is in no later answer, but in the `slash_commands` of the next turn's `init`. Something else may tell of it on the stream.
- H6. An MCP server's prompts are there as `mcp__server__prompt`, with a description, once the server has connected. One that takes three seconds is not in an `initialize` of the start.
- H7. The commands of a terminal that `init` leaves out are not in it either. `/clear` is.
- H8. Pi's `get_commands` answers at any time, in a turn too. A template has no hint for its arguments there, though its file may name one. What is added is not there before `/reload`, which RPC lacks.
- H9. A hundred skills with a description of 1,000 letters each come whole from both, some 100 kB; control characters come as they are.

Added after the first run and before the second. H4 was wrong: it is answered at any time and as often as one likes. But of two sessions the one that was asked before its first prompt had a skill that was added later, and the one that was asked after its first turn never had it, nor had the `init` of its next turns; that one was in `plan` by then.
- H10. It is not the mode. **`initialize` before the first prompt turns on a watch** of the folders, and with it `commands_changed`; asked later it does not. A session that is never asked has no added skill either.
- H11. `commands_changed` carries the whole list in the shape of `initialize`.
- H12. Of Claude's own commands in the list some answer that they are for a terminal, or do nothing here. Sent one by one, each ends its turn right.
- H13. An MCP prompt of a server whose name has a dot or a blank is `mcp__` and the name with `_` in their place, by which it is called.

Added after the second run and before the third. H10 was wrong: all four followed, the one that was never asked too. What is left that set that session apart is that it was asked in the middle of a turn, or chance.
- H14. It was chance, or the moment at which the folders were made: sessions that are asked in the middle of a turn have an added skill as those that are not. If not, asking in a turn does harm, and is not to be done.
- H15. A prompt of a server with an odd name is missing in `initialize` for the moment at which it was asked, and is there a second later.

**What the building rests on**: that a list with descriptions can be had of a running Claude Code without a change to the session (H1 with H3, or H4 being wrong), and of Pi at any time (H8). If H1 fails the menu has names alone for Claude Code.

## Plan
`spikes/57-commands`: `claude.py` and `pi.py`, each agent confined with a home of its own and the stand-in for the model, as in `spikes/56-slash`, started as the node starts it. `more.py` is the second run, `turn.py` the third. `mcp.py` is a server with one prompt that can be told to be late.

## Success criteria
For each of (a) to (e) the answer whole, and for (b) the stream and the record with and without the question side by side.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261229-3p6vz3]].

- **Held**: H2, H3, H8, H9 but that Claude Code makes blanks of control characters, H11, H12, H13, H14. H1, but that it does say whose a command is.
- **Wrong, for the better**: H4, it is answered at any time; H5, the list follows; H10, by itself. H7: `init` and `initialize` have the same commands, but for a server's prompt that has connected between them. H15: it was there all the time, by the other shape of its name, which my filter did not know.
- H6 in part: the name in `initialize` is not the one that is typed.

**What it means.** The list can be asked for when somebody opens the menu, and need not be kept. A name of the shape `server:prompt (MCP)` is to be written as it is called. A few of Claude's own are to be left out by name.
