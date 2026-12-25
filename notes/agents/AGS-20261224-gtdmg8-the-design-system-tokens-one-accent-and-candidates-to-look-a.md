---
id: AGS-20261224-gtdmg8
type: agent_session
schema_version: 1
title: "The design system: tokens, one accent, and candidates to look at in Paper"
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-24T15:18+00:00
active: 2026-12-24T15:58+00:00
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-24
author: agent:claude-saarthi-design-system
---

## Task

G1 to G3 of `docs/cleanup-plan.md`, section 11 ([[PHS-20261224-fy1g33]]): one token file with its generator, the one accent on every surface, and three candidate designs shown on real screens in Paper, for the owner to look at before deciding anything. Under [[REV-20261224-gwvy1h]].

## What happened

- G1, ADR-0097: `design/tokens.json` with today's values, `cargo xtask tokens`, four committed copies and a test that holds them to the file. No screen changes.
- G2: the TUI, the admin page, the guide and the launcher icon read the accent from it.
- Today's screens were captured from the real app in an emulator, the real TUI in tmux and the real admin page, against a test hub with four invented machines and six invented sessions; every candidate has that same content.
- G3: three candidates as token files in `design/candidates/`: Flame test (Material 3), Signal (Primer), Ink (Flexoki). A test holds their text to a contrast of 4.5.
- The gallery in Paper is not finished. The app stopped answering for a while and the owner restarted it; then its daily limit of MCP calls was reached with six artboards in. The other 53 calls are written and tried against a stand-in, not sent: whether to wait or upgrade is the owner's. A local HTML copy of every screen stands in.
