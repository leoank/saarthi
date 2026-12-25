---
id: AGS-20261225-2920qa
type: agent_session
schema_version: 1
title: "The new design in the Android app: the ground and the parts, the inbox and a session, and a test build for the owner's phone"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T02:04+00:00
active: 2026-12-25T03:05+00:00
finished: 2026-12-25T03:11+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The design ([[AGS-20261225-20xt5c]], ADR-0102) in the Android app: its ground and parts in `:ui`, the inbox and a session on
real data in the four themes, and a test build for the owner's phone. Under [[REV-20261224-gwvy1h]]. Built by an agent that had
the documents only, so that what they leave out shows.

## What happened

- `Session.kt` split in seven files before anything seen was changed.
- The parts draw the design's own shapes: `design -- paths` writes `res/raw/shapes.json` for the app. Hindi words are outlines
  that the phone's text engine shapes from Anek; their ink is what the headline's rule stops at.
- Looked at on an emulator of 412 by 915 dp against a hub and nodes of v0.28.8 with a stand-in claude: list, open, prompt, queue,
  interrupt, answer, allow, deny with a reason, start, end, resume, find, themes, English alone, two panes, text at 1.3 and 2.0.
- On the same content the ink of the inbox lies within 0.4 dp of the drawing across, and within 1.5 down (rounding, over
  seven rows); chroma 0.0060 for the drawing's 0.0060, words on the ground at 5.27 or more.
- What enlarged text broke first: the Hindi word left its rule, since Android enlarges a large letter less than a small one.

Decided without asking:

- The old screens take the new colours (`Flame`'s names are the roles that `becomes` says), as sheets of the old kind open over the
  new screens and a light theme cannot stand beside dark ones.
- The mode's and the model's sheets are built too, and a tap there switches at once.
- The old menu of a session is a sheet behind its title, until *About* is built.
- What else no round drew is listed in `docs/design/README.md`, *Built without a drawing*.
