---
id: AGS-20261224-e5mb6r
type: agent_session
schema_version: 1
title: "Amend the cleanup plan: a machine with its own login keeps working, and is steerable over the local socket, while the hub is away"
model: claude-fable-5-2
harness: claude-code
session_id: bd1385b0-c619-4967-b388-be6e5c765067
host: rogue
started: 2026-12-24T12:54+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-24T12:54+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-24
author: agent:claude
---

## Task

The owner asked whether the plan of `docs/cleanup-plan.md` works with the hub offline and a
local Claude login, and, told it did only in part, asked for the offline mode to be written
into it. Follows [[AGS-20261224-3r6z9g]], under the same review, [[REV-20261224-4j2z5e]].

## What happened

- Read first: `hooks.rs` holds a PermissionRequest whenever a hub is configured, with no check
  of the link (the plan's defect 14); `saarthi run` falls back to the machine's own login when
  the default account cannot be had; `link.rs` drains the outbox while the link is down, so
  hooks do not block. No outage was staged.
- Written into the plan: a row in section 0.2; defect 14, fixed in phase A; section 4's rule 1
  changed so the node may mint a session's id; a new section 5.7, the node answering the
  local socket for its own sessions while the hub is away; an item and a test in phase D, and
  its done-when.
- Decided without asking: while the hub is away only the machine's own socket is answered,
  not an app's credential nor a session's own socket, since neither can be checked or
  governed without the hub; a spawned session's requests are still held, as it has no
  terminal, and answered over the local socket.
- Nothing is committed.

