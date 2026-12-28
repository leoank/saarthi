# ADR-0118: What one touches becomes what comes, a sheet is a part of the page, and a touch that sends is felt

Status: proposed
Date: 2026-12-27
Amends: ADR-0102

## Context
ADR-0102 left motion open but for the wheel that turns. The app cut from page to page and from section to section, a sheet slid up from below as Material has it, and nothing was
felt. Of two answers, both drawn moving beside that, the owner chose *carried*: *"For motion, go with A"* (`docs/design/history.md`, *Motion, and the one mark*).

## Decision
**1. Three things travel, and nothing else.** A session's title between its row and its page's head. The upper border of the pane at the foot, which is the area over the tabs, a session's pane and a sheet in turn: it goes
from where it stands to where it stands next, and what it holds fades in. A row to its new section. The borders of the screen and the tabs stand still.

**2. A sheet is drawn in the app's own window.** Material's opens a window of its own and comes from under the screen; it cannot begin where the pane's border is, and its caller lets it go with a cut. Ours is held by a
host over the page (`Sheets.kt`), which keeps it while it goes. It has what Material's had: a drag down, a touch beside it and *back* let it go, and what lies under it is not there for a screen reader.

**3. A page that goes takes no touch, and one that comes takes them at once.** While a finger is on the list its rows keep their places.

**4. A thing has one place and one speed, and no movement has a clock** (2026-12-28; until then each began one, from rest, over its whole time). How far a sheet is up, where a border or a title stands and where the leaf in the tabs is
are each one value (`Way`, `Way.kt`), drawn to wherever it is to go now by a spring that does not swing past its end, from where it is and as fast as it goes. Turned on the way, it bends round; it never stops and begins again. A finger takes hold
of a sheet that moves by touching it, and what it lets go of goes on as fast as the finger went; thrown harder than the spring pulls, it comes to rest by its own speed, at its end. What fades hangs on what moves and has no value of its own.

**5. Nothing is made in a movement that could be there before it.** The tabs' pages are made while nothing moves, a few rows in a frame, and stay: a change of tab is a change of what is placed. So do the sheets that one goes to and fro between and
what the area over the tabs holds. What is not seen lies out of sight, drawn, with its wheels still and its questions to the hub unasked. A session, which is made as it is opened, comes in pieces, its foot first and its talk from the end up.

**6. A touch makes nothing anew but what says which one is up** (2026-12-28, after 75 seconds recorded on the owner's phone: one late frame for each touch, the first, in which whole screens were made again). Which page, sheet or form is up is asked where
a thing is laid and where it is drawn, never in the body of a page: whoever shows a sheet hands it a question (`up: () -> Boolean`) and does not ask it. What is kept and has not changed is made 0 times at a change, and measured 0 times, also by the keyboard.
News that comes for what is not seen waits until it is (`asSeen`), and what tells the time asks for it itself (`clock`), as late as it can. What Compose cannot know to be unchanging, the hub's records and the lists of them, is named in
`android/stability.conf`; a record whose words are the same as before is not another one.

**7. What is made ahead comes in pieces** (`Piece`, `grows`), one in a frame, and none until nothing has moved for a second.

**8. The numbers are tokens**: `springs` in `design/tokens.json`, how stiff each is. A whole movement takes as long as it did by a clock, 260 ms for a page, 240 for a sheet, 320 for a row. With Android's *remove animations* each is there at once.

**9. What is sent is felt at the touch**: a light tick, and two knocks for *deny*. Only a touch of the person's own is felt, never what arrives. Android's own setting for the feel of a touch holds for these too.

## Alternatives
- **Compose's shared elements.** Every page would be measured twice in every frame, the conversation too, for a title that is one line of text.
- **Material's sheet with our curve.** Its movement cannot be changed from outside in the version we have, and it would still come from below the screen.
- **The clock kept, and begun with the speed that there is.** A curve over a time has no speed to begin with: it is the curve's own. A second one to match it bends in two places.
- **A limit in milliseconds.** An emulator is some eight times as fast as the owner's phone in the first frame after a rest, whose cores begin at their slowest, and differs from one run to the next. How often a thing is made is the same on both.
- **Paused precomposition**, Compose's own way to make a thing in pieces: the version we have offers it to its own lists alone.
- **A tick once the hub has it.** One could look away; but on a slow network a touch without an answer feels dead.

## Consequences
- The list and the pages with lists keep how far they were read, as going back has to find the row.
- For a tenth of a second two pages are there at once.
- What is kept costs memory: about 10 MB more on an emulator with eight machines and twelve sessions.
- What a page or a sheet does as it is shown has to ask for that (`WhileShown`, `OnBack`): it is there also while it is not seen.
- `android/counts.py` holds the sixth: it goes to and fro between two tabs, a form and a session's sheets in a build that names what it makes, and fails if a page, a sheet, a list or a row is made again, or more than a few small parts are.
- A record of `saarthi_core` is never written to once it was shown: Compose is told that it does not change.
- `WayTest` holds that no clock comes back, and turns a way at 20, 50 and 80 hundredths and ten times to and fro at 80 ms.

## What moves, and what a turn on its way did to it

| What | Before: its place, its speed | Now |
|---|---|---|
| The leaf in the tabs, and the words over them | kept, lost | both kept |
| A page, and what it holds | lost: it faded in anew, lost | both kept |
| A session's title | kept, lost | both kept |
| A pane's border, and what it holds | kept, lost | both kept; other content fades in anew |
| The area over the tabs drawn up, down, thrown | kept, lost, and the finger's too | both kept, the finger's goes on |
| A sheet | kept, lost, and the finger's too; its content made anew | both kept, the finger's goes on, the content stays |
| A row to its new section | kept, kept by a spring of Compose's own once turned | both kept |
| A sign that shuts before another opens | lost, lost | both kept |
| One question after another, and the area's words from page to page | Compose's own transition, lost | both kept |
| *Go on to the rest* touched again | begun anew | goes that much further, as fast as it is |
| What was in the pane and goes up into the talk | cannot be turned | cannot be turned |
| A jump to a prompt or to the end of the talk | Compose's: kept, lost | the same |
| What unfolds: steps, a call, a filter | there at once | there at once |
| A photo or a call over the whole screen | a window of Android's | the same |
