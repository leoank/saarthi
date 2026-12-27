---
id: AGS-20261227-q82j1n
type: agent_session
schema_version: 1
title: "0.32: motion carried and the carved wheel, built"
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T21:09+00:00
active: 2026-12-27T22:14+00:00
finished: 2026-12-27T22:15+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-27
author: agent:claude
---

## Task

The owner chose on 2026-12-27: *"For motion, go with A, and for mark go with B"*. Build both, the folding of a session's head, and what is too small to touch.

## What happened

- **The mark** is B in all places. The terminal has it as a ring of dots and falls back to ⊕ where the locale is not UTF-8 or the terminal cannot show it; tried with both. The first
  build of it ended the app as it began, as the app still asked for the drawing that had gone: only the emulator showed it, no test does.
- **Motion** as ADR-0118 has it, in `Carried.kt` and `Sheets.kt`; the numbers are in the tokens. Looked at twenty times slower, frame by frame: a session opening and going back, a sheet, a row, *allow*, *deny*, a prompt.
  Seen there and put right: the pane faded in with its page; the page that goes jumped by half the tabs' height; a sheet that went ended the app; a row that walked was made anew
  on the way and lost its ground; the title did not go back.
- **Also changed**: the keyboard went and came back with each prompt that was sent, because the line was closed to writing meanwhile. It stays now.
- **Tried**: 411 and 345 wide, letters at 1.4 with both, folded out, folded while a page opened, animations off, touches and *back* during a movement, a row answered from elsewhere while a finger lay on the list.
- **Frames** on the emulator with the machine's own graphics, eight times each, the work on the app's thread per frame: half of them under 1 ms, nine in ten 1 to 3 ms. As a session opens one frame takes over 16.7 ms, in which
  the page is made (18 to 55 ms); before, that was so in four of eight. A sheet: none. With graphics made by the processor every frame is late, at rest too, so that this says nothing.
- **Targets** measured anew: under 48 are left the talk's own rows (a turn's line 40, a call 40), the line that opens a head's where it is one line (44), and a list row cut by the page's edge.

Only a phone can tell how the tick and the two knocks feel, whether 260 ms is right under a thumb, and whether the first frame of a long talk is seen on it.
