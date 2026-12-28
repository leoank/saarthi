---
id: AGS-20261228-r9cnkd
type: agent_session
schema_version: 1
title: The hook port on macOS 27, and which agents a machine is said to have
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-28T22:06+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-28T22:17+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-28
author: agent:claude
---

## Task
From the coordinator: on a Mac with macOS 27.3.1 the node refuses every hook. Ask what the system tells ([[EXP-20261228-r1475x]]), prepare the mend, and have a node offer the agents that are there.

## What happened
- The experiment's page was written before its result came. It went against my first prediction: the probe was told of all, and the node was not. The mend (ADR-0115, amended) was tried on that Mac by the coordinator and is committed.
- Here, on macOS 26, the list was played as having no other program's connection: 20 of 20 hooks that wait are heard by libproc, none without the mend, and 4 of 200 of those that post and go.
- Agents: asked for again every five minutes; Claude Code is not offered where the login shell finds none, though its records and its login's file are treated as before.
