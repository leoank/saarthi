# ADR-0118: What one touches becomes what comes, a sheet is a part of the page, and a touch that sends is felt

Status: proposed
Date: 2026-12-27
Amends: ADR-0102

## Context
ADR-0102 left motion open but for the wheel that turns. The app cut from page to page and from section to section, a sheet slid up from below as Material has it, and nothing was
felt. Of two answers, both drawn moving beside that, the owner chose *carried*: *"For motion, go with A"* ([the round](../design/history.md#motion-and-the-one-mark)).

## Decision
**1. Three things travel, and nothing else.** A session's title between its row and its page's head. The upper border of the pane at the foot, which is the area over the tabs, a session's pane and a sheet in turn: it goes
from where it stands to where it stands next, and what it holds fades in. A row to its new section. The borders of the screen and the tabs stand still.

**2. A sheet is drawn in the app's own window.** Material's opens a window of its own and comes from under the screen; it cannot begin where the pane's border is, and its caller lets it go with a cut. Ours is held by a
host over the page (`Sheets.kt`), which keeps it while it goes. It has what Material's had: a drag down, a touch beside it and *back* let it go, and what lies under it is not there for a screen reader.

**3. A page that goes takes no touch, and one that comes takes them at once.** Every movement begins from where the last one is. While a finger is on the list its rows keep their places.

**4. The numbers are tokens** (`motion` in `design/tokens.json`): 260 ms for a page, 240 for a sheet, 320 for a row, one curve. With Android's *remove animations* each is there at once, as Compose does by itself.

**5. What is sent is felt at the touch**: a light tick, and two knocks for *deny*. Only a touch of the person's own is felt, never what arrives. Android's own setting for the feel of a touch holds for these too.

## Alternatives
- **Compose's shared elements.** Every page would be measured twice in every frame, the conversation too, for a title that is one line of text.
- **Material's sheet with our curve.** Its movement cannot be changed from outside in the version we have, and it would still come from below the screen.
- **A tick once the hub has it.** One could look away; but on a slow network a touch without an answer feels dead.

## Consequences
- The list and the pages with lists keep how far they were read, as going back has to find the row.
- For 110 ms two pages are there at once.
