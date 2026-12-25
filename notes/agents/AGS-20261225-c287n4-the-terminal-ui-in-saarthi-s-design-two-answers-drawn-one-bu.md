---
id: AGS-20261225-c287n4
type: agent_session
schema_version: 1
title: "The terminal UI in saarthi's design: two answers drawn, one built"
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T10:59+00:00
active: 2026-12-25T11:30+00:00
finished: 2026-12-25T11:30+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

G7 of [[PHS-20261224-fy1g33]]: the TUI in the design. Two answers drawn beside today's, our pick built, as the owner is away.

## What happened

- Predictions first, then the probe: [[EXP-20261225-c28vgz]], [[RUN-20261225-c36wsq]]; ADR-0106 on it.
- A, the open page, is built. B, the ledger, was a throwaway copy of the CLI, never committed. Both and the old one were
  drawn by `spikes/33-terminal-design/gallery.rs` (their cells) and `shots.py` (kitty's rasteriser): [[ART-20261225-cmdb7v]].
- Looked at each screen of A enlarged at 80, 120 and 200 columns; what was thrown out is in `docs/design/history.md`.
- In tmux the signs that came after the experiment, `≡⋈Ⅲ∧◇φ∩━✓◦☑☐■○●⏎⌫←→↑↓−`, take one cell each, as we count them.
- The program itself, against a hub of its own, in a terminal played by `live.py`. *The same without ESC ]* is the
  control: letters of a late answer do run as keys when nothing swallows them.

```text
kitty, dark            first drawn 0.07 s, hindi 2, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
kitty, light           first drawn 0.02 s, hindi 2, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
kitty, theme = lac     first drawn 0.02 s, hindi 2, inks 6, grounds ['48;2;19;16;16', '48;2;36;24;25'], the 3 typed last worked True, an answer ran as keys False
kitty, the file's lac  first drawn 0.02 s, hindi 2, inks 6, grounds ['48;2;19;16;16', '48;2;36;24;25'], the 3 typed last worked True, an answer ran as keys False
kitty, no hindi        first drawn 0.02 s, hindi 0, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
answers nothing        first drawn 1.02 s, hindi 0, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
answers after 1.5 s    first drawn 1.02 s, hindi 0, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
the same without ESC ] first drawn 1.02 s, hindi 0, inks 6, grounds [], the 3 typed last worked True, an answer ran as keys True
256 colours            first drawn 0.01 s, hindi 2, inks 5, grounds [], the 3 typed last worked True, an answer ran as keys False
16 colours             first drawn 0.02 s, hindi 2, inks 3, grounds [], the 3 typed last worked True, an answer ran as keys False
NO_COLOR               first drawn 0.01 s, hindi 2, inks 0, grounds [], the 3 typed last worked True, an answer ran as keys False
```

Not seen: a window of kitty, Ghostty, WezTerm or Terminal.app; a terminal over a slow ssh; a real session at work.
