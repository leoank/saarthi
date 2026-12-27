---
id: AGS-20261227-5gmtwd
type: agent_session
schema_version: 1
title: "ADR-0114, the second part: a folder that nobody trusted follows its person's settings alone, and trust from the phone"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T04:59+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-27T06:35+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-27
author: agent:claude
---

## Task
The owner's choice for ADR-0114: a folder that nobody trusted is not followed, its person trusts it from the phone after seeing what it would run, and is asked again when that changes. The node's part and the hub's; the app's screen is another's.

## What happened
- [[EXP-20261227-5gr038]] first: what is left of a repository with the person's settings alone, and which files a trust has to remember.
- The machine was started anew at 05:18 and the clone was gone with the temporary directory. What had been done was done again from the log of the commands, and the runs name commits that were made again.
- `Follows` in the harness says what a folder has run, `trust.rs` in the node remembers what was seen of it, and the hub hands on who trusts. `saarthi-node hold` went, as a repository's variables are not read any more where nobody trusted it.
- Reading it again found two ways to hide a hook: behind more files than were looked through, and behind a file too large to be read. Such a folder can be trusted by nobody.

## Left open
- The app's screen. Until it is there a folder is trusted in Claude Code at a terminal, and one that has changed since cannot be trusted anew but by a program that calls the hub.
- Linux with the real program.
