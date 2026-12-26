---
id: AGS-20261226-d2cn3s
type: agent_session
schema_version: 1
title: "C5: the command line's verbs, their JSON and exit codes, and saarthi mcp"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T11:54+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]], C5): the verbs over control v2 with `--json` and exit codes, `saarthi mcp`, and `ctl` left as it is beside them.

## What happened
- The page of verbs, forms and codes went to the owner before anything was built. ADR-0112, proposed, has what was decided.
- The coordinator narrowed `saarthi mcp`: only the sessions that it started, `bypassPermissions` and another profile only with a flag. And a wait says on stderr when the session waits for a person.
- The guide's page is run as it stands, by a test, against a hub, a node and a stand-in for claude; its examples of the JSON are read into the program's types and written again.
- Tried against the released hub of 0.30.0 too, by hand: every verb works there but `quotas`, which says that the hub is older. That run found what the new hub had hidden by its timing: a `wait` right after a `send`, with no cursor, can have the turn before.
- `default`, which a session is switched to, is no mode to start in: there it is called `manual`.
