---
id: AGS-20261229-26as42
type: agent_session
schema_version: 1
title: Slash commands from the terminal and the app, in sessions of Pi and of Claude Code
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-29T02:00+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-29T02:31+00:00
created_entities: [EXP-20261229-26appq, RUN-20261229-2mnamh]
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-29
author: agent:claude
---

## Task
From the coordinator with the owner's words: *"In the tui and possibly in the app as well, the slash commands don't work for pi and this might be the case for claude sessions as well."* First what is so ([[EXP-20261229-26appq]]), then the least that makes it right; no menu of commands.

## What happened
- The experiment first, before any code: [[RUN-20261229-2mnamh]]. The owner is right about Pi. With Claude Code the commands work, and three things around them did not: a wait never ended, headless answers were not shown, `/clear` lost the session.
- **Surprise**: Pi's `get_commands` does not name its own commands, on which the plan rested; the driver has a list, and a test against the installed Pi says when it is out of date.
- Built with no change of the protos: `Driver::refuses`, `Mark::Did`, Pi's `compact`, `set_model` and `set_thinking_level` for its three commands.
- The recorded arrivals have a `/compact` at a terminal, which is now a turn of its own by the name of its line; the test counts those apart, and the 107 turns end as before.
- Left as they are: a skill of Pi's stands in the talk with its whole text; a menu that a command opened at a terminal is closed there or by an interrupt.
