# ADR-0102: One design for the phone, the terminal and the hub

Status: proposed; amended by ADR-0118
Date: 2026-12-25
Amends: ADR-0068, ADR-0069, ADR-0072, ADR-0076, ADR-0097

## Context
The surfaces had grown apart: the app had the blue flame, the TUI and the admin page a terracotta each,
the guide yajna's indigo. ADR-0097 put the colours in one file, and the owner was to choose a
design by looking at it on real screens. That took seven rounds in two days (2026-12-24 and 25). The
owner chose the seventh, in its night *dusk*, and asked for the other colours as themes in the settings.

The design is described in `docs/design/README.md`, and how it came to be, with what was turned down and why,
in `docs/design/history.md`. This record says what it changes.

## Decision
- **`docs/design/README.md` is the design.** Its principles have limits that can be measured, and the
  tools in `design/tools` measure them. A change to the design changes the page in the same commit.
- **Four themes** in place of one: *dusk* (साँझ, the default), *soot* (काजल), *lac* (लाख) and *day* (दिन).
  They are chosen in the settings. There is a light theme again.
- **A colour has one meaning.** Apricot needs the person, teal is at work, pink has failed, crimson
  is where the person is. The workspaces lose their hues, and the accent goes.
- **One signature.** The wheel, सारथी cut like brick, a border of leaves with a lit one, a seal for each
  machine, and a Hindi word at the head of each pane with the English beside it. A setting leaves the Hindi out.
- **One face for reading**, IBM Plex Mono, and Anek Devanagari for the Hindi. The guide's prose is the one exception
  (see *Consequences*).
- **`design/tokens.json` has the four themes**, and today's roles stay beside them until each surface is rebuilt.

What this replaces:

| Record | What goes | What stays |
|---|---|---|
| ADR-0068 | the blue flame, one dark theme only, a hue for each workspace, the flame on the model chip | workspaces, a back stack for each, shells that stay |
| ADR-0069 | JetBrains Mono beside a sans face, the path as the top line, `── rules ──`, the gutter bar, state words, corners of 4 to 6 px, the glows | rows and not cards, `❯` and the block cursor, a terminal's calm |
| ADR-0072 | the box, and its row of tools under a dashed rule | what is dictated lands at the cursor; photos as thumbnails with the text |
| ADR-0076 | its palette, the bar inside a session, the gear at the bar's end | the switcher, answering from any workspace, panes when unfolded, Machines |
| ADR-0097 | the 22 roles, once no code reads them | one file, its generator, committed copies and the test |

## Decided while the app was built (2026-12-25)
- **A session has no tabs**, as drawn, where ADR-0076 said that the bar never hides: the foot is the prompt's. What the
  bar's gestures did there (the switcher, stepping through what is open) the line under the prompt does. With two panes the
  tabs stay. To be judged by the owner on the phone: if it does not hold, ADR-0076's bar comes back over the prompt's foot.
- **Four tabs**: agents, yajna, machines, more. *Settings*, history and, once it has something to show, *Nitya* are under *more*.
  The number of sessions that wait stands beside *agents* while another tab is in front, which no drawing has: without it
  nothing there would say so.
- **A session says how many others wait**, a leaf and a number under its way back, as it has no tabs to say it.
- **The borders stay and the page moves between them.** The lower one steps aside while the keyboard is up.
- **The phone keeps the seals**: a machine gets one by its name when the hub first lists it, in the hub's order, and keeps it.
  Two phones that met the machines in another order can differ, until the hub keeps them.

## Not decided here
- The unfolded phone's panes: they work as before, between the new borders. None of the seven rounds drew them.
- Motion, but for the wheel that turns while an agent works.

## Alternatives considered
The other candidates of the seven rounds, in `docs/design/history.md`: three on known systems (Material 3,
Primer, Flexoki), a flat plum, a watercolour, a teal one, and lac on every surface.

## Consequences
- Every screen is drawn again. In the app the inbox, a session, Machines and one machine are; the others keep today's form in the new
  colours, as the old names there are the new roles.
- The app carries two more fonts, both under the OFL.
- The guide's prose is in IBM Plex Sans: the owner saw both faces on the page and chose it for long reading (2026-12-25).
  Its code, headings and lists of chapters stay in Plex Mono, and the exception holds for no other surface.
- What does not hold there is changed in the page and here.
