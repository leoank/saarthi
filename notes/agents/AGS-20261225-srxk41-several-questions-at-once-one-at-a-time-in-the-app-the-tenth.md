---
id: AGS-20261225-srxk41
type: agent_session
schema_version: 1
title: Several questions at once, one at a time in the app; the tenth build of dusk
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T23:27+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-26T00:00+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The owner on several questions in one list, and their choice, are in `docs/design/history.md`. One question at a time, in the app, for today's hub.

## What happened

- Its states were drawn first with `design/tools`, for ourselves: that showed that the row of names may not grow as it is answered.
- Which question is shown, what follows and what a typed number means are in `Reply` (`Rules.kt`), with three tests. The form is in `Pending.kt`,
  the same for a question that is open at a terminal and for one answered from another tab.
- **An older fault on the way:** the session's screen gave the prompt's line a function that kept what was asked as the screen began. Words typed later were taken as
  begun for something else, and had to be sent twice.
- Tried in the emulator with a session that asks four questions, and one whose headers are long, missing and equal: folded, unfolded, by day, the keyboard up,
  letters at 1.3, answers by touch, by number and in own words, one changed at the end, the session left and opened again. What reached Claude was what was chosen.

Not tested: a real phone, a real claude, TalkBack, a question that is open at a terminal (the same form, not brought about). What was chosen is kept while the app runs; if Android ends it,
one begins again.
