---
id: EXP-20261229-26appq
type: experiment
schema_version: 1
title: What becomes of a slash command that is sent to Pi or to Claude Code
asks: "what do Pi over RPC, Claude Code headless and Claude Code at a terminal do with a line that begins with a slash, and does the session end right?"
found: "Pi over RPC knows none of its own commands and says them to the model; Claude Code does its own, but a command that is no turn is waited for in vain and /clear headless loses the session (draft)"   # what came of it, written when it is concluded
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive          # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-eza01j, EXP-20261228-0230a4]
created: 2026-12-29
author: agent:claude
review: pending
protocols: []
materials: []
tags: []
---

## Question
The owner, using 0.32: *"In the tui and possibly in the app as well, the slash commands don't work for pi and this might be the case for claude sessions as well."* A prompt goes to Pi as RPC `prompt`, to a headless Claude Code as a `user` line, and to one at a terminal it is typed. For each of the three, what becomes of

- (a) `/compact`, alone and with words after it, which works on the conversation;
- (b) one that is for a terminal: `/model` without an argument, `/config` (Claude), `/settings` (Pi);
- (c) one of the person's own: a skill, and a prompt template (Pi) or a command file (Claude), theirs and the project's;
- (d) one that nobody knows, `/nosuchthing`, and a path, `/etc/hosts is wrong`;
- (e) (a) and (c) sent while a turn runs?

What does the agent do, what comes on the stream and into the records, is the text sent to the model, and does the session come to rest, or does a turn stay open?

## Hypothesis and predictions
Written on 2026-12-29 before any was tried. Pi 1.11.0, Claude Code 2.1.354. **Read before**: Pi's own pages `rpc-commands.md` and `slash-commands.md`, and our code. Nothing else.

- H1. **Pi sends its own commands to the model as text**: `/compact`, `/model`, `/settings`, as `/nosuchthing`, are a turn like any other. That is the owner's fault.
- H2. RPC `compact` compacts, takes words (`customInstructions`), and answers when it is done; a line `compaction` goes into the session's file. No `agent_start` and no `agent_settled` come. While a turn runs it is refused, or it breaks the turn off. **This is what I am least sure of**, and what the building rests on.
- H3. With `--no-extensions --no-approve` the person's own skills and templates are there (`~/.pi/agent`), and `/skill:name` is expanded; those of the project (`.pi/`) are not.
- H4. No `handled` ever comes, as only extensions make it, and ours registers no command; `builtin:mcp` may bring one.
- H5. **Claude Code headless runs `/compact`**, with words too, and says it by a line `compact_boundary` and a `result`. So it works there.
- H6. For one that is for a terminal it answers itself, in a `result` with words such as *isn't available in this environment*, and asks no model. The turn ends right.
- H7. Its own skills and command files are expanded. One that is unknown is said to be, in a `result`, and is not sent; **a path is taken for a command that is unknown**.
- H8. Sent while a turn runs, `/compact` waits for its end and is not steered in.
- H9. **At a terminal** all are what they are when a person types them: `/model` and `/config` open a dialog, in which the session then stands, and no hook and no line of the transcript tells of it. So our node has it busy, or idle, with a menu open, and the next prompt is typed into that menu.
- H10. For a command that begins no turn the node waits for a turn's end in vain wherever the agent gives no `result`: with Pi after `handled`, and at a terminal after `/compact` and all of (b).

**What the building rests on**: H2, and that a command can be told from a prompt by what the agent itself lists (`get_commands`, `init`'s `slash_commands`), as a list of ours is out of date with the next version.

Added on 2026-12-29, before the run that is for it: a template of Pi's that was sent stood under the conversation as *sent, not yet in the transcript* for good.
- H11. Pi's record has a template's text alone, its words put in, and a skill as `<skill name="…">` with the words after it. What was typed is nowhere in it. Claude Code's record of both has the name and the words in tags, and our reader gives `/name words` back.
- H12. The event `input` of an extension has what was typed, before it is expanded, and `message_start` of the person's message comes **before Pi writes that down**. So an entry that the extension writes then stands right before it in the record.
- H13. What was typed and the messages come in the same order, also for two that are sent while a turn runs. One that is let go (`clear_queue`, `abort`) or that fails has an `input` and no message.
- The mend by the extension rests on H12 and H13. If either fails, the sent line goes with the next prompt that can only be it.

## Plan
`spikes/56-slash`: the agents as the node starts them, each confined (`spikes/35-pi/confine.sb`), with a home of its own and the stand-in model of `spikes/35-pi/model.py`. `rpc.py` for Pi, `headless.py` for Claude Code, `terminal.py` for Claude Code in a pseudo-terminal, typed as our wrapper types. `record.py` is for H11 to H13. The log of the stand-in says what came to the model. Then the same through a hub and a node of my own.

## Success criteria
For each command and way: whether the model was asked and with what text, the lines of the stream, the lines of the record, and what ended the turn or did not.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft. [[RUN-20261229-2mnamh]].

- **Held**: H1, H3, H5, H6, H8. H2: it breaks the running turn off.
- **Wrong**: H4, as `/mcp` comes `handled`. H7 in part: an unknown command goes to the model with a reminder, and a path is a prompt. H9 in part: the registry does tell of an open dialog, so nothing is typed into it.
- H10 held, and further than it said: a headless Claude Code does give a `result`, but no turn had begun that it could end.
- **What the building rested on fell in one half**: Pi does not list its own commands. So the driver has their list, and a test holds it against the list that the installed Pi has.
- Not foreseen: `/clear` in a headless Claude Code goes on as another session, of which saarthi hears nothing.
- A review found what the first run did not ask: [[RUN-20261229-393mam]]. A command is also a way round a right, a compaction needs its place among the turns, and an extension's command can hang.
- H11 to H13 held, by [[RUN-20261229-4zk24j]], but that a prompt which fails before it is a message was not tried. So our extension writes down what was typed for a template or a skill, by the time of its message.
