---
id: AGS-20261226-ktmvtq
type: agent_session
schema_version: 1
title: "D5: a socket for each session, by which it calls the hub as itself"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T18:03+00:00
active: 2026-12-26T18:04+00:00
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
The node's half of sessions' own sockets (ADR-0110, 4 and 9; ADR-0109, 11 and 12; D5 of `docs/cleanup-plan.md`), on the hub's half that is on main. Each session that a node starts has a socket
of its own, and what comes over it goes to the hub as that session, whatever it says of itself; in both sandboxes its own is there and no other; `saarthi` and `saarthi mcp` go by it; the refusals
are words that an agent can act on; with the hub away nothing is done as somebody else.

## What happened
- [[EXP-20261226-ktshq6]] first: whether the variable reaches what an agent starts, and what it makes of a refusal.
