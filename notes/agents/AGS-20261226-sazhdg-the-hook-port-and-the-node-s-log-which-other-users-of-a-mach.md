---
id: AGS-20261226-sazhdg
type: agent_session
schema_version: 1
title: The hook port and the node's log, which other users of a machine reach
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T23:04+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-26T23:49+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
Two things that the guide's page on trust described and nobody had mended: whoever is on the machine posts to the hook port, and on a Mac the node's log lay in `/tmp`.

## What happened
- [[EXP-20261226-sazn08]] first: what a stranger can do there. More than the guide said: they were told the person's answers.
- The node asks the system who is at the other end (ADR-0115), so no hook changes and sessions of before an upgrade go on.
- The module's log directory is the user's own.
- The question tool's bearer went from the arguments into a file on the branch of 0.30.2 too.

## Left open
- Who takes the port while the node is away is sent the hooks and can answer them. A unix socket would close that, and changes everybody's settings.
