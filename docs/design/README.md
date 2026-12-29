# The design

This page is saarthi's design as it stands: what it should feel like, the rules with their limits,
the parts, each screen, and the tools that check it. It is written for whoever builds or changes a
screen. A change to the design changes this page in the same commit
([ADR-0102](../decisions/ADR-0102-one-design-for-phone-terminal-and-hub.md)).

[history.md](history.md) tells how it came to be, what was turned down and why. Read its two lists,
*Rejected* and *Lessons*, before you propose something new.

**The app, [the guide](#the-guide), [the hub's page](#the-hub) and [the TUI](#the-terminal) have this design**. The
pictures here are drawings, made by `design/tools` from `design/tokens.json`.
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
11. [The guide](#the-guide)
12. [The words](#the-words)
13. [Accessibility](#accessibility)
14. [What is not settled](#what-is-not-settled)
15. [The tools](#the-tools)
16. [How to change it](#how-to-change-it)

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
| **A motif does a job** | The leaf marks a state or your place, the wheel turns while an agent works, a seal names what has a name. | Take it away: if nothing is lost but looks, and it is not the border, leave it out | your eye |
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

**Code** has three colours of its own, which mean nothing else: `code-word`, a lilac, for the language's words and a command's programs;
`code-text`, a blue, for what is in quotes; `code-value`, an olive, for numbers, options and variables. What code makes, a function or a type, and
the programs are strong; a comment is `text-dim`; the rest is `text`. All three have one weight, 7.7 or more by night and 6.4 by day on each
ground that code has, and add under 0.001 to a picture's chroma. On a changed line the ground and the sign say what came and went, and
the code has its colours on it. Before one allows a call nothing in it is dim, a comment is `text-soft`, and what is coloured is what is
shown, hidden signs written out. Colour comes when the core has read the text, off the thread that draws, and then no letter moves.
What a program printed has no colours of ours.

## Type

- **IBM Plex Mono**, 14 px on a line of 20, regular and semibold. A letter is 8.4 px wide, so a
  letter is a cell. All text is in it: titles, conversation, buttons.
- **One exception, for long reading: the guide's prose is in IBM Plex Sans.** The owner saw both on
  2026-12-25 and chose it. It holds for the paragraphs, lists and tables of the guide, and nowhere
  else: what is written there in mono (code, chapters, headings, the head) is what the app has in
  mono too.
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

A target to touch is at least 48 by 48, also where the drawing is small: then the touch reaches further than what is drawn (`Modifier.reach`). Rows are 72, the
new-session line 56, each half of the controls line 48, and so is a line of a form.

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
| waits for its turn | three lines, a queue | `text-soft` | `≡` |
| ready | the same leaf, open | `text-soft` | `▹` |
| failed | a cross | `bad` | `×` |
| your place | the full leaf, in a border or beside the chosen one | `place` | `▸`, or `▐` beside a chosen row |

**The wheel** is Konark's: eight broad spokes and eight thin ones. A broad spoke leaves the hub
narrow, swells to its widest a third of the way out, runs in a long curve to a slim neck and flares
at the rim. **It is the mark**, the same one everywhere. There are four drawings, each for a range of sizes: under 24 px, under 110,
under 420, and larger. Each smaller one leaves out a **whole element** (the beads, then the carving, then the thin spokes, which
would be a third of a pixel). The two small ones have one rim, 8 and 7.5 in 50. Use the drawing for the
size; do not scale one.

| Where | How large |
|---|---|
| the launcher | two thirds of its circle, in `text` on `ground`; the same shape alone where Android colours icons |
| a notification | 20 in 24, white |
| a browser's tab | the whole 16, dark or light with the system |
| the head of the hub's page and of the guide | 40, beside सारथी; in the app's head it is the dial |
| the app's *about*, the README | 48, and 72 |
| the terminal's head | `⢎⡱`, a ring of dots in two cells; `⊕` where the terminal has no braille. `⊕` in the list still says *works* |
| the app's start | the wheel in braille, 22 cells wide |

**The dial.** The wheel's rim, filled clockwise from the top. It says one thing only: **how much of
the account's five-hour window is used**. It stands at the head of the phone's pages, in *Model and
effort*, on *About* and in each row of the hub's accounts. Do not use it for another number.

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

**Buttons.** One system in two forms, and the place says which:

![The two forms of a button, in every state](img/buttons.webp)

| Where | Form |
|---|---|
| in a table: in a row, or in the row that opened under it | **a ground of its own**, `rule`; where it cannot be undone, `bad-wash` |
| the one act a page is for | **the prompt**: a line to write on, over the list it adds to, on `surface` under a cream hairline, with the cursor that waits |
| in a dialog, and in the question asked before something is done, wherever it is asked | **the prompt's chevron** before the word; the act itself on `surface`, or on `bad-wash` when it cannot be undone |
| in the app, what a sheet or a question ends in | **a ground of its own**, from margin to margin ([the app's](#buttons)) |
| in the app, an act on a page | the prompt's chevron |

- A page has at most one main act.
- **An opened row begins on the edge of its name**: its facts, and under them on one line what can be done.
- **What cannot be undone** never stands in a list's row. It is in the opened row, the last, in `bad`, 32
  from the one before it where others are 16 apart. Pressed, it asks in its own place: the question on a
  line, the answers under it on the same edge, the safe one first and the keyboard on it.
- While it works the wheel turns in it and the word says so. What is not allowed is dashed, or dim behind
  its chevron, and says why beside it. The keyboard's place is a line of 2 px round it.
- **Not a button:** a link has a line under it and leads; your place has the leaf; a filter is a field or a
  tick; a setting is a line with its value at the end.
- `page` checks that each button has the form of its place, that a page has one main act, and that a
  row's cells, its button and its arrow stand on one line under their columns' names.

**Icons.** Drawn in a box of 16, one weight (1.6), round caps, no fill.

![The icons](img/icons.webp)

Permission mode is said with the prompt's own chevron: with dots it only plans, before a bar it
asks, two go ahead with edits, with the model's diamond Claude decides, three ask nothing. The model
is a diamond in a diamond, effort is five steps, an account is a coin, a quota the part cut out of one, what a session runs as a key. **An icon always has its word
beside it**, except photo, voice, send, stop, back, copy and the arrows.

**Charts.** One line of 1.5 px, dots under it, an axis, and the number beside it. No motif in a
chart. A line is in `run`; it is in `bad` only when it says something is wrong, as a disk at 90% or
more.

**Numbers.** Shown because somebody asks: *will this account last until its window begins anew, which
machine is busy or in trouble, who used what this week, is this token still in use*. A table's row has the
one or two that answer it, the opened row the rest, and what answers nothing is left out.

- **Numbers end on one edge** under their name: a week over a month, so that two are compared by looking
  down. Whole dollars, `4.6M`, `31 h`: two or three figures say it.
- **By what and whom** is a line under the name as long as its share, in `run` on an axis in `rule`, the
  largest first, four at most; what is over is the last, *3 more*.
- **A window** says what is used and what is left; in `attention` when it will be full before it begins anew
  if it goes on so, and when; in `bad` when it is full.
- A line over time is broken where nothing was heard.
- **What comes later has its place before it comes**, and moves nothing.

**Rendering.** Flat shapes. An outline is a lighter cousin of its fill and never black. Tone is made
of dots and fine lines, which a terminal can do too; there are no gradients and no shadows.

**Motion.** The wheel turns while an agent works, and not at all when the system asks for less motion. It turns twenty times a second, which on a phone is less than a pixel of its rim, and is not drawn anew. In the app **what one touches becomes what comes**
([ADR-0118](../decisions/ADR-0118-what-one-touches-becomes-what-comes.md)). Each thing has one place and one speed: a spring that
does not swing past its end (`springs` in the tokens) draws it from where it is, as fast as it goes, to wherever it is to go now. So whatever moves can be turned at any moment, by a touch or a finger that takes hold of it, and no movement waits for
another or begins from rest. A whole one takes as long as is said here. Three things travel, and nothing else does:

- **A session's title** goes from its row to its page's head, and back, 260 ms. What the page before held is gone in 65 as what the new one holds begins to come, which is there at 170, from 10 lower when one goes further in.
- **The border over a page's foot**, which is that of the area over the tabs, of a session's pane and of a sheet in turn, goes from where it stands to where it stands next: 260 ms, 240 for a sheet.
  What a pane or a sheet holds goes with that border and fades in once it is on its way; what was there before goes under the ground. A call or one's own words that were in the pane go up from it into the talk.
- **A row** walks to its new section over the others, 320 ms, and its sign shuts before the other one opens, in the same time. While a finger is on the list every row keeps its place.

The screen's borders and the tabs stand still, and nothing moves under a finger. A page that comes takes touches at once and the one that goes takes none; what is touched halfway goes on from where it is and as fast as it is. What fades hangs on what moves. Going back, a list is where one left it.
With Android's *remove animations* all of it is there at once.

**What is felt.** A light tick at the touch for whatever is sent: *allow*, an answer, one's words, a button that does something. Two knocks, 78 ms apart, for *deny*. Never for what arrives, nor for a way about the app. Android's own setting for the feel of a touch holds.

On the hub what changes its height does so in 200 ms, `cubic-bezier(0.2, 0, 0, 1)`: a row that opens or
closes, a question in it, a message. For less motion it is there at once.

- **Nothing moves sideways.** A table's columns are as wide as they are said to be, not as what is in
  them, and the page keeps room for the scrollbar.
- **Only what is below moves**, all of it in one movement. The pressed row stays where it is on the screen,
  also when one above it is still closing, and at the end of a page that gets shorter: the page keeps the
  room until one scrolls up. One case is left: at the very top there is nothing to scroll, and a row
  pressed within the 200 ms in which one above it closes goes up with it.
- What opens is not squeezed: it is there in full, and its lower edge comes down over it. Turned round
  halfway, it goes on from where it is.
- `opens` measures all of this on the page, at three widths, just before the page scrolls and past it.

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
   when it waits for you. **A path that has not enough room is cut at its start**, here and in the terminal's list: its end tells it from another. What a session started stands under it, 28 in, along a line of 1 from its sign, three deep at most; where there is little width, 14. A family
   is under *working* while one of it works. What waits for you leaves it for *needs you* and says there *from* whom it is, on a line of its own in `text-dim`; so does one whose starter is not
   in the list, and an app's says *by notes*. Under what started it a row says nothing: its place does.
4. *begun by yajna*, folded, under a hairline: what an app began, or runs on a node of its own, is the app's and
   stays out of the way. A request of one comes up among what needs you like any other.
5. The area over the tabs, then the tabs. The list scrolls under them.

Five sessions that wait are five plain rows. They must look calm.

**The area over the tabs** is on every tab and carries what the tab is for: a new session, a new project,
a new shell, the search of the settings. In a place deeper in a tab it carries that place's: a shell on
*this* machine, a project in *this* notebook. In a session, in a shell and over the earlier sessions it is not
there; they have a line of their own, at the foot or at the head. It is 64 high across the whole width, under **a sheet's own
border** and its strip of shade. Closed, that border has 40% of its strength, so that it and the page's
own under the tabs do not weigh the same; it comes to full as the sheet opens. In it: an arrow that points up,
the word in both languages, and at the right where it would be done. It has no cursor. It is the closed edge of a sheet: a tap
or a drag upwards brings the rest up from it, the edge under the finger; a drag down, a tap beside it or back
closes it and keeps what was written. It is a line and not a button because it begins something and does nothing yet; what
does it is [the button](#buttons) at the open sheet's foot. Where the act cannot be done the words are dim and say why.
(A tile in the middle of the border was there for one build: [we had misread the owner](history.md#on-the-phone-the-seventh-build-in-the-hand).)

**A session that another one started** has a line of its head for that one, *from Prepare release 2.4*, which leads to it, and that one *started 3 others*, with how many of them need
you in `attention`. Over a request in such a session stands that the one that started it cannot answer: only you can. Not with little height or large letters, where what is asked needs the room.

**A session's head has room for two such lines**, 24 apart. Three or more are one of 48 that names them in short, *by another, 3 started, settings out*, what needs you in `attention`; a touch opens them,
48 each, and shuts them. What stops the session or soon will stays out of it: a quota from four fifths on, and an account that is not yours any more. With little height or large letters the opened ones scroll in half of the page.

**A folder that nobody trusted** (ADR-0114). A session that goes without its folder's settings has a line of its head with the folder's sign, *tally's own settings are left out*, in `text-soft`; the new session's form has one under
its folder. Where the folder was trusted and has changed the line is in `attention`, and says so. A folder that brings nothing has no line at all. Both lead to the folder's sheet, **विश्वास**, as high as a sheet can be: first what trust gives away, *they run as you* and *a hook may also
answer for you* as the strong words; then each command whole on `surface`, under the file that it stands in and the event that starts it, each said once; what is new first, and what is as it was trusted folded. A program of the repository's own can be read, numbered, as plain text.
At the foot *1 leave it out*, which never waits, and *2 trust it*, which is dim until the end was in view. One that Claude Code has as trusted, and whose settings could send the login or the conversation elsewhere, begins with that. Where one may not trust, or the machine is away, the sheet says that alone.

**From tab to tab one thing changes.** The area's border, ground and arrow stay. The words in it go 24 the way
of the tabs and are gone before the others come, so that two are never read over each other, and the
garland's light passes along the border from leaf to leaf, which stay where they are. One place drives
both, 260 ms, and turns round from where it is, as fast as it goes, when another tab is touched meanwhile. The page itself was
made before and is there at once. With the system's animations off all of it is.

**Tabs**: agents, yajna, machines, more. Words, no icons. Under the chosen one the border comes up in a
**garland**: the crimson leaf at 15 and three leaves at each side of it at 12.4, 11.2 and 10, from
`text-soft` back to their own colour. (`nix run .#design -- tabs` draws it beside the two that were not
chosen.)

**Projects.** Every session belongs to one; it is the label `project`. A new session's sheet has a line
for it, filled in from what its folder's sessions belong to. A session without one says so on a third line
of its head, "which project is this?", and never more loudly. The sheet that opens has the likely one
first, then the others, then a line for a new one. From 80% on the head also has a line in `attention` with how
full the context is; under it all that is left of the head with little height is the title.

**Earlier sessions** (इतिहास) open on the sessions, the newest first and by day, and not on their projects. Over them the line to find one
by: 56 high from edge to edge on `surface` under a rule in `text-soft`; the keyboard waits until it is touched. At its right the button to
the filters, with how many are on. Those that are on stand under it on `rule`, 36 high, each with its cross. The filters are a line each in
a sheet and one opens at a time, its choices under it with what one would get, the most first; what would give nothing is named in one
dim line, and the sheet's button says what it comes to. Nothing found is no dead end: each filter that stands in the way can be taken
off, with what one gets then. With *without a project* on, several are chosen by touch and given one with the page's main act.
The home's last line leads here in words, with how many there are.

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

**A session's agents** (दल). Whoever scans the talk sees how each stands without opening anything, so where one was started
is never folded among the steps: the wheel while it works, then the sign `agent`, its name on two lines at most, its state at the
right, in `run` while it works and in `bad` with its reason under it when it failed. A message has an arrow, `back` for what came from an agent and
`to` for what went to it, the name in semibold and three lines of what it says in `text-soft`, on the same guides as a step. **The pane stays the
person's**: under निर्देश stands one line with the wheel, "3 agents at work", and it goes while something is asked.
The list has the order of urgency too, an agent under the one that started it, 20 further in and at most three deep, on a line in
`rule-strong`. One at work has three lines, one that is over two. **One not heard of for long is neither at work nor done**: the
sign without the wheel, *not heard of*, no time, and it is in no number. An agent's page is a session's, with *agent of …* under its name,
and its foot is a pane without a prompt: state and time, what it does, what it took, and under a hairline its place in
the list and the next one's name. While the session needs the person that pane has the border in `attention` and a line that leads
back, unless the session stands beside it.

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
answered stays as it is and the other answers step back to 30%, the leaf in the niche shuts, and *taken* stands in the age's place, until the hub has closed it.

**Several questions are asked one at a time.** Over the question stand the names of all, by their headers: a tick before one that is
answered, a dot before one that is open, and the one that is shown in semibold over a line in `attention`. So one sees where one is by more
than colour, and the tick's place is there from the start: nothing moves as they are answered. A touch goes to any. They go on in a second line;
with large letters or the keyboard up they are one line that scrolls. Without a header it is *question 2*, and two with the same have
their numbers. The headline says *2 of 4*. An answer goes on by itself to the next that is open, sideways in 260 ms, and the first 0.4 s there take no
touch; where several may be picked *go on to name* does it. A number or words on the prompt's line answer the question that is shown.
The last page has all of them with their answers, each of which a touch changes, and only there *answer* sends. What scrolls under a button has a hairline
at its foot while there is more. A single question has none of this.

**What is to be allowed is seen whole.** *allow* waits until the end of the call was in view, and *deny* never waits. The call scrolls between the question and the
answers, which keep their place. While there is more, a line in `attention` stands over them with how many lines are not in view, and a touch goes on by a page and
gives the pane the whole height; the text is cut in the middle of a line, and a bar of 4 at the edge says where one is. *allow* is then in `text-dim`, *once the rest was
seen*. A call that fits, as `ls`, has none of this.

- A command lies on `surface`; of several lines each has its number, so that a wrapped one is not taken for a command of its own. A change is its lines on their washes
  under the file's name and path, a file its lines with *the whole file*. Every other input stands by its name, one a line, and a long one over the whole width.
- **What the agent says of it** stands under it, in quotes and `text-dim`, and never in its place.
- **Its sandbox off** is said first: a cross and *its sandbox is off for this command* on `bad-wash`, which does not scroll away, then the question, *Allow Bash without its
  sandbox?*, then beside *allow*.
- What does not show by itself, as an escape or a sign that turns the writing round, is written out.
- While one writes why not, *allow* steps aside.
- **A notification** has *Allow* only when its one line is all of the call, and never without its sandbox. Else, and before Android 12, it has *See all* and *Deny*. On a locked phone *Allow* asks to unlock it, and *Deny* does not.

**Background shells.** A list and a page for each, in a sheet, or beside the talk where there is room. A row says in words how the shell goes on
or how it ended, and no more than is known, then its last line, or its first error. On the page what it wrote takes the room, on `surface` from edge to
edge, the end first and followed until a finger moves it; a line that begins as an error lies on `bad-wash`. Under it the way to the first
error and back to the end, the command folded, then the acts. That a shell is quiet is said in plain words and has no colour: a server is quiet for hours.
A program's own sixteen colours are roles of the theme here; one of its own is kept where it can be read at 4.5.

**Quotas** are met where they matter, in the words *demo has used 26% of work, may use 30%*. Never a percent of the quota beside percents of the account's window.

- **The agent** has a line under the machine where that has more than Claude, and says itself where there is one that is not. With one that takes no account of the hub's that line says so and cannot be touched, and what is different is one sentence under it. In the lists the word stands where the account does; Claude's sessions have no mark.
- **A new session** says under its account what is left for it, dim. Used up, it says so with a cross, then *use* another account and *raise it*, and the button at the
  foot has no ground.
- **A session's head** has a line for its tightest quota from four fifths on, whose name is strong: `attention`, and `bad` once it is used up.
- **While it waits for its turn** the pane is प्रतीक्षा in `text-soft` in place of कार्यरत, with the three lines of a queue where the wheel would be: nothing turns, as it
  does not work. In the list it has the same sign. A wait of under two seconds is not shown.
- **A refused turn** has the ways on under it: *raise it*, *send it again*, *go on under* another account. *raise it* opens a sheet with a bar of the whole window: used in
  `bad`, what it would get in `text-soft`, a mark at the end of it; then the amounts as words, the chosen one over the crimson line; then the button that does both, and *only raise it*.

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

**What stands under a list in a sheet stands still**, and the list scrolls over it: the effort under the models, a line to write on under the folders and the projects. So a long list hides neither that there is a second part nor what it is set to, and its place is
the same whatever is picked. A model that takes no effort says so there.

**A number beside a filter's choice** is what one would get with it in place of the one that is on, the others kept, over all sessions that there are. None is dim and cannot be touched. What is not known for all of them has no number.

**A sheet** has the same two borders and corners, and is a part of the page: its upper border comes from where that of the pane under it stands, and goes back there. The page behind it is dimmed
to 28%. A drag down, a touch beside it and *back* let it go. One that opens from another takes its place. The chosen item in a sheet has the crimson leaf.

## The terminal

![Agents in the terminal](img/terminal-agents.webp)

The TUI is the same design in cells. The picture is the drawing of round 7; what is built after it is in
`crates/cli/src/tui`, drawn cell by cell by `spikes/33-terminal-design` (`gallery.rs`, and `sessions.sh` for an open session; `shots.py`), which is how to look
at a change to it on every screen, width and theme.

- **The ground is the terminal's own** unless a theme is asked for ([ADR-0106](../decisions/ADR-0106-the-terminal-ui-in-the-design.md)).
  With a theme there is `shade` behind the first row and the last, and no line under the head.
- The mark's cell, a cell of air, the sign, a cell of air, and text from column 5. In a window of 100 columns or more
  the one under the cursor is beside the list, behind a rule.
- A row is two lines, and one line of rest where the window is high enough: its title, with where and when at the
  right end; what it says, with what it works on. History is no wider than 130 cells.
- **What is chosen has `▐` in crimson and a ground a little lighter**, as wide as its list: in lists, pickers and forms
  alike. Nothing else has either. A row of a talk has the mark alone.
- **On the phone the headline is an open line. Here it is the box rule** `─`. What Claude asks stands where one types,
  under the same rule in the colour of what needs you.
- **A step** has a sign of one cell for its kind (`$ ◦ ~ + / ↓ ⊕ ☐ ? ·`), its outcome at the right end, and `│` down to the
  next step. What folds has `›`, and `▾` when it is open.
- **`❯` is the prompt**, there and before every text that is typed; `█` in crimson is the cursor.
- A machine has its seal's three strokes, `⋈Ⅲ∧ heron`: a seal's figure would take two lines.
- A sheet lies over the page with all of it in one quiet ink, its heading in the upper edge and its keys in the lower.
- The keys that work now are always in the last row, what matters most first; what goes on beside the talk is at its
  right end. The head loses the hub's address first, then the names of the tabs one is not on. In an open session the head
  has its name and by whom it was begun, and the last row the keys, alone.

![A session's prompt with its session beside it, and its agents](img/terminal-prompt.webp)

**Where one types** (the owner, 2026-12-28: *"I like D. Maybe we can switch to C on narrow terminal."*; `tui/prompt.rs`).
How a session stands is seen at one glance, at the left, where the words begin; nothing of it is at the right end.

- **The block (D)** is 32 cells at the left, a rule, and the words beside it, no more than 110 cells of them. A fact has a line, and always
  the same one: how it stands and for how long; what it does or what is the matter; mode; context; model and effort;
  machine; folder; account; cost. A line that has nothing to say stays empty or says that it is not known *yet*, so that nothing moves. In
  a lower window the last ones go: three are left in 24 rows, seven in 30, all in 50.
- **The second line has one thing**, the most telling: that the model does not answer, a quota nearly used up, that others are answered
  first, or the step that runs.
- **The rows (C)** are the same facts in the same order under the words, one row of them in 24 rows and three in more.
- **By the window alone**: the block from 100 columns and 30 rows on, else the rows. One border, and nothing that a session does moves
  it. The other one is asked for where one prompts from the list, as one chooses it once, and is kept; a block that was asked for is there down to 80 by 24.
- **Air** over and under it: none under 30 rows, one row from there, two under it from 50.
- The effort is five steps, `▁▂▄▆█`, where the terminal has braille; elsewhere its word is enough.
- A context over 80%, a quota that is nearly used up and what waits for the person are in `attention`. A mode that asks less has its own colour, as in the talk.

**A session's agents** are a table over its talk while any works (B): name, what it does or came to, tokens, model, kind, time. Under 110
columns model and kind go, under 90 the tokens; the one that is picked has them on a line of its own. It is a third of the talk at
most, and half when one picks; the last line counts the rest.

**The menu at a slash** (A) is a list over the end of the talk, right over the prompt, which stays where it is: twelve lines from 100 columns and 30 rows on, else eight. A line has the name, what it does, what it takes in `text-dim` where
there is room, and whose it is at its end: *project*, *yours*, *extension*, *server*; the agent's own have no word. Theirs come first. What was typed stands out in each name. The one under the cursor has the mark and the ground of what is chosen, and its name whole. The box rule says *commands* and at its
end where one is, *3 of 80*. Once one is in the box, what it takes stands dim behind the cursor.

**On the phone** the pane's border rises at a `/`, and the commands stand between its headline and the line one writes on, which does not move. A command has 52: its name in semibold on the text guide, whose it is in `text-dim` at the right, and
what it does in one line of `text-soft`. Four and a half at most, always half a one, and one line of the talk stays over them. With little height the head is one line meanwhile. What a picked one takes stands dim behind the cursor.

**Its background shells** are as on the phone, in the same words: a list of three lines each, and a page for one with what it wrote first. A line that
begins as an error has `bad-wash` behind it where there are grounds, and is in `bad`. The command under it is in the colours of code, one line of it until it is unfolded.

**What it replies with and what it may do unasked** are one sheet, a heading each: बुद्धि and अनुमति. Where a low window has no room for both, the one that
the cursor is not in is a line.

**Hindi in a terminal.** Printed plainly, a word has another width in each of kitty, tmux and Ghostty, and kitty drops
its vowel signs. Its text-sizing protocol (OSC 66) draws it whole: `\e]66;s=2:w=N:n=3:d=4:h=2;word\a`, where N is
half the cells it takes. At three quarters of double size the word's headline falls exactly
where `─` is, and the box rule joins it. What is wider than its cells is cut off, so each word has some to spare. The row under
it stays free. Only kitty does this, and only outside tmux ([EXP-20261225-c28vgz](../../notes/experiments/EXP-20261225-c28vgz-what-do-terminals-and-tmux-make-of-the-design-s-hindi-its-co.md));
the TUI asks as it starts and leaves the Hindi out elsewhere.

**Fewer colours.** In 256 each role has the nearest one. In 16 it has its `ansi` name in `tokens.json`, and `text-dim` is the
terminal's own *dim*, since bright black is the ground itself in some schemes. With `NO_COLOR` what needs you and what failed is bold,
code is underlined, and the signs say the rest. The three parts of code have the text's own ink in 16: of the two colours that mean
nothing else here, blue has 1.5 to 3.9 on a dark ground and green 2.2 to 3.4 on a light one, and an option is what one has to see before
one allows. Programs and names are bold everywhere, and a changed line is told by its colour where it has no ground, but by its sign alone where
it waits to be allowed.

## The hub

![The hub's overview](img/hub.webp)

The page is wide, so the width is used for air and not for more panes. Drawn at 1280 by 728.

- **One frame** round the page, 16 px from the edge: borders on all four sides, a tile at each
  corner. It is the only ornament on the page. **Nothing goes under it**: from the window's edge to a little inside the leaves there is ground over what
  scrolls, on all four sides, and a dialog ends before it and scrolls in itself. `nix run .#design -- frame` holds it, at five widths, with a row open and words that have no end.
- There is no head. The mark stands over the list, and the page's first headline is at its height, on 46.
- **The list has one mark for each page**: the Hindi word, 21.6 px, and its own headline going on over the
  English in the same weight, 1.8 px. A choice in settings has the Hindi at the open page alone; with the
  Hindi off there is one list and the choice is grey. **The lit leaf in the left border** points at the
  open page.
- **At its foot is who is here**: badge, name, role, *settings* and *sign out*.
- From the left edge: 44 margin, 264 the list's counts end, a rule at 288, 320 the page begins, 1236 it
  ends. Items are 44 apart, 40 where they are English alone.
- *Overview* leads with four figures, the one that matters first (machines up), each with a sentence
  that explains it. Then machines and clients side by side. A client's requests are a line of seven
  days on one common scale, so that the lines can be compared.
- *Machines* is a table without lines between columns: seal, name, version, three charts with
  numbers, last seen.

![The hub's machines by day](img/hub-day.webp)

These are pictures of the page itself, in `crates/hub/src/admin`, with `design/web`. `nix run .#design --
admin` puts it into one file with invented answers, to look at without a hub, and `-- built` that with
every badge and button. The owner chose its list, its buttons and its settings in a second round on
2026-12-25: [history.md](history.md#the-hub-after-it-was-built).

- **The other pages** follow these two: one headline, one table, no box.
- *Projects* is the one page with pages behind it. The list has a month of each project on one scale, so that the large and the small can be told by their lines, then what is of no project by where it began, then every rule. A project's page
  has the figures, by whom and where, its quotas and rules, and its sessions, to filter and to move several at once. Its lists lay their rows out themselves; on a phone a row has two lines, and nothing is chosen there. What a rule would do
  is said over its button first. **A name is anybody's**: what cannot be seen in it is shown by its number, `‹202E›`, and spaces round it by quotation marks.
- *Accounts* leads with four figures as the overview does, the window that is nearest its end first. A
  row has the dial for its five hours, the only place on the hub, with the seven days and a week's worth.
- **A row opens**: of people, clients, machines, accounts, passkeys. The row has what is compared; under
  it is the rest, and what can be done.
- **An account's quotas** stand in its opened row, when it has any: the week as one bar of the whole window, cut into the projects that it went to, the most first, each
  named under it with its percent. What is no project's is named as what it is, in `rule-strong`: *elsewhere*, *no session the hub knows*, *others*. Under it each quota on a
  line, the nearest to its end first, with a bar that is full at its own limit and a mark there: `run`, from four fifths on `attention`, used up `bad` with a cross and the word.
- **An account that is shared** has a line for each person between the week and the quotas: their seal, a bar that is full at their limit, and how many sessions of theirs run under it now. Who may use all of it has no end, so their line is dotted, the whole
  week. *share it* asks with whom and how much in one step, and says in a sentence what that allows and what the other sees; *change* has the end of it at the left. The other person sees whose it is where the owner sees a seal,
  how much of their part they have used, and everybody else as one plain part of the week. No text says *her* or *his*: the hub does not know. In the app and the terminal the owner's name stands at the end of the account's line, *yours* is a bar of one's own part, and the total is words under it.
- **An invite's code stands there at once** (`dlg-invite`): the code at the left, dark on light in every theme as a camera wants it; at the right how long it is good, over a line that runs down and
  is in `attention` in the last minute, the link, and in lines what can be changed: for whom, its name, how long. A change makes a new code and ends the one before. A machine's name has to be known first, so
  a dashed square waits for it where the code will be. Whoever takes it stands in the code's place, with their seal, without a touch. Closed, an invite that nobody took is withdrawn; *leave it open* keeps it.
- **The app joins on a sheet** (`Join.kt`): the hub's name, under it its address, as whom and called what, then what that allows. A link comes from outside, so the sheet waits for a
  touch, and says when the hub is known already or when the app will leave another for it. A hub on another network is a question of its own: *go on* joins the tailnet that the link brings, *not now* leaves no trace. While the hub is silent the button counts the seconds; what went wrong is one bold line with what is still good under it.
- **Open invites** stand under the act that makes them, each with a ring that empties; those that were used or are over are behind one line. Where there never was one nothing stands there.
- **All cells of a row stand on one line**, the name's. What stands under the name (a role, a person) is as
  high with it as the badge beside them.
- **Settings**: who is here, the four themes as pictures, the system's choice, the Hindi and where it
  stands in the list, each a line with its value at the end; then the passkeys.
- **Two signs answer**: a cross in `bad` for refused or failed, an open leaf in `run-bright` for allowed
  or right. What needs you has the full leaf.
- **A field** has an edge in `rule-strong` and the crimson block.
- **A dialog** is a pane with a headline and one hairline round it, over the page dimmed to 28%.
- **Narrower**: under 1160 px the list loses its Hindi and the charts of a row their lines, the numbers
  stay; under 760 px the frame is the phone's, the mark stands over the page, and a line over the lower
  border says where one is and opens the list, with who is here at its foot. A machine's load is then in
  its opened row. **What opens under a row begins on the page's edge there**, under the badge: beside its whole height the badge's column was empty.
  Refusals are rows of their own, what and when, then who, then on what and why. Folded, an account's dial leaves its room to the name.
- **Badges** are kept in the browser, by the rule and in the hub's order at the first look, as the phone
  keeps its own. So the two can differ: see *What is not settled*, 5.

## The guide

The web site made from `docs/guide`, a page to read. No round drew it: it was built from the hub's
page and the phone's. The owner looked at it on 2026-12-25 and chose the sans for prose, the Hindi
word before the title, a larger size on the phone, a book in the page's own look, and another way to
the chapters than a word in the head. The theme is in `docs/guide/theme`;
`docs/guide/drawn.py` takes colours, shapes and fonts from here when the site is built. Look at it
with `nix build .#docs` and `result/index.html`.

- **The frame** is the hub's, fixed to the window, and the page moves inside it. It is 1440 px wide
  at most and stands in the middle of a wider screen. Under 760 px it is the phone's: two lines with
  strips of `shade` outside them, and corners that end.
- **The lit leaf** stands beside the open chapter; with the chapters folded, beside the sign that opens
  them. On a phone it is in the upper border and says how far the page has been read, as in a session.
- **The head**: wheel, सारथी, *guide*, and two words: *search*, *theme*. No icons. On a phone it goes
  away with the page and comes back when you scroll up.
- **The way to the chapters** belongs to them and is not in the head. On a wide window their list has
  a head of its own, `chapters ‹`, that folds it to the border, where the leaf and `›` open it again.
  On a phone it is a line over the lower border, where a thumb is: the chapter before, this chapter's
  name with the list behind it, the next one.
- **Prose is Plex Sans, 15 px on lines of 24**; on a phone one size up, 17 on 28. A line has about 70
  letters. Code, tables and rules may take 100 letters of mono, so the page is 840 wide, at the left
  as on the hub.
- **Headings hang from the headline.** A chapter's title is 17 semibold under its rule, a section's
  14 semibold under a rule, a part of a section 14 semibold without one.
- **A Hindi word** stands at the head of a chapter only when the chapter is about its thing: परिचय
  (introduction), यंत्र (a node), सत्र (sessions), अनुमति (permissions), भार (node health), उपयोग
  (statistics), टर्मिनल (the terminal), विघ्न (troubleshooting, and the page that is not there). The
  other chapters have none, nor have sections. The words are in `theme/css/general.css`. The menu
  *theme* has a switch that leaves them out, kept in the browser.
- **A link** is ink with a line under it in `rule-strong`. No colour is free to say "link".
- **Code** lies on `surface`: a block without an edge, a phone's from side to side; in a sentence the
  same ground, 4 px wider than the word at each side. This is the third use
  of `surface`. Highlighting has weight and two greys, no hue: a word of the language is semibold, a
  string `text-soft`, a comment and the `$` `text-dim`. Only a diff has colours, a change's own.
- **A table** has a hairline under each row and none between columns, labels in `text-dim`. A wide
  one scrolls in itself.
- **A note** (`> [!NOTE]` in the source) has no box: the open leaf and the word *note*, and its text
  32 px in. *Important* and *warning* have the full leaf in `attention`; *caution* the cross in `bad`.
- **Search** is a line to write on, with the prompt's chevron and the crimson block.
- **Themes**: day for a system that asks for light, dusk for every other, until the reader chooses.
- **On paper** it looks as it does here, in the theme one reads in. *The guide as a book* at a page's
  foot has a first page with the wheel, contents with page numbers, each chapter on a new page, and the
  frame, the chapter's name and the number on every page, A4 or Letter; printing one chapter makes the
  same pages of it. No heading ends a page, no code or table row that fits on a page is cut, wide code
  wraps, and a link says its page or its address. A browser can do little of this by itself
  ([EXP-20261225-3c7zmq](../../notes/experiments/EXP-20261225-3c7zmq-how-do-browsers-print-a-page-whose-ground-and-frame-go-to-th.md)),
  so `theme/press.js` makes the pages.
- **Fonts** come with the site, cut to the letters it uses. Cut, Plex may not keep its name: it is
  called *Saarthi Mono*.
- The icon in a browser's tab is the wheel's smallest drawing, dark or light with the system. A link
  to the site shows the largest one with सारथी.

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
| waits for its turn | प्रतीक्षा | pratīkṣā | a wait | **the owner** agreed |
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
| look | रूप | rūp | form, how it looks | proposed; in the hub's settings and the app's |
| about | परिचय | paricay | an introduction | seen, not objected to; no screen uses it today |
| sessions | सत्र | satra | session, term | proposed; it follows from नव सत्र |
| the five hours | अवधि | avadhi | a period | proposed |
| shells | टर्मिनल | ṭarminal | terminal | proposed |
| a session's agents | दल | dal | a team, a troop | **the owner** agreed, for now; over सहायक, a helper |
| effort | प्रयास | prayās | effort | proposed in place of तप, which sounded religious |
| refusals | अस्वीकृत | asvīkṛt | refused | proposed in place of निषेध, a signboard's word |
| runs with | विन्यास | vinyās | arrangement | proposed |
| trust | विश्वास | viśvās | trust, confidence | seen, not objected to |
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
6. **Which sessions have *failed*.** Nothing the hub says of a session tells it, so the section is
   drawn and never shown. The ages, too: the app has when a session started and when a request came,
   not when it was last heard of.
7. **Screens nobody drew**: a failed turn; the Claude accounts, the filter and the switcher
   are built of the parts above and have not been before the owner; *about a session* is built
   without its drawn time line.
8. **The TUI** in a window of Ghostty, WezTerm or Terminal.app: nobody has looked.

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
changed. `check` takes about a minute and a half.

| Step | What it catches | What it cannot see |
|---|---|---|
| `derive` | A colour in `tokens.json` that the recipe does not give: somebody changed a hex value by hand. `--write` puts the recipe's values in; then run `cargo xtask tokens`. | Whether the recipe is good |
| `align` | Anything off its guide, baseline or scale by half a pixel; a border with a cut leaf; text that touches text; a rule that does not go on from its word. It asks Chrome where each thing was drawn, on 40 screens and parts. | Whether the guides are well chosen. A thing drawn without a `data-k`. A diff's coloured lines. The terminal's cells |
| `contrast` | A word or icon under 4.5 against the pixels that are really under it. It draws the screen without its words to find them. The terminal is counted from its cells | Whether a word is understood; what a phone's panel makes of a dark colour; small Hindi strokes that are thinner than a letter's |
| `web` | `design/web`, the shapes and fonts that the hub is built with, not being what is drawn. `--write` puts the drawn ones there | `page.css` there is written by hand |
| `admin` | Nothing: puts the hub's page, as it is, into `design/out/admin.html` with invented answers, for `page` and for you | What the hub's content policy refuses; passkeys |
| `calm` | A ground or a page with too much colour. Give it any picture, a screenshot from the phone too: `nix run .#design -- calm shot.png` | Whether the page is pleasant. It tells why one is not |
| `page` | On real web pages, files or URLs: a word under 4.5, a loud ground or page, a page that scrolls sideways; a table's row whose cells, button and arrow are not on one line under their columns' names; a button in the wrong form for its place; in the four themes, at 1440, 1024 and 412. Between the hub's width and the phone's the limits of *calm* lie between theirs, and tint is counted under the words: ink itself is just over that chroma. The hub's pictures of the four themes are left out of *calm*: their colours are those themes'. `nix run .#design -- page result/index.html` | A Hindi word or a sign that CSS puts there. What is closed when the page opens. Whether anything is on a guide |
| `views` | Nothing by itself: it draws the four states in grey, without green and without red, for you to look at | A real person's eyes |
| `tui` | Nothing by itself: writes the terminal's screens to `cat`, and draws them with kitty's parser and rasteriser, without a window, if kitty is on `PATH` | tmux, other terminals, a window's real colours. It uses functions of kitty's own tests, seen in 0.51 |
| `paths` | Nothing: writes every drawn shape as SVG path data to `design/out/shapes.json`, for a web page or an icon, and what the app draws of it to `android/ui/src/main/res/raw/shapes.json`, which is committed: run it when a shape changes | |
| `pictures` | Nothing: draws the pictures of this page. It fails no check, but keep them all under 1.5 MB | |
| `gallery` | Nothing: draws round 7's page again. A new round starts from a copy of `gallery.py` | |
| `badges` | An object on a client's seal that takes more or less of the tile than the animals do. It prints the share of every class | Whether one can tell what it is |
| `opens` | A row of the hub's tables that moves anything sideways, or itself, or what is above it, when it opens, asks or closes; a jump at the end; numbers that come later and move something; what can be done off the name's edge or not on one line; movement for somebody who asked for less | Whether it feels right. Late frames are said and fail nothing: they depend on how busy the machine is |
| `forms` | The forms that share an account and give a quota on it, of an admin and of an owner who is none: each opened by its button, every field changed, sent, asked to end and closed. A script that fails, a sentence that is empty, a form that does not open or close | Whether the hub takes what is sent. The page's other forms |
| `built` | Nothing: writes the hub's page as built, live, with every badge and every state of a button, to `design/gallery-hub2` | |

Beside them `cargo test -p xtask` holds every theme to the limits in *Principles* and the generated
files to `tokens.json`.

The files, for who has to change a drawing: `grid.py` is the surface, its guides and the icons;
`art.py` and `shapes.py` the leaf, the wheel, the borders and the Hindi as outlines; `seals.py` the
seals with their animals and `badges.py` what else stands on them; `parts.py` what screens share; `phone.py`, `hub.py`, `terminal.py` the screens; `content.py`
what they say, with invented names only; `theme.py` reads the tokens. `browser.py` opens a page that
is not a drawing, and `web.py` makes what the web pages take: masks, seals, fonts, the icon.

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
