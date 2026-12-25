# The design

This page is saarthi's design as it stands: what it should feel like, the rules with their limits,
the parts, each screen, and the tools that check it. It is written for whoever builds or changes a
screen. A change to the design changes this page in the same commit
([ADR-0102](../decisions/ADR-0102-one-design-for-phone-terminal-and-hub.md)).

[history.md](history.md) tells how it came to be, what was turned down and why. Read its two lists,
*Rejected* and *Lessons*, before you propose something new.

**The app draws the inbox, a session, Machines and one machine by it**, in `android/ui`, `android/agents` and
`android/machines`; no other screen or surface does yet. The pictures here are drawings, made by `design/tools` from
`design/tokens.json`. Nobody has seen them in a kitty window or under tmux.
*What is not settled*, near the end, says what that leaves open.

![Agents, a session that asks, and Machines, in dusk](img/phone.webp)

1. [What it is for](#what-it-is-for)
2. [Principles, and how each is measured](#principles-and-how-each-is-measured)
3. [Colour](#colour)
4. [Type](#type)
5. [Guides and distances](#guides-and-distances)
6. [The headline](#the-headline)
7. [The parts](#the-parts)
8. [The phone](#the-phone)
9. [The terminal](#the-terminal)
10. [The hub](#the-hub)
11. [The words](#the-words)
12. [Accessibility](#accessibility)
13. [What is not settled](#what-is-not-settled)
14. [The tools](#the-tools)
15. [How to change it](#how-to-change-it)

## What it is for

saarthi is the charioteer: one person watches many coding agents from it and steps in when one needs
an answer. So a screen has to say at a glance **who waits for me**, then who works, then what is
done. Everything else stays back.

The owner's own words for it, from the seven rounds:

> Our design should hint at these elements including the nalanda or indian culture related very
> tastefully while remaining mostly professional, clean and functional.

> … a fully graphic capable terminal, but nevertheless a terminal first.

> … on the dark background other colors felt quiet and out of the way. Visually it looked pleasant.

The first says how much ornament, the second what kind of thing it is, the third how it should feel.
If a screenshot looks like a poster, the design has failed. If it could be any dark dashboard, it
has failed too.

## Principles, and how each is measured

Each has a number or a test. More than once in the seven rounds a drawing looked fine to those who
made it and was not; a number then said why.

| Principle | In practice | The limit | Who checks |
|---|---|---|---|
| **The ground is calm** | The page is nearly without colour. Colours stand on it small. | OKLCH chroma of a night's ground 0.005 or less; the mean of the picture 0.006 on the hub, 0.008 on the phone; pixels over chroma 0.02 at most 2% and 4% | `calm`, and the token test for the ground |
| **Ornament stays under the text** | Leaves, tiles and rules are close to the ground. You see them on the second look. | Contrast against the ground: a leaf 1.10 to 1.45, a rule 1.3 to 1.6 | token test |
| **One colour, one meaning** | Apricot needs you. Teal works. Pink has failed. Crimson is where you are. No other use. | Crimson and pink differ by 0.12 in lightness or 40° in hue | token test; for the use, your eye |
| **Every sign has its own form** | A state can be told in grey. Colour only makes it faster. | The four states in grey and in two kinds of colour blindness | `views`, by eye |
| **Things line up** | Every edge is on a guide, every baseline on the 4 px base, every distance on the scale. | Half a pixel | `align` |
| **Air says what belongs together** | The step between sections is larger than between rows, and that larger than between lines: 52, 28, 20. | An inbox of six sessions has about 120 words | `align` for the steps; count the words |
| **Terminal first** | One mono face in one size, hairlines, a prompt, a block cursor. No cards, shadows, gradients or rounded boxes. | A thing on the phone has a form in cells | your eye |
| **A motif does a job** | The leaf marks a state or your place, the wheel turns while an agent works, a seal names a machine. | Take it away: if nothing is lost but looks, and it is not the border, leave it out | your eye |
| **Text can be read** | Every word, also the quiet ones, on whatever lies under it. | 4.5 to 1 on the drawn pixels; the lowest today is 4.76 | `contrast`, token test |

The colours measured, with the two rounds that taught the first principle. *Liked* and *disliked*
are the owner's:

| Picture | Mean chroma | Ground | Its chroma | Over .02 | Over .05 |
|---|---|---|---|---|---|
| Round 5, hub (liked) | 0.0084 | `#14110e` | 0.0078 | 2.0% | 0.22% |
| Round 6, hub (disliked) | 0.0202 | `#160c10` | 0.0188 | 9.1% | 0.23% |
| **Dusk, hub** | 0.0040 | `#121010` | 0.0033 | 1.2% | 0.21% |
| Soot, hub | 0.0050 | `#11100e` | 0.0044 | 1.0% | 0.21% |
| Lac, hub | 0.0056 | `#131010` | 0.0050 | 1.0% | 0.21% |
| Round 5, phone in lac (liked) | 0.0197 | `#150d0e` | 0.0139 | 23.0% | 2.09% |
| Round 6, phone (disliked) | 0.0219 | `#160c10` | 0.0188 | 16.9% | 1.01% |
| **Dusk, phone** | 0.0060 | `#121010` | 0.0033 | 3.1% | 0.90% |
| Soot, phone | 0.0070 | `#11100e` | 0.0044 | 2.9% | 0.89% |
| Lac, phone | 0.0075 | `#131010` | 0.0050 | 3.0% | 0.89% |

Read the hub's rows: rounds 5 and 6 had the same share of strongly coloured pixels. What changed
between liked and disliked was the **tint of the ground**, not the hue of the marks.

## Colour

![The four themes: dusk, soot, lac, day](img/themes.webp)

Four themes, chosen in the settings. **Dusk is the default.**

- **Dusk** (साँझ): a black without colour, teal in the shade at head and foot and in six leaves of
  the border, lac in the seventh leaf and in the corners.
- **Soot** (काजल): a slightly warmer black, teal in the shade, no red in the border.
- **Lac** (लाख): red in the shade and in the leaves.
- **Day** (दिन): the light theme. Paper, dark teal ink; lamp yellow only behind what needs you.

The values are in `design/tokens.json` under `theme`. `cargo xtask tokens` writes them to
`design/tokens.css` (`--theme-…`), to the app (`Palettes` in `Tokens.kt`) and to the TUI (`THEMES`
in `tui/tokens.rs`). **Never write a hex value in a screen.** The roles:

| Role | Dusk | Day | On the ground | What it is for |
|---|---|---|---|---|
| `ground` | `#121010` | `#f1e9db` | | The page |
| `shade` | `#111d1d` | `#dee4d7` | 1.10 | The strips at the head and foot, outside the border |
| `surface` | `#1e1b1a` | `#f8f2e7` | 1.11 | What is pressed or chosen, and the new-session line |
| `rule` | `#363331` | `#b8cac1` | 1.51 | Hairlines. Never text |
| `rule-strong` | `#575352` | `#7d9a93` | 2.50 | A control's edge, an axis, an unlit step |
| `text` | `#e9e2d2` | `#0b1f21` | 14.7 | Titles, values, what a person or Claude wrote |
| `text-soft` | `#b3aea3` | `#314446` | 8.6 | Second lines, icons, Hindi headlines without a state |
| `text-dim` | `#808986` | `#506161` | 5.3 | Ages, branches, labels |
| `attention` | `#d7b586` | `#904518` | 9.8 | Needs you: the word, the number, the second line |
| `run` | `#6da598` | `#1c6f65` | 6.8 | Works: the headline, bars, chart lines |
| `run-bright` | `#8bbeae` | `#10635a` | 9.1 | The turning wheel; what was added, what passed |
| `bad` | `#d592af` | `#8f286b` | 7.7 | Failed, removed, a full disk, ending a session |
| `place` | `#bb474b` | `#c52d1f` | 3.7 | Where you are: the lit leaf, the cursor. **Never text**, so it may be under 4.5 |
| `leaf-1` … `leaf-7` | | | 1.25 to 1.42 | The seven leaves of a border, in order |
| `corner` | `#6e4246` | `#7d9a93` | 2.3 | The diamond in a corner tile |

`attention`, `place`, `run` and `bad` have a few helpers each (`-edge`, `-vein`, `-rule`, `-wash`,
`-dot`, `-mid`): the outline and veins of a leaf, a pane's rule, a diff line's ground, the dots
under a chart. `tokens.json` says of each role what it is for. `plan` and `plan-dot` are the
monastery's walls on the empty screen.

Rules of use:

- **A row is not tinted by its state.** Its sign and its second line carry the colour. A whole lit
  row was tried and is loud.
- **Text has three steps** and no more. A Hindi headline takes the state's colour, or `text-soft`
  when it has none.
- **The three reds** must never be taken for each other. Crimson (`place`) is a leaf or a cursor.
  Pink (`bad`) is a cross and words. The lac of the border is `leaf-2` and `corner`, almost the
  ground's own lightness.
- **An account or a workspace has no colour.** ADR-0068 gave each workspace a hue. That has gone.
- **A colour is found from a contrast ratio, not picked.** `design/tools/derive.py` holds the
  recipe: a ground, then every role from a hue, a chroma and its ratio against that ground. A new
  theme is one more call with its own ground, shade and seven leaves.

The old roles (`bg`, `accent`, `ok` …) are still in the file with today's values, because today's
screens read them. Each one names in `becomes` what takes its place. `accent` becomes three things:
`text` for what can be pressed, `place` for where you are, `run` for what works.

## Type

- **IBM Plex Mono**, 14 px on a line of 20, regular and semibold. A letter is 8.4 px wide, so a
  letter is a cell. All text is in it: titles, conversation, buttons.
- A page's own title (a session's or a machine's name on its page) is 17 semibold. The hub's figures
  are 30 semibold. There is no other size on a screen.
- **Anek Devanagari** for the Hindi, weight 600, width 92. The font is variable (weight and width).
- सारथी at the head of a page is **drawn, not typed**: a word cut like brick. Take its path from
  `nix run .#design -- paths`.

Why Plex Mono: a mono face makes the phone and the terminal one thing, and this one is easy to read
at 14 px. Why Anek: its headline and its own Latin capitals stand at one height, and it has a width
axis, so a long word can be set narrower.

Bold means *this is the thing itself*: a title, a value, a number that counts. It is never used for
a sentence.

## Guides and distances

![The phone's guides](img/guides.webp)

A phone screen is drawn at 412 dp wide. Distances from the left edge:

| Guide | At | What lies on it |
|---|---|---|
| margin | 20 | rules, Hindi words and **every line without a sign** begin; the right margin is the same |
| sign | 28 | the **centre** of every sign and icon |
| text | 48 | the left edge of a line behind its sign, and of the lines that belong to it |
| middle | 206 | tab labels and an empty screen's sentence are centred by it |
| right | 392 | numbers, ages, arrows **end** here |

**Text begins at the margin.** Only a line that has a sign stands in, behind it, and what belongs to
that line hangs under its text: a row's second and third lines, a prompt's. A grid of 40 for the
sign and 72 for all text, as the rounds had it, left a column that was empty on most lines and 32
letters on a folded phone; it is 38 now. What is 40 wide in a sign's place, the dial, a machine's
seal in its list and the niche, has its centre at 40 and its text at 72. The ground under code or
changed lines runs from edge to edge, with `+` and `−` at the margin.

The pictures of the phone in this document and `design/tools/phone.py` still show the older guides;
the app is what is true.

On a wider or narrower screen the first three keep their place, and *right* is the width less 20.

**Every distance is one of** 4 8 12 16 20 24 28 32 40 44 48 56 60 64 72 80 (`step` in the tokens).
**Baselines are on the 4 px base.** Work with baselines and not with boxes: a font's own box is not
where the letters are.

From baseline to baseline: 20 from a title to its second line, 24 from there to the line with the
seal, 28 to the next row's title. From the last baseline of a section it is 32 to the next rule, 20
from that rule to the headline's baseline, 40 to the first row. A row is 72 high.

Three details that made the difference between "precise" and "cheap":

- A sign beside text has its centre **5 px over the baseline**: the middle of the capitals, not the
  middle of the line box.
- **Ink meets the guide.** A letter has about 1 px of empty space at its left, so text is set 1 px
  outside its guide. A Hindi word and an icon are placed by the bounds of what is drawn, not of
  their box.
- A leaf or a wheel is centred by its drawn bounds too.

A target to touch is at least 48 by 48, also where the drawing is small. Rows are 72, the
new-session line 56, each half of the controls line 48.

## The headline

![Right, and wrong](img/headline.webp)

Every section hangs from a line, as Devanagari hangs from its headline (शिरोरेखा). It is the one
idea that holds the design together, and the owner has kept it since round 2.

- The section's rule and the Hindi word's own headline are **one line**. The rule begins at the
  margin, where the word hangs too, and goes on after it to the right edge.
- The word, the English beside it and the count share one baseline, 20 px under the rule. In Anek
  the headline is 0.638 em over the baseline, so the size is 20 ÷ 0.638 = 31.35 px. The English
  follows 12 px after the word's ink, semibold. The count or a note ends at the right guide.
- Colours: the word in its state's colour or `text-soft`; the rule in `rule`, but `attention-rule`
  for what needs you; the English always in `text`.
- **The rule stops where the word begins and goes on where it ends. Never draw it behind the word.**
  भ, थ and ध have a gap in their own headline. With a line over that gap they become other letters:
  म, य and घ. भार, load, turns into मार, a beating. Round 5 had this fault and nobody saw it.
- Vowel signs reach above the line (कार्यरत, निर्देश). They need the free space over the rule;
  nothing else may stand there.
- With the Hindi off, the rule is whole and the English stands at the margin.

In the terminal the same line is the pane's box rule: see [The terminal](#the-terminal).

## The parts

![The wheel, the signs, the border and the niche](img/ornament.webp)

**Signs.** 16 px, centred on the sign guide, on the baseline of the row's title.

| State | Form | Colour | In a terminal |
|---|---|---|---|
| needs you | a full pipal leaf, lying, its tip to the text | `attention` | `▸` |
| works | the wheel, turning, once in 8 seconds | `run-bright` | `⊕` |
| ready | the same leaf, open | `text-soft` | `▹` |
| failed | a cross | `bad` | `×` |
| your place | the full leaf, in a border or beside the chosen one | `place` | `▸`, or `▐` beside a chosen row |

**The wheel** is Konark's: eight broad spokes and eight thin ones. A broad spoke leaves the hub
narrow, swells to its widest a third of the way out, runs in a long curve to a slim neck and flares
at the rim. There are five drawings, each for a range of sizes: under 20 px, under 36, under 110,
under 420, and larger. Each smaller one leaves out a **whole element** (the beads, then the scrolls,
then the medallions, then the thin spokes) and never shows a wrong count. Use the drawing for the
size; do not scale one.

**The dial.** The wheel's rim, filled clockwise from the top. It says one thing only: **how much of
the account's five-hour window is used**. It stands at the head of the phone's pages, in *Model and
effort* and on *About*. Do not use it for another number.

**A border** is a row of leaves lying head to tail with a dot at each joint, 12 px high, a leaf 9.4
px. It always has a **whole number of leaves** (36 on the phone, 120 and 68 on the hub), takes the
seven leaf colours in order, and ends on a **corner tile**: 12 px square, edge in `rule-strong`, a
small diamond in `corner`.

**The corners on the phone** are ends. From each tile the border turns inward for two leaves, the
second smaller, and stops at a dot. Nothing joins them down the sides. (On the hub the sides are
borders too.)

**The lit leaf** is one leaf of the border, larger (14 px) and in crimson, at your place: in the
phone's lower border under the current tab (leaf 4, 13, 22 or 31, counted from 0), in a session's
upper border at the place in the conversation (0 the beginning, 35 the end), in the hub's left
border beside the current page. There is never more than one. Where a leaf marks a chosen line, its tip is towards
the line: at the right end it points to the left.

**The niche** is a cusped arch with halftone light in it and the full leaf inside, 56 by 36. It
appears **only where Claude asks**, once. It was tried on every row that waits, and repeated it is
noise.

**Seals.**

![Eight seals, and eight made from a name](img/seals.webp)

Whatever has a name has a seal like those of the Indus valley: an object, three strokes over it, a stone.
**The seal is the same square for everything; the object alone says the kind.**

![What stands on the seals](img/badges.webp)

| Kind | Object | Drawn in |
|---|---|---|
| a machine | one of eight animals: bull, elephant, antelope, fish, crane, gharial, hare, rhinoceros | `seals.py` |
| a person | one body in eight poses. No hair, dress, tool or trade, and in the page's own ink, never a stone's colour: nothing says who somebody is | `badges.py` |
| a client | one of eight things that carry word or that a messenger travels with: boat, cart, drum, jar, flag, letter, satchel, lantern. Never a device; what a client is, a phone or an app, stands as a word in its opened row | `badges.py` |
| an account | a punched coin with one of eight signs, in ash: an account has no colour | `badges.py` |
| a notebook | palm leaves on a cord | `badges.py` |

There are eight stones of one lightness and seven strokes. The strokes are invented and say nothing. Each
mirrors itself, so none can turn like a swastika, and none is a letter: on a person's seal it would be an
initial.

- From a name: take the SHA-256 of it. Byte 0 picks the object, byte 1 the stone, the bytes after that
  three different strokes. If one of its kind before it has that object or that stone, the next free one is
  taken. `from_name` in `design/tools/seals.py` is that rule, and the lower row of the picture was made by
  it. The upper row, the demo machines, was set by hand to show all eight.
- That rule needs an order, so that a new name never changes an old one's seal. See *What is not settled*.
- **A machine that had a pot or a boat**, as there were until 2026-12-25, has the rhinoceros or the hare in
  its place and keeps its stone and strokes. No other machine's animal changes.
- Sizes: 16 to 20 in a line of text, 24 in a session's head, 40 in a list, 56 for machines on the hub's
  page, 72 on *About*, 80 in the hub's settings, 96 on the machine's own page. **Under 28 px** the strokes
  and the halftone go and the object takes the whole tile.
- **An object takes as much of the tile as an animal does**, 11 to 29% of it, a fifth in the middle, and has
  the animals' line, 1.3 in a tile of 64. `badges` measures it and holds the clients' to it. The clients'
  first objects, phones and screens, were heavier and looked it.
- **At 20 px, without colour,** the kinds can be told by their objects. Blurred as well, which eight coins
  there are cannot be told, a person with a kite or in a tree is only a figure, and leaves come near a
  fish. So a name always stands beside a small one.
- What is off, revoked or gone has its seal without colour and with a dashed edge.
- In a terminal a seal is its figure in braille dots, five cells by two.
- The name stands beside the seal. Round 5 had the seal alone; the name came back when the owner asked for
  more information on the screen.

**Icons.** Drawn in a box of 16, one weight (1.6), round caps, no fill.

![The icons](img/icons.webp)

Permission mode is said with the prompt's own chevron: with dots it only plans, before a bar it
asks, two go ahead with edits, with the model's diamond Claude decides, three ask nothing. The model
is a diamond in a diamond, effort is five steps, an account is a coin. **An icon always has its word
beside it**, except photo, voice, send, stop, back, copy and the arrows.

**Charts.** One line of 1.5 px, dots under it, an axis, and the number beside it. No motif in a
chart. A line is in `run`; it is in `bad` only when it says something is wrong, as a disk at 90% or
more.

**Rendering.** Flat shapes. An outline is a lighter cousin of its fill and never black. Tone is made
of dots and fine lines, which a terminal can do too; there are no gradients and no shadows.

**Motion.** The wheel turns, only while an agent works, and not at all when the system asks for less motion.
The words over the tabs and the garland's light pass from tab to tab. Nothing else has been designed.

## The phone

Common to every screen: a strip of `shade` at the top to y 40 and at the bottom from y 880 of 916,
the two borders on those lines with tiles at x 8 and 404, `ground` between them. The clock and the
home indicator are the system's.

Heights on a screen of 916, as baselines unless it says otherwise. A taller or shorter screen keeps
the distances to its own top and bottom, and the middle gives.

| From the top | | From the bottom | |
|---|---|---|---|
| 28 | the system's clock | edge at 916 − 36 = 880 | lower border |
| edge at 40 | upper border; it runs from x 16 to 396 | 852 | tabs, or the controls under the prompt |
| 80 | wheel, सारथी, window; or back, title, seal | rule at 824 | over the tabs or the controls |
| 100 | a session's second line | 768 to 824 | the area over the tabs |
| 120 | what the list shows | 792 | the prompt's own line |
| 144 | the first line of a conversation | 752 | the prompt's headline |

**Agents** (the first picture). The order is the order of urgency: *needs you*, *failed*, *working*,
*ready*. A section with nothing in it is not shown.

1. The wheel as dial, सारथी, and the window as a number, on baseline 80.
2. What is shown: "all 6 sessions, 3 of 4 machines", with an arrow that opens the filter. Its sign is three lines that
   grow shorter, a sieve, and not the prompt's chevron. Baseline 120.
3. The sections. A row has three lines: title and age; one line that says *what it wants* or *what
   it last said*; seal, machine, `repository:branch` and account. The second line is in `attention`
   when it waits for you.
4. *begun by yajna*, folded, under a hairline: what an app began, or runs on a node of its own, is the app's and
   stays out of the way. A request of one comes up among what needs you like any other.
5. The area over the tabs, then the tabs. The list scrolls under them.

Five sessions that wait are five plain rows. They must look calm.

**The area over the tabs** is on every tab and carries what the tab is for: a new session, a new project,
a new shell, the search of the settings. In a place deeper in a tab it carries that place's: a shell on
*this* machine, a project in *this* notebook, the search of every session in history. In a session and in a shell it is not
there; they have a line of their own at the foot. It is 64 high across the whole width, under **a sheet's own
border** and its strip of shade. Closed, that border has 40% of its strength, so that it and the page's
own under the tabs do not weigh the same; it comes to full as the sheet opens. In it: an arrow that points up,
the word in both languages, and at the right where it would be done. It has no cursor. It is the closed edge of a sheet: a tap
or a drag upwards brings the rest up from it, the edge under the finger; a drag down, a tap beside it or back
closes it and keeps what was written. It is a line and not a button because it begins something and does nothing yet; what
does it is [the button](#buttons) at the open sheet's foot. Where the act cannot be done the words are dim and say why.
(A tile in the middle of the border was there for one build: [we had misread the owner](history.md#on-the-phone-the-seventh-build-in-the-hand).)

**From tab to tab one thing changes.** The area's border, ground and arrow stay. The words in it go 24 the way
of the tabs and are gone before the others come, so that two are never read over each other, and the
garland's light passes along the border from leaf to leaf, which stay where they are. One clock drives
both, 260 ms, and turns round from where it is when another tab is touched meanwhile. The page itself is
there at once. With the system's animations off all of it is.

**Tabs**: agents, yajna, machines, more. Words, no icons. Under the chosen one the border comes up in a
**garland**: the crimson leaf at 15 and three leaves at each side of it at 12.4, 11.2 and 10, from
`text-soft` back to their own colour. (`nix run .#design -- tabs` draws it beside the two that were not
chosen.)

**Projects.** Every session belongs to one; it is the label `project`. A new session's sheet has a line
for it, filled in from what its folder's sessions belong to. A session without one says so on a third line
of its head, "which project is this?", and never more loudly. The sheet that opens has the likely one
first, then the others, then a line for a new one. From 80% on the head also has a line in `attention` with how
full the context is; under it all that is left of the head with little height is the title.

**History** (इतिहास) is by project, each a line of 40 with how many live and how many in all, *without a
project* first and in `attention`. It opens under itself, by day inside. There several are chosen by touch
and given a project with the page's main act. After the projects, under a hairline, a line for each app with the sessions it
began; they are in no project's count of what is open here.

**Machines** (यंत्र) are the person's. A node that lives in an app is none: it stands under अनुप्रयोग, *apps*, by the app's
name, with what the node is called under it.

**Notebooks** (पुस्तिका). The machine with its seal, its notebooks under it: name, *many projects* or *one
project*, and the path. A notebook's own pages are yajna's; the app gives them a head with *files* and
*reload* and stays out of the way.

**Usage** (उपयोग). The span in quiet words, what it is counted *by*, the sum in two lines, then each with its
tokens, its time and turns, and its share as a line of 3 in `run` on `rule`. A tap shows what the hub knows
of it, a word of 96 and what it says.

**Settings.** Four parts, *general*, *agents*, *yajna*, *machines*, as words over them. Each has its headlines:
केंद्र, रूप, सूचना, परिचय in *general*. **A setting is one line**: a word and what it is. *on* is in `run-bright`
and *off* in `text-dim`, and the tap itself switches it; what opens has its arrow. A sentence under it only
where the word does not say enough. What needs the owner is in `attention`. A part with nothing in it says
what will stand there. The act over the tabs searches them all, by name, by what they do and by other words for them: one that is on or off
is switched where it is found, any other is gone to and opened. A form is a line for each thing: its name in `text-dim`, the prompt's chevron, the
line itself; what is secret has *show* at its right.

**A shell** (टर्मिनल) stands between the borders like any page: its own title, its machine, the way back; behind
the title what can be done with it. The keys that a phone's keyboard lacks lie on a ledge of 48 on `surface`
under a `text-soft` line, and there are no tabs. A terminal's ground and text are the theme's, by day
dusk's, as programs choose their colours for a dark screen.

**Unfolded, a place takes both panes**: the list at the left with the leaf at what was chosen (a machine, which
has a seal in that place, lies on `surface`), and that at the right. The area over the tabs stays under the
list. *hide list* gives the right one the width and *split* puts another place beside it. A session chosen
from *agents* has its steps there instead.

**What is told of something** (*about a session*, an account, usage) is a word of 96 in `text-dim` and beside it
as many lines as it takes, in `text-soft`; in `text` where a touch changes it.

**When nobody waits and nobody works**: विश्राम, all quiet, and the plan of a Nalanda monastery, its
cells empty round a court. "Nobody is waiting for you."

**A session.** The title and `repository:branch on machine`, the seal at the right. Then the
conversation as a terminal has it: what you said behind a chevron, what Claude said without a sign,
and **the steps between two things it said folded into one line**: "20 steps, 8 edits, 4 failed".

**Steps** are the same in the talk and in the sheet: a line of 1 px in `rule-strong` goes down the signs'
line from the fold to the last step, and each step hangs from it by the sign of what it did, a break of 11
at each side of the sign. From one step to the next are 38. A step is one line: what it changed in `text`,
what it ran in `text-soft`, what it only read or searched in `text-dim`, sign and words alike, and at the
right what came of it. **Like ones together** (the owner's choice, variant C): steps of one kind that follow each other
and went well are one line, each file once with how often, `queue.rs ×2, job.rs`, and what came of all; it opens to them. An agent, what
failed and what still runs stand alone. What failed has its sign in `bad`, the word *failed* and its reason under it. A step
opens alone: its changed lines on `run-wash` and `bad-wash`, or what it printed on `surface`, begin at 40
and so hang from the line, which goes on past them to the next sign; 20 under them is where it ends. What a
machine does has ten signs, by the core's kinds of tools: `shell`, `read`, `edit`, `write`, `find`, `web`,
`agent`, `todo`, `question`, and `tool` for any other. On a page of 344 a step's line has 32 letters, where it had
36 without a sign.

**A turn's line** stands over each turn and belongs to the talk: 40 high on the talk's ground with a hairline
under it, all the steps the turn took at the left and an arrow for their sheet. It stays at the head while
its turn is read, and the next one's pushes it out. Once the prompt has left at the top its words are on
the line, behind the chevron, with the number short beside them ("43 steps ×5"), and a tap on them goes back
to it. A turn of one step or none has its time there. The only stretch of a turn says "the steps", as the
line over it has their number. While a turn runs the number goes up and nothing moves. The
owner had both in the hand and the one that scrolls went.

Times and *copy* are dim
under a reply. A turn that is over says its time and its cost; a tap adds the tokens.

**When Claude asks**, प्रश्न hangs over the prompt with the niche: the question in semibold, the
answers numbered in `attention` with a dim line of explanation, and **your own words as the last
answer**, behind the prompt's chevron. It is one list, not a box and a prompt. The numbers are what
you would type in a terminal. Over the question stand its header and, where it is so, *pick several*, dim.
Of several requests **one is shown at a time**, the oldest, and a line in `attention` goes to the next. The pane
takes three quarters of the height at most, so that what was said before stays in sight; what is asked scrolls
in it, and *allow* and *deny* never do. With less than 640 of height, counted in the letters' own size, those
two stand beside each other; under 450 the headline, the niche and what is under the hairline step aside. What was
answered is at 45% until the hub has closed it, *taken* in its age's place.

**Several questions are asked one at a time.** Over the question stand the names of all, by their headers: a tick before one that is
answered, a dot before one that is open, and the one that is shown in semibold over a line in `attention`. So one sees where one is by more
than colour, and the tick's place is there from the start: nothing moves as they are answered. A touch goes to any. They go on in a second line;
with large letters or the keyboard up they are one line that scrolls. Without a header it is *question 2*, and two with the same have
their numbers. The headline says *2 of 4*. An answer goes on by itself to the next that is open, sideways in 260 ms, and the first 0.4 s there take no
touch; where several may be picked *go on to name* does it. A number or words on the prompt's line answer the question that is shown.
The last page has all of them with their answers, each of which a touch changes, and only there *answer* sends. What scrolls under a button has a hairline
at its foot while there is more. A single question has none of this.

**The prompt**, निर्देश.

![The prompt at rest, while typing, while an agent works](img/prompt.webp)

- **Where the conversation ends**, the pane has a border of its own, like the page's and at its full strength, 14 under
  a strip of `shade` at which the talk is cut: the ornament says where one ends and the other begins, also over text cut in the
  middle of a line and over a change's washes. Where Claude waits for you its leaves are apricot and its tiles have an edge
  in `attention-rule`. The word stands in the line under it, as in the area over the tabs. (A line that folded round the corners
  and ran down the sides was there for three builds; the owner had it taken out.)
- **The ways through the talk** are in the headline, in place of its note, whenever the talk is not at its end:
  to the prompt before, to the next, to the end, 40 apart, in `text`. The thumb is there. The first goes to
  where the turn that is read begins and, touched again, to the one before.
- **As a session is opened** its pane comes up from where the area over the tabs was, 260 ms.
- **The steps' sheet** is the whole talk as its steps: a line to search on, words that sift, and under each turn's prompt, which stays
  at the head, its steps with what was said between them on
  a dim line under a hairline, and at its foot the ways from failure to failure. Unfolded the same list is
  a pane at the right, which can be hidden.
- A pane with a headline and no box. The loudest thing is the line you write on; its cursor is a
  crimson block.
- Under it, behind a hairline, two halves: at the left what it may do (icon and word), at the right
  what thinks (model and effort). **Neither place is ever empty**: a session that has not said its mode yet has a chevron
  with an open ring and *not known yet*, a new one *as set there*, a fork the mode of its session. Each half is a target 48 high and opens its sheet. While pressed
  it lies on `surface`; after a change it stays bright until the next reply has taken it.
- At the line's right end: photo and voice at rest; send while there is text; stop while listening;
  queue while an agent works.
- While an agent works, the pane's headline is कार्यरत in place of निर्देश: the time at its end,
  then a line with the turning wheel, what it does and *stop*, then your own line. What you write
  meanwhile is queued.
- A photo stands over the line as a small picture with a cross to remove it.

**About a session, a machine, a new session.**

![About a session, one machine, a new session](img/phone-pages.webp)

*About* opens with the session itself: its sign and title, what it waits for, the seal at 72 with
machine, folder and branch, and what it was forked from. Then विन्यास, *runs with*: what can be
changed. Then उपयोग, *usage*, drawn and not only listed: the turns on one time line, the context,
the tokens by kind with their price, the account's window. Then interrupt and fork, and **ending
apart from them, in pink, and it asks first**. Everything there is what the app knows today, except
the turns on a time line, which are in the transcript only.

*One machine* has the same order: itself, load, sessions, shells, what it runs with.

**What can be changed has one form everywhere**: icon on the sign guide, name in `text-dim`, value
in `text`, an arrow. The new-session sheet, *About* and the machine's page share it.

#### Buttons

**What a sheet or a question ends in is a button**, and nothing else is one (`Ends`): start it, fork it, open it, save it, answer,
end it. It must not look like a place to write, which stands in the same sheet: no chevron, no cursor, no line over it, and its
word in the middle, where nothing that one writes on begins. It is the filled form the hub's page has in its tables.

| | |
|---|---|
| at rest | a plate on `rule` from margin to margin, 52 high: the word in semibold and behind it in `text-soft` where or what for, *start it on heron*. For the thumb it is at the foot, 16 over the tabs or the keyboard, and the prompt never pushes it out |
| pressed | `rule-strong` |
| while it works | on `surface`, the wheel before the word, all in `text-soft`; it cannot be touched |
| not possible | no ground, a dashed edge in `rule-strong`, all in `text-dim`, and why: *answer choose first* |
| cannot be undone | `bad` on its wash with 14% of `bad` in it, 5.0 to 1 (4.7 by day) |
| with a way out | two plates of the same width, the way out at the left, the act at the right. Where the words do not fit they stand under each other, the act over the way out |

The answers to a question or a request are no buttons but its list, *1 allow*, *2 deny*, with their numbers in `attention`.

**What does something on a page** is a word behind the prompt's chevron (`Ask`), 48 high, two beside each other or, where they do not
fit, under each other: in `bad` where it cannot be undone, on a ground of `rule` while it is pressed, in `text-dim` where it is not possible. An act in the middle of a
list of others keeps the form it had: icon, word, a quiet note.

**A sheet** comes up from below with the same two borders and corners. The page behind it is dimmed
to 28%. The chosen item in a sheet has the crimson leaf.

## The terminal

![Agents in the terminal](img/terminal-agents.webp)

The TUI is the same design in cells. These pictures were drawn by kitty's own rasteriser from
`design/out/tui-*.ansi`, 100 columns by 41 rows; `cat` one of those files to see it in your own
terminal.

- `shade` behind the first four rows and the last three. Between them `ground`.
- Two cells of margin, signs in column 3, text from column 5. The list is 60 cells wide; behind a
  rule in column 64 the chosen session is shown, so that you can answer without opening it.
- A row is two lines and one line of rest. The chosen one is on `surface` with `▐` in crimson at its
  left.
- **On the phone the headline is an open line. Here it is the box rule** `─`, and where Claude asks
  the pane is a whole box. The owner chose both.
- The keys that work now are always in the last row, and the account's window at its right.

**Hindi in a terminal.** Printed plainly, kitty 0.51 gives a cluster one cell and drops vowel signs.
Its text-sizing protocol (OSC 66) draws a word whole: `\e]66;s=2:w=N:n=3:d=4;word\a`, where N is
half the cells the word takes. At three quarters of double size the word's headline falls exactly
where `─` is, and the box rule joins it. This was seen with kitty's rasteriser and not in a window:
it needs an experiment (an `EXP` page in the notebook) before the TUI is built on it.

**The plain form** has the English alone, `⊕ saarthi` for the mark, and the same cells otherwise. It
is for the Latin setting and for every terminal that does not say it has OSC
66. In 16 colours a role falls back to the `ansi` name it has in `tokens.json`; nobody has looked at
    that yet.

## The hub

![The hub's overview](img/hub.webp)

The page is wide, so the width is used for air and not for more panes. Drawn at 1280 by 728.

- **One frame** round the page, 16 px from the edge: borders on all four sides, a tile at each
  corner. It is the only ornament on the page.
- The sidebar is a plain list: the Hindi word at 11 px over the baseline, the English, a count.
  **The lit leaf in the left border** points at the current page.
- From the left edge: 44 margin, 140 the sidebar's English, 264 its counts end, a rule at 288, 320
  the page begins, 1236 it ends. Items in the sidebar are 40 apart. The first headline is on 144.
- *Overview* leads with four figures, the one that matters first (machines up), each with a sentence
  that explains it. Then machines and clients side by side. A client's requests are a line of seven
  days on one common scale, so that the lines can be compared.
- *Machines* is a table without lines between columns: seal, name, version, three charts with
  numbers, last seen.

![The hub's machines by day](img/hub-day.webp)

The other pages have not been drawn. They follow these two: one headline, one table or one row of
figures, no box.

## The words

Each pane has a Hindi word of its own, with the plain English always beside it. They are short words
a Hindi reader knows, taken from work and from the story behind the name, never a deity and never a
sacred syllable.

The owner's corrections show the taste: **plain working words over images**. कर्म, the action,
became कार्यरत, engaged in work; फल, the fruit, became परिणाम, the result; रथ, chariots, became
यंत्र, machines; लगाम, the reins, became अनुमति, permission; प्रस्थान, setting out, became नव सत्र,
new session.

| English | Hindi | Said | It means | Who |
|---|---|---|---|---|
| working | कार्यरत | kāryarat | engaged in work | **the owner** |
| ready | परिणाम | pariṇām | the result | **the owner** |
| machines | यंत्र | yantra | machine | **the owner** |
| apps | अनुप्रयोग | anuprayog | application | proposed |
| permission mode | अनुमति | anumati | permission | **the owner** |
| overview | विवरण | vivaraṇ | the account of it | **the owner** |
| new session | नव सत्र | nav satra | new session | **the owner** |
| new project | नव परियोजना | nav pariyojanā | new project | proposed |
| new shell | नव टर्मिनल | nav ṭarminal | new terminal | proposed |
| search | खोज | khoj | a search, a seeking | proposed |
| your prompt | निर्देश | nirdeś | an instruction | **the owner** |
| needs you | आज्ञा | ājñā | your word is awaited | seen, not objected to |
| Claude asks | प्रश्न | praśna | a question | seen, not objected to |
| failed | विघ्न | vighna | an obstacle on the way | seen, not objected to |
| all quiet | विश्राम | viśrām | rest | seen, not objected to |
| model | बुद्धि | buddhi | the intellect | seen, not objected to |
| load | भार | bhār | what it carries | seen, not objected to |
| people | सभा | sabhā | the assembly | seen, not objected to |
| clients | दूत | dūt | envoys | seen, not objected to |
| policies | नीति | nīti | the art of conduct | seen, not objected to |
| accounts | कोष | koṣ | the treasury | seen, not objected to |
| passkeys | मुद्रा | mudrā | the signet | seen, not objected to |
| history | इतिहास | itihās | "thus it was" | seen, not objected to |
| about | परिचय | paricay | an introduction | seen, not objected to; no screen uses it today |
| sessions | सत्र | satra | session, term | proposed; it follows from नव सत्र |
| the five hours | अवधि | avadhi | a period | proposed |
| shells | टर्मिनल | ṭarminal | terminal | proposed |
| effort | प्रयास | prayās | effort | proposed in place of तप, which sounded religious |
| refusals | अस्वीकृत | asvīkṛt | refused | proposed in place of निषेध, a signboard's word |
| runs with | विन्यास | vinyās | arrangement | proposed |
| usage | उपयोग | upayog | use | proposed |
| notebooks | पुस्तिका | pustikā | a booklet | **the owner** agreed |
| hubs | केंद्र | kendra | a centre | **the owner** agreed |
| look | रूप | rūp | a form | **the owner** agreed |
| notifications | सूचना | sūcnā | a notice | **the owner** agreed |

*Proposed* words were in the pictures of round 7 and nobody objected. That is not the same as
chosen. A new pane needs a new word: propose one or two with sound and meaning, and ask.

**सारथी** is the name and is always there, also with the Hindi off.

## Accessibility

![The four states: as they are, in grey, without green, without red](img/states.webp)

- **A setting leaves the Hindi out.** Nothing is lost with it: a Hindi word is never the only
  carrier of a meaning. To a screen reader the word is its English (`aria-label`,
  `contentDescription`), and the pair is read once.
- Every state has a form, a colour and a word in its headline.
- Contrast is measured on the drawn pixels and is 4.5 or more for all text and icons, the quiet ones
  too. The crimson leaf and the cursor are at 3.7: they mark a place that a word also names.
- With reduced motion the wheel stands still. Nothing depends on its turning.
- Targets are 48 px.
- **Text enlarged by the system** keeps the guides, and the distances between baselines grow with
  it. At 1.3 a title and the second line of a row may wrap once and the account goes under the
  machine. The Hindi word is always as large as its rule asks, 20 ÷ 0.638 of the *grown* distance:
  Android enlarges a large letter less than a small one, and the word would leave the rule. The tabs
  and the controls stop growing at 1.3. At 2.0 everything can be read and little fits.

## What is not settled

Not yet seen on hardware, so be ready to change it:

- **Dusk's ground may be a little cold.** It has a chroma of 0.0033; round 5's hub, which the owner
  found pleasant, had 0.0078 and was warmer. Look at it on the phone beside soot.
- On a dim panel or in sunlight the ornament may vanish, and on a poor panel the three nights may
  look the same but for their ends.
- The corners stand 2 px from the screen's edge. A phone with round corners may cut them.
- The Hindi's thin strokes at 18.8 px, in the new-session line.

Left open, and the builder must ask or decide, and write down which:

1. **Do the tabs show inside a session?** Built without, as drawn, for the owner to judge on the
   phone (ADR-0102). With them the prompt needs a place over the tabs, 56 px less of conversation.
2. *Settled:* the settings and *Nitya* are under *more*. That page itself nobody has drawn.
3. **The unfolded phone.** No round drew two panes. They are built as two pages side by side, each
   about as wide as the folded phone.
4. *Settled:* both borders stay at the screen's ends and the page moves between them, though the
   tall pages here are drawn at full length with the border at the end.
5. **Who keeps a machine's seal.** The phone does, in the order the hub lists the machines. Two
   phones and the hub's page can differ until the hub gives a seal when a machine enrols.
6. **Motion** when a page or a sheet opens, when a row changes its section, when an answer is sent.
7. **Which sessions have *failed*.** Nothing the hub says of a session tells it, so the section is
   drawn and never shown. The ages, too: the app has when a session started and when a request came,
   not when it was last heard of.
8. **Screens nobody drew**: a failed turn; the Claude accounts, the filter, the switcher and the shells in the
   background are built of the parts above and have not been before the owner; *about a session* is built
   without its drawn time line.
9. **The launcher icon and the favicon.** Only round 2 drew one, in colours that were rejected. The
   wheel is the mark; it has a drawing for each size. The guide's web pages still have the old look,
   too.
10. How the TUI finds out that a terminal has OSC 66, and what 16 colours look like.

### Built without a drawing

The app needed these and no round drew them. Each is made of the parts above; each is a guess until
the owner has seen it.

- **A permission to give**: आज्ञा over the prompt, the niche, *Allow Bash?*, the command whole on
  `surface`, then *1 allow* and *2 deny*, which asks for a reason on a line of its own.
- **Several answers to one question**: what is chosen has the crimson leaf at its right,
  and *answer* under a hairline sends them.
- **A session's sheet**, behind its title and seal: what the old menu had (about, the machine, find,
  wrap, copy, interrupt, fork, end). When *About* is built it takes most of this.
- **The number of sessions that wait**, beside *agents* while another tab is in front.
- **Earlier sessions**, as the last line of the list; the page *more*.
- **While something is on the prompt's line**, photo and voice move up to the headline's end. The
  drawing has *send* alone there, and then no photo could follow a word.
- **A prompt's time, edit and copy** come with a tap on it.
- **On a phone whose status bar is higher than 32**, the upper border stands 8 under the bar, and
  the lower one 8 over the navigation bar's top. With the keyboard up there is no lower border.
- **On another width** a border has a whole, odd number of leaves for each tab, so that one of them
  lies under the tab's middle: 28, 36 or 44.

- **Others that wait, inside a session**, which has no tabs to say it: the leaf in apricot and their number,
  on the signs' line under the way back. Nothing when nobody waits.
- **A page of some 345**, a folded phone or a pane of an unfolded one: a title and what a session asks
  may wrap once, and a pane's note keeps only the time. A pane has a head of its own: its name, *swap*
  and *whole*, over a hairline.
- **The hub away since the app started**: that nothing is known until it answers, why, and *try again*. Not
  विश्राम, which says that nobody waits.
- **An open call** is said by the pane; in the conversation it counts among its stretch's steps.
- **On a machine's page** *up 6 days* is not there, as no node reports it: it says how the hub reaches the
  machine. Beyond the three charts drawn, the others are behind *and 6 more*. The span is three quiet words
  at the end of *load*'s headline.

Two of the page's own rules cannot both be kept: photo and voice stand 15 apart, and each target is
48 wide. The app gives them the height, and the voice what is left to the screen's edge.

## The tools

The drawings and the checks are code in `design/tools`, run by one command from anywhere in the
repository:

```console
$ nix run .#design -- check      # must be green before a change to the design is committed
$ nix run .#design -- all        # that, and everything that can be looked at, into design/out
```

Everything is drawn from `design/tokens.json`. `design/out` is not in git; delete it when a font has
changed. `check` takes about 35 seconds.

| Step | What it catches | What it cannot see |
|---|---|---|
| `derive` | A colour in `tokens.json` that the recipe does not give: somebody changed a hex value by hand. `--write` puts the recipe's values in; then run `cargo xtask tokens`. | Whether the recipe is good |
| `align` | Anything off its guide, baseline or scale by half a pixel; a border with a cut leaf; text that touches text; a rule that does not go on from its word. It asks Chrome where each thing was drawn, on 40 screens and parts. | Whether the guides are well chosen. A thing drawn without a `data-k`. A diff's coloured lines. The terminal's cells |
| `contrast` | A word or icon under 4.5 against the pixels that are really under it. It draws the screen without its words to find them. The terminal is counted from its cells | Whether a word is understood; what a phone's panel makes of a dark colour; small Hindi strokes that are thinner than a letter's |
| `calm` | A ground or a page with too much colour. Give it any picture, a screenshot from the phone too: `nix run .#design -- calm shot.png` | Whether the page is pleasant. It tells why one is not |
| `views` | Nothing by itself: it draws the four states in grey, without green and without red, for you to look at | A real person's eyes |
| `tui` | Nothing by itself: writes the terminal's screens to `cat`, and draws them with kitty's parser and rasteriser, without a window, if kitty is on `PATH` | tmux, other terminals, a window's real colours. It uses functions of kitty's own tests, seen in 0.51 |
| `paths` | Nothing: writes every drawn shape as SVG path data to `design/out/shapes.json`, for a web page or an icon, and what the app draws of it to `android/ui/src/main/res/raw/shapes.json`, which is committed: run it when a shape changes | |
| `pictures` | Nothing: draws the pictures of this page. It fails no check, but keep them all under 1.5 MB | |
| `gallery` | Nothing: draws round 7's page again. A new round starts from a copy of `gallery.py` | |

Beside them `cargo test -p xtask` holds every theme to the limits in *Principles* and the generated
files to `tokens.json`.

The files, for who has to change a drawing: `grid.py` is the surface, its guides and the icons;
`art.py` and `shapes.py` the leaf, the wheel, the borders and the Hindi as outlines; `seals.py` the
seals; `parts.py` what screens share; `phone.py`, `hub.py`, `terminal.py` the screens; `content.py`
what they say, with invented names only; `theme.py` reads the tokens.

What no tool can do is **look**. Every fault the owner found had passed whatever checks there were
at the time. Enlarge a drawing three times and go over it before anybody else sees it.

## How to change it

- **A value** (a colour, a distance): change the recipe or the token, run `check`, look at `all`,
  change the table here, commit all of it together.
- **A new screen**: use the parts above, in the order *what waits for you*, *what it is*, *what you
  can do*. Draw it in `phone.py`, `hub.py` or `terminal.py` first and add it to `screens.py`, so
  that the checks see it. Then build it.
- **A new idea**: that is a round. `AGENTS.md` in the root says how a round goes, and
  [history.md](history.md) gets a section.
- **What the build finds wrong**: a phone is right and a drawing is not. Change the drawing and this
  page to what works.

The fonts are under the SIL Open Font License. Anek Devanagari is in `design/tools/fonts` with its
licence. IBM Plex comes from nixpkgs; its name is reserved, so a cut-down copy of it must not be
committed or shipped under that name.
