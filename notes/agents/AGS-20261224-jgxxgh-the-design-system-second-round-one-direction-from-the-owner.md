---
id: AGS-20261224-jgxxgh
type: agent_session
schema_version: 1
title: "The design system, second round: one direction from the owner's mood board, Nalanda, with its gallery"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-24T16:51+00:00
active: 2026-12-24T17:09+00:00
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-24
author: agent:claude-saarthi-design-system
---

## Task

The second round of G3 of `docs/cleanup-plan.md`, section 11 ([[PHS-20261224-fy1g33]]), after the first in [[AGS-20261224-gtdmg8]]: the owner gave a mood board (Konark's wheels, Nalanda's brick, Indus seals, Devanagari lettering, a night city) and four answers. One direction from them, whole, in a local gallery the owner judges by looking. Under [[REV-20261224-gwvy1h]].

## What happened

- `design/candidates/nalanda.json`: the direction's tokens in the 22 roles, and three beyond them, `brick`, `slab` and `on-slab`. On a light page the text that says *needs you* must be dark and the row that says it must not be, so one role cannot be both.
- The gallery is `design/gallery-2/index.html`, untracked as the first one is, with its fonts and the scripts that drew it (`source/`). Nothing on the board was traced or embedded.
- The idea that holds it together: Devanagari hangs from a headline, so each section's word runs its headline on as the section's rule. In Anek the Devanagari headline (1276 of 2000 units at weight 600) and the Latin capitals (1278) are at one height, which is what makes it work.
- Decided without asking: no seal is a wheel, since the wheel means work; the neon is `accent` and only what runs has it, so buttons are brick; a machine's seal comes from its name, and the later of two alike takes the next emblem and clay; the terminal keeps `!` for *needs you* and turns `⊕` to `⊗` for the wheel.
- Taken out after looking: strokes on the seals that read as Latin letters and Roman numerals, a pipal leaf that read as a heart, broken bricks beside refusals and full disks, the seals' strokes under 32 px.
- Checked: the candidates' test; the contrast of the mixed colours the test does not see (one was 4.45 and was darkened); each movement half way and at its end, and with reduced motion; the page at a phone's width; every seal and stroke for the turning symmetry of a swastika.
- Not checked: Devanagari in a real terminal. The page says so. The system's width table and Python's `wcwidth` count सारथी as 3 cells and 5.

## Waits for the owner

Which wordmark, whether a whole lit row is too loud, session A or B, whether a machine's emblem may be chosen, whether the Devanagari leads too much; and the Hindi, whose doubtful words the page marks.
