---
id: AGS-20261225-ta39je
type: agent_session
schema_version: 1
title: "The terminal's prompt box: a prompt that was not taken comes back, and drafts go by the hub's time"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T23:57+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T23:57+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

Two faults of the terminal's prompt box, found by reading while the app's was mended ([[AGS-20261225-rtf377]]): Enter emptied it before the
hub had answered, and it went by two seconds of the local clock. Each shown by a test that fails first, then mended.

## What happened

- Shown on the old code: a hub that refuses and one that goes away before it answers both left an empty box; a late echo put "first" in the place of
  "first and more".
- The rules of the app's `Draft.kt` are in the core now (`draft.rs`), without what is for a phone's keyboard. The app could take them over.
- **A third fault on the way:** the open session's stream ended with the link and nothing began it again, so a prompt whose answer was lost could not be
  seen to have arrived, and the conversation stood still until it was closed and opened. A commit of its own.
- Tried in a terminal of its own (tmux) against a hub and nodes of its own, main's: a hub that stands still and goes on, one that is killed, a relay that loses the
  answer to a prompt which did arrive (it left the box, what was typed since stayed), a node that is gone, a folder that is refused, and leaving
  while something is on its way.

Not tried: a fork and a resume refused by a real hub (tests of the state only), a slow link over days, a real claude.
