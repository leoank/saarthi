---
id: AGS-20261224-ebb2vf
type: agent_session
schema_version: 1
title: Add projects in the admin UI and the owner's name to the cleanup plan, and review the session fork's architecture against atuin's threads
model: claude-fable-5-2
harness: claude-code
session_id: bd1385b0-c619-4967-b388-be6e5c765067
host: rogue
started: 2026-12-24T13:03+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-24T13:10+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-24
author: agent:claude
---

## Task

The owner asked for three things in `docs/cleanup-plan.md`, under [[REV-20261224-4j2z5e]]:
sessions organised by project on the hub's admin page, a project staying a label with rules;
the hub's first person named `ank` and not `owner`; and a careful review of the session
fork's architecture, which is untested on real machines and about to be used heavily, against
atuin's threads.

## What happened

- Read first: the admin page (eight views, none about sessions, labels or statistics; label
  rules settable only from `ctl`); `labels.rs` (no record of who set a label; rules are one
  absolute directory, hub-wide); `authz::OWNER` and its 17 uses; ADR-0087, ADR-0066,
  `fork.rs`, the fork, reconcile and restore of `spawner.rs`, `transcript::rebuild` and the
  hub's `fork`. A sub-review read atuin's threads at `1c0ee69`.
- Found in the fork, by reading and on rogue's own disk: it looks for the project's memory
  under the session's directory, where a worktree's memory is under the repository's common
  directory (`…-saarthi--bare/memory` against `…-saarthi-main`), so a fork from a worktree
  carries none; paths are moved in the raw text, signed thinking blocks included; a fork
  takes whatever the hub holds, mid-turn too; a fork's lines are stored again and its
  prompts counted again; a fork starts on the host, outside any profile; lineage is inferred
  by the node though the hub knows it.
- Written: sections 3.4 (fork, resume elsewhere and catch-up as one restore), 4.1 (projects)
  and 5.8 (the owner's name); defects 15 to 18; EXP-A2 with its predictions and three fixes in
  phase A; items in phases B, C, D and F; three rows in section 0.2.
- Corrected while writing: the node reports a session's branch, not its repository; the
  clients guess the repository from the folder's name.
- Decided without asking: a fork ends at the last finished turn by default; a fork inherits
  its parent's lines in the hub's record and does not store them again; continuing a session
  in another harness is left out of the plan; a label rule's change refiles only what that
  rule gave.
- Nothing was run: no fork was made. Nothing is committed.

