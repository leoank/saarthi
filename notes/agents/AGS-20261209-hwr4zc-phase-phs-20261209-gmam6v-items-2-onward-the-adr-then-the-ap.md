---
id: AGS-20261209-hwr4zc
type: agent_session
schema_version: 1
title: "Phase PHS-20261209-gmam6v items 2 onward: the ADR, then the app's logic into the core and the TUI's session screen"
model: "claude-opus-5-5"
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-09T16:17+00:00
finished: 2026-12-09T16:48+00:00
created_entities: []
edited_entities: [PHS-20261209-gmam6v]
outcome: done             # done | failed | aborted | pending
created: 2026-12-09
author: agent:claude
---

## Task

The owner: commit and continue with phase [[PHS-20261209-gmam6v]] after the experiment.

## What happened

- Item 2: ADR-0083 (proposed), ADR-0047 superseded (bf22ac0).
- Item 3: `rows.rs`, a `ConversationView` the app's session screen pages rows from; the
  spike and its benchmark removed (c087c47). Search, folding, captions checked on the
  emulator's demo.
- Item 4: `opened.rs`, the open session in the core; arrivals wait for `apply` on the
  drawing thread, so a list paging rows never sees the view change between pages (decided
  without asking, after seeing the race a background push would make). The cache keeps the
  app's JSON shape so phones keep theirs. End to end in `crates/core/tests/hub.rs` (5e67beb).
- Item 5: `markdown.rs`, the app's `Markdown.kt` on it (ffac885).
- Item 7: the TUI's session screen (7d6464f): the node binary links `saarthi_core`; text is
  wrapped by hand so each row's height is known. Checked in tmux against a real hub and node
  fed the demo's transcript through a hook. Dashboard Enter now opens a session; `p` prompts.
- Item 8: acting in the open session (79543d6).
- Not yet: items 6, 9, 10, 11, 12. A live stream inside the app on a device is unchecked
  (the core's end-to-end test covers the stream itself).
- The scratchpad's earlier test hub directory had been cleared; recreated with fresh test
  tokens.
