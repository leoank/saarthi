---
id: AGS-20261224-r0pjbz
type: agent_session
schema_version: 1
title: "The design system, fourth round: a graphic terminal, from the leading image on the owner's mood board"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-24T21:51+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-24T22:30+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-24
author: agent:claude-saarthi-design-system
---

## Task

The fourth round of G3 of `docs/cleanup-plan.md`, section 11 ([[PHS-20261224-fy1g33]]), after the third in [[AGS-20261224-k7r6gj]]. The owner kept the wheel, its rim as a dial, the brick-cut word, the headline that everything hangs from and the seals; turned down the paint, the colours and the brick meters; and put a new image on the board. A dark, quiet, graphic terminal, with a terminal spin on the headline, under [[REV-20261224-gwvy1h]].

## What happened

- The gallery is `design/gallery-4/index.html`, untracked as the others are, one file of 6.9 MB with nothing fetched. `source/build.sh` draws it again. Nothing on the board was traced or embedded.
- Two directions on the same screens, each with the open headline and with a box rule. *Rendered*: panes between ornament bands, contour bands in the dark strip, and the pane that needs the owner ends in a cusped arch with halftone light in it. *Quiet*: one column of signs, as an editor has, and a thin band. My choice is *rendered*, on near-black teal, with the open line on the phone and the box rule in the terminal.
- Ornament does a job: a band has a lit leaf for each session under it, and the crimson leaf says which tab, or where in the conversation, the owner is.
- The colours have one meaning each: apricot needs the owner, mint runs, rani pink with a cross failed, and crimson is only the place where the owner is (a leaf, a bar, the cursor, the chosen row's line), never a word.
- The rim has one meaning: how much of the account's five-hour window is used.
- Nalanda was tried as a band of thin courses, as a stepped edge for nested calls, and as a monastery's plan for the empty state. Only the plan stayed.
- Found on the way: kitty 0.51 draws Devanagari one cell to a cluster, and vowel signs are lost. Its text sizing protocol (OSC 66) draws a whole word right, and at three quarters of double size the word's headline falls where `─` is, so a box rule joins it. This was seen with kitty's own parser and rasteriser, run without a window. It is a probe and not an experiment: if the terminal UI is to rest on it, it needs an EXP page first.
- Taken out after looking: a heart-shaped leaf, a leaf that read as a map pin, a scalloped edge that read as lace, dots under whole rows and contour bands in the terminal, a stroke like a trident.
- Checked: the contrast of every word on twelve screens against the rendered pixels, and of the terminal's cells; the lowest is 4.57 on the light inbox and 5.14 on the dark ones. The four states in grey and without green. No movement is left with reduced motion. The page at 412 px does not scroll sideways.
- Not checked: a phone, Compose, a kitty window, tmux.

## Waits for the owner

Quiet or rendered; open line or box rule on the phone; teal, aubergine or blue-black; whether the empty monastery is a fair place for Nalanda. The Hindi wants the owner's eye. No token file until then.
