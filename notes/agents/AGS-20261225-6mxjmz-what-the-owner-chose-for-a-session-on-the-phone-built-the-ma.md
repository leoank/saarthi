---
id: AGS-20261225-6mxjmz
type: agent_session
schema_version: 1
title: "What the owner chose for a session on the phone, built: the margin, the steps, the edge, the sheet's border; then the screens no round had drawn and a project for every session"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T06:03+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T08:15+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The third round in the app, after [[AGS-20261225-512wz0]] and under [[REV-20261224-gwvy1h]]: build what the owner chose on the two
pages (their words are in `docs/design/history.md`), a third test build, then the screens no round had drawn.

## What happened

- Text begins at the margin on every page; a line with a sign stands in behind it.
- The core has stretches: the steps between two things Claude said fold into a line, a turn's steps can be listed and counted.
  `saarthi tui` folds by turns as before.
- One list of steps for the folds, the sheet and the pane beside the talk. A task of 43 steps stands on one folded screen, folded.
- The edge: the line folds round both corners (radius 12, the most that fits before the word at 20) and runs down 40. Compared on a
  screenshot with cut text over it: `rule` has 1.5 to 1 against the ground, `rule-strong` 2.5, `text-dim` 5.3. Taken: `text-dim`; by day
  the apricot line has only 2.7, so there it takes the full colour.
- *The latest* moved from a strip over the edge into the pane's own first line.
- The new session's border at two fifths of its strength while closed. The garland under the chosen tab is a pick; `design -- tabs`.
- Tried for the first time: a prompt's edit and copy, the mode and the model switched, *what it changed*, a sent photo at full size, a
  session opened from a machine's page (back went to the agents; now to the machine), a request of a session nobody knows (the node
  makes a session of it).

- **After the third build** (the owner's words are in `history.md`): the pane's sides end in the corners' tiles; steps hang from a line
  by the sign of what each did, in the talk and in the sheet; a turn's line stands at the head of the talk, with the prompt on it once
  that has gone; the ways to the prompt before, the next and the end are in the pane's first line. The other two drawings of the steps
  and of the ways are on the page (`design -- talk`). The line that scrolls is a switch in the settings, until the owner has chosen.
- **A project for every session**, by main's `core::projects` in names and rules; history is by project. A hub of 0.28 or 0.29 cannot
  be asked for sessions *without* a label, so pages of all are read and the page says how far.
- **One area over the tabs** carries each tab's act and passes from tab to tab with the light in the border by one clock.
- **One act** (`Ask`) for every place that asks, in its states. The notebooks' list and head in the design's hand.
- The test build is compiled as a release is. Measured on the emulator, the app's own thread, per frame: a change of tab up to 18 ms
  for the first frame and under 5 after it, most under 1; a session opened up to 9; the sheet of a task of 210 steps, flung, 8 at
  most. The emulator's drawing takes 50 to 80 ms a frame whatever it draws, a plain scroll too, so it says nothing about a phone.
- A notebook's web view stayed blank after the rewrite: it was put into its place and then taken out by showing it. Found by looking.

- **The rest of the screens**, for the fifth build: a shell between the borders, settings in their four parts, usage; and those nobody
  drew, of the same parts: the accounts, about a session, the filter, the switcher, the shells in the background. Unfolded a place
  takes both panes, its list at the left.
- **The hub's seals** in the app: for 20 names of each of the four kinds, one after another, the app gives what `badgeFrom` of the
  hub's page gives (run in node beside a log of the app's own function): 80 of 80 the same.
- A script of mine that was to take out unused code emptied most of the app's files in this worktree. Nothing committed was lost;
  what was not committed was made again. Unused code was then taken out by hand.

Decided without asking:

- The search moved from history's head into the area, there and under *more*. In a place without an act of its own the tab's stays.
- A sideways swipe does not change tabs: on the line of the tabs it already steps through what is open.
- When Claude waits for the owner the whole frame of the pane is apricot, not its edge alone.
- A turn of one step has its time on its line and no number; a turn's only stretch says *the steps*.
- By day a terminal keeps dusk's ground: programs choose their colours for a dark screen.
- Usage and the accounts open under *more*, where the settings are, and no longer in *agents*.
- An account's day to end is written, year first, and not picked from a calendar.
- People have no seal anywhere yet: the app names no person today, only clients.
- Unfolded, a session takes both panes. *split* puts it beside another place, *hide steps* gives the talk the width; both are kept.
- The steps line speaks of the turn that is looked at, not of the whole session.
- A question Claude asked is talk and never folds.

Not tested: a real phone (how smooth the transitions are above all), a real claude, dictated words, the output of a background shell, the camera.

## For whoever merges main

To the list in [[AGS-20261225-512wz0]]: `AgentsModel.kt` has `setStretches` where a session is opened, the kept choices `stepsBeside` and `lineScrolls`, `projects`,
and no `loadHistory` any more. `crates/core/src/rows.rs` has the stretches, a `Header` row over every turn among them, and a row's
`thread`. Two things in Kotlin are main's own and go when the core is there: `Projects.kt`'s `projectOf`, `likelyProject` and
`projectChoices` (`core::projects`), and `session/Kinds.kt` (`ToolKind`, `core::vocabulary`).

Taken from main by path, at 02c6dbb: `design/tools/badges.py`, `design/tools/seals.py`, `docs/design/img/seals.webp` and
`docs/design/img/badges.webp`; the *Seals* part of `docs/design/README.md` is main's text. `design/tools/paths.py` has main's older
form with the objects added. A phone gives its machines' seals anew once: they are kept under `seals_Machine` and not `seals`.
The hub gives people and clients in the order they were made, which the app is not told, so a client's seal here is by its name
alone and can differ from the page's where two would have the same.
