# How the design came to be

Seven rounds in two days, 24 and 25 December 2026. In each round an agent drew, another agent, the
orchestrator, wrote the brief and looked at the drawings first, and the owner judged by looking. The
design as it stands is in [README.md](README.md).

If you have two minutes, read [Rejected, and why](#rejected-and-why) and [Lessons](#lessons).

![The same six sessions in each round, 1 to 7 from the left](img/rounds.webp)

Each round's page, one HTML file with everything in it, is kept outside git. `yajna data get
<ART-…>` writes it out to `design/gallery…/index.html`.

## Before round 1

Asked to pick a direction from a description, the owner declined: *"I want to look at these things
first before making a decision. text don't convey the design to me."* That sentence made every rule
about rounds that follows.

The first tool was Paper, a drawing app that agents can use over MCP. It could make files, tokens
and artboards. It froze once, and its free plan ran out of calls on the first day with six artboards
in. A local HTML page took its place and turned out better: no quota, whole screens side by side,
opened with a click, drawn again by a script in minutes.

## Round 1: three known systems

[ART-20261225-211ek0](../../notes/artifacts/ART-20261225-211ek0-the-design-s-gallery-round-1.md)

- **Asked:** one design for all surfaces, in place of a different accent on each.
- **Shown:** *Flame test* on Material 3, *Signal* on Primer, *Ink* on Flexoki, beside today's app,
  with the same content.
- **The owner** did not choose. The answer was a mood board: Konark's wheels, Nalanda's brick, Indus
  seals, Devanagari lettering, *Spider-Verse*, a city at sunset.
- **Kept:** the method. The same six sessions on every screen, today's beside the new,
  `design/tokens.json` as the one source.
- **Rejected:** all three. They were competent and nobody's.
- **Learned:** ask for references first. The board said in a minute what three candidates could not
  find out.

## Round 2: Nalanda, flat

[ART-20261225-2124h5](../../notes/artifacts/ART-20261225-2124h5-the-design-s-gallery-round-2.md)

- **Asked:** one direction from the board. Nalanda leads, Devanagari throughout with a setting for
  Latin, motifs that do a job.
- **Shown:** flat plum, orange and yellow; whole lit rows for what waits; brick walls as meters; the
  wheel; सारथी in three cuts; the section that hangs from its headline; a seal for each machine.
- **The owner:** *"The logo is good, but we could use more curved shapes for the spokes. … I do like
  the brick cut font for devnagri. I don't like the color scheme at all. It also doesn't have the
  painterly feeling. … the bricks here just look like any other ordinary brick wall."*
- **Kept:** the headline, the seals, the brick-cut word, the idea of the wheel.
- **Rejected:** the palette and its flatness; the bricks; straight-sided spokes.
- **Learned:** look at the source. Our wheel had the right number of spokes and the wrong shape, and
  our wall was a schoolbook wall, because neither was drawn from the photographs.

## Round 3: paint

[ART-20261225-212wyf](../../notes/artifacts/ART-20261225-212wyf-the-design-s-gallery-round-3.md)

- **Asked:** a watercolour on the board and a terminal, made one thing.
- **Shown:** three studies with computed watercolour (paint in the margin, one brush touch to a
  word, a whole painted sheet), the wheel redrawn from the photographs with its rim as a dial,
  Nalanda's wall from a seed.
- **The owner:** *"The logo is good, and the idea to use the rim as a dial is also good. Keep this.
  Everything else pretty much is not good. … You don't have to literally paint things. Pay attention
  to how the details were rendered and colors were chosen. This is very punchy right now, we want to
  tone it down. … The way you used nalanda bricks for graphs is very bad."*
- **Kept:** the wheel as it is today; the rim as a dial.
- **Rejected:** paint, paper, washes; brick meters, for good.
- **Learned:** a reference shows *how*, not *what*. The owner had asked for a painterly look; the
  brief made paint of it, and the round went into simulating pigment. The question to ask of the
  painting was what it did with light and colour.

## Round 4: a graphic terminal

[ART-20261225-213r5b](../../notes/artifacts/ART-20261225-213r5b-the-design-s-gallery-round-4.md)

- **Asked:** from one more image, an Indian *Spider-Man* print: its structure and its colours,
  turned down; terminal first.
- **Shown:** two directions on near-black teal, *quiet* and *rendered*, each with the open headline
  and with a box rule; borders of leaves; a cusped arch; a monastery's plan for the empty screen;
  the terminal's two screens as files.
- **The owner:** *"This was better. I like the rendered one and we can build upon this. … Look at
  your own light version. The contrast there is much better and ornaments are tasteful … But in the
  dark version, it is competing for attention. … it feels a bit cluttered. … They are slightly off
  at places which makes the whole design feel inconsistent and cheap."*
- **Kept:** the rendered direction; the open line on the phone and the box rule in the terminal; the
  monastery; leaves, borders and the lit leaf.
- **Rejected:** the green ground; ornament at a contrast of 1.64; rows of four lines; the hub's
  ornament beside its sidebar.
- **Learned:** "slightly off" can be measured. The margins were 28 px at the left and 6 at the
  right, and the signs shared no centre line. We had looked at the screens and not seen it.

## Round 5: guides, air, four nights

[ART-20261225-214c37](../../notes/artifacts/ART-20261225-214c37-the-design-s-gallery-round-5.md)

- **Asked:** precision, room to breathe, a better palette, a hub that works.
- **Shown:** one set of guides and a check that fails; half the words (86 for 172); *About* and a
  machine's page for what left the rows; four nights found from contrast ratios; three answers for
  the hub.
- **The owner:** *"The round 5 design is better. We may want to add back a bit more information
  density. I like the lac color scheme for the night. I am not a fan of arch+leaf+golden shading
  motif when used repeatedly. … For the hub, I do like the 2nd option a lot."* The second option was
  one frame with corner tiles.
- **Kept:** the guides and the scale; the check; the frame on the hub; *About*; the light theme.
- **Rejected:** the arch on every row that waits; seals without names.
- **The agents picked otherwise:** the designer would have taken soot and a hub with nothing but a
  lit leaf. The owner took lac and the frame.
- **Missed by everybody:** the headline's rule ran over the Hindi word and turned ध into घ. It was
  found in round 6.

## Round 6: lac everywhere

[ART-20261225-2153ab](../../notes/artifacts/ART-20261225-2153ab-the-design-s-gallery-round-6.md)

- **Asked:** lac for all, the hub's frame with the lit leaf, a phone that takes the frame, new
  thought for the new session and the prompt, and Hindi words of saarthi's own.
- **Shown:** a redder, deeper ground with an orange mark of place; a whole frame on the phone; the
  wheel in the border as the new-session button; the prompt as a pane without a box; a table of
  words with sound and meaning.
- **The owner:** *"I don't like the new colors at all. … I think it's not about the hue, but in the
  previous iteration, for hub, on the dark background other colors felt quiet and out of the way.
  Visually it looked pleasant. With the new reddish background, it no longer looks pleasant and
  calm. … The framing doesn't really work on the mobile. … The new session button as a wheel in the
  frame is also not working."*
- **Kept:** the density (about 120 words); the hub's frame with the lit leaf; plain rows for what
  waits; the prompt as a pane; six words as the owner corrected them.
- **Rejected:** the ground; the orange mark; the frame's sides on the phone; the wheel as a button.
- **Learned:** the owner liked *lac* and disliked *more lac*. "Work it out" was read as "make it
  stronger". Measured, the hub's ground had more than twice the chroma of the liked one.

![Round 5's hub, liked](img/round-5-hub.webp)
![Round 6's hub, disliked](img/round-6-hub.webp)

## Round 7: a calm ground

[ART-20261225-215qjz](../../notes/artifacts/ART-20261225-215qjz-the-design-s-gallery-round-7.md)

- **Asked:** the principle first (a quiet ground, small colours), three nights to compare, corners
  without sides, a line for the new session, icons in the prompt, a better *About*.
- **Shown:** dusk, soot and lac, all under the measured limits; corners that turn inward and end;
  the new session as the last line of the list; five signs for permission from the prompt's chevron;
  *About* and a machine's page in one order.
- **The owner:** *"This is wonderful. I like the dusk version. Keep the other color options, we'll
  expose it in the settings as themes."*
- **Kept:** all of it. What the owner did not mention (the new-session line on a surface, the
  corners, the icons, the remaining words) counts as chosen until the owner says otherwise.

## The hub, after it was built

A page of the hub itself with invented answers, that can be clicked
beside the first version as built. Shown on 2026-12-25:
[ART-20261225-6std5t](../../notes/artifacts/ART-20261225-6std5t-the-hub-s-page-second-round.md).

- **The owner,** of the first version: *"Feedback for the hub: I don't like the sidebar items. the way we
  have hindi and latin separated is not good. We should either have only one of those or find a way to
  somehow fuse both of them as a single mark, like the way we did for all our headings. I also don't like
  the + onboarad a person or + add client buttons. we have to think about buttons properly. Also, the
  admin, theme and sign out elements at the top right can move to the bottom left inside the sidebar.
  Theme can go inside a settings page. And the setting can also live in the bottom left. I was also
  thinking of giving different entities, different class of badges we have. for examples machines will get
  animals, humans will get human shaped figures etc.. Also show a badge in the bottom left for the admin."*
- **Turned down:** the Hindi and the English of the list as two columns; an act as a word with a plus;
  name, theme and sign out at the top right.
- **What failed, in numbers:** the list's Hindi began at 44 and its English at 140, up to 78 px apart;
  in a heading it is 12, under one line. `+ onboard a person` stood where *all* and *7 days* stand, in
  their type, so an act and a link looked alike.
- **Shown:** three lists (one line over both words, Latin alone, both only where one is); three kinds of
  button (on a ground, behind the prompt's chevron, under a folded line) with every state, on a phone
  and in the app; who is here at the list's foot, no head, a settings page; a badge for each kind, told
  by its outline: seal, roundel, device, punched coin, palm leaves.
- **Our picks:** the one line, the ground, no head, people as one body in eight poses.
- **Thrown out by us:** one Hindi letter as a sign before the English; Hindi over English, which made
  fourteen lines of seven; people as heads, by trade, or in a stone's brown; coins that looked like the
  sign for users and like a trident; a notebook like a music cassette.
- **The owner,** of the round: *"Feedback for the hub: For sidebar, I like both A and C. Add a setting
  options to toggle between them. For buttons, I like a mix of A and B. The prompts for the main call to
  actions looks really nice. And A buttons looks nice and more readable inside a table. B buttons in the
  dialogs looks nicer. The buttons are not properly aligned in the people page table. I also liked the B
  buttons in the app more. Settings page looks good. Phone views of the hub also looks good. For the
  badges, I was thinking of the outer shape of everything to remain square like and also three letter
  motifs should also stay for every class. Only the object inside the square should change. Palm leaver
  for the notebooks look good."*
- **Chosen:** both lists, the choice in settings, the one line at every page by default; the prompt's
  chevron for a page's act, dialogs, questions and the app; a ground for buttons in a table; settings,
  the phone, and with them the page without a head, of which the owner said nothing; a square seal with
  three strokes for every class.
- **Turned down:** the folded line for buttons; a shape of its own for each class (roundel, free device,
  coin, bundle); the lit block as a page's act.
- **The fault the owner saw:** the names had two lines and began at the top of the row, everything else
  had one and stood in its middle, 10 px lower, and the button's column had no name. All cells stand on
  the name's line now, and `page` measures it.
- **Learned:** the owner wants one family. What told the kinds apart best in our test, an outline of its
  own, was what made them look like five sets.
- **Changed on the way:** two of the seven strokes were an H and a T. On a person's seal they would be
  taken for initials, so they are drawn anew, for machines too.

### As built

[The page](../../design/tools/built.py), live with invented answers, before the merge.

- **The owner:** *"The offboarding button on the people page looks misaligned in the context of everything
  around it. The badges for the clients don't look right. The objects are too large. also, can we use
  something else for them and not comptuers or phones? On expanding an accordion in the table, the whole
  table shifts both horizontally and vertically, which feels jarring. we can't do much about vertical
  shifts, that will happen but we can make it smooth and also only shift the rows below the accordian. We
  should be able to fix the horizontal shifts completely. Other things looks good"*
- **Changed:** what can be done with a row begins on the edge of its name; the clients have eight things
  that carry word, drawn as the animals are; columns of a set width and room kept for the scrollbar; a row
  opens in one movement of 200 ms, and nothing above it moves.
- **What failed, in numbers:** *offboard* stood 906 px from the edge its row begins on, *revoke* 756 px
  from *rotate*. The scrollbar took 15 px from the page when it came, and what opened made the browser
  work the columns out anew: 20 to 36 px among machines and people.
- **Shown beside the one taken:** a letter for every client, with eight signs on its seal. It says
  *messenger* at once, and which one only by its sign and colour.
- **Learned:** we had told "what cannot be undone" by distance. Distance reads as misalignment; colour and
  the last place are enough.

## Rejected, and why

| Idea | Round | Why it went |
|---|---|---|
| A known design system in our colours | 1 | Competent and nobody's |
| Flat plum, orange and yellow | 2 | Loud, and flat |
| A whole lit row for what waits | 2 | Loud with two, unbearable with five |
| Bricks as meters or charts | 2, 3 | A motif in a chart makes the chart worse. The owner: never |
| Watercolour, paper, washes | 3 | Took the image literally; hurts reading; is no terminal |
| Saturated indigo and ochre | 3 | Too punchy |
| A quiet variant with almost no ornament | 4 | The owner preferred the rendered one |
| A teal ground | 4 | Ground, ornament, rules and "working" were all one green |
| A border on every pane; wavy bands | 4 | Clutter; on the hub nothing resolved where they met |
| The arch and its light on each row that waits | 5 | Good once, noise when repeated |
| A seal without the machine's name | 5 | Too little to go by |
| Rows of two lines, 86 words on the screen | 5 | Too empty; the owner wanted some density back |
| Lac at full strength, a reddish ground | 6 | Neither pleasant nor calm |
| An orange mark of place | 6 | The loudest thing on the page |
| A frame round the phone's page | 6 | Its sides take the edge of a small screen |
| The wheel as the new-session button | 6 | The wheel means *works*; beside the tabs a button is taken for a tab |
| A floating or boxed new-session button | 1 to 5 | Lies over a row; belongs to nothing |
| The prompt in a box with a row of tools | today, 1 to 5 | Looked laid over the design |
| Hindi words from the chariot (reins, chariots, fruit) | 6 | The owner wrote plain working words instead |
| शंख, conch, for *shells*; तप for *effort*; निषेध for *refusals* | 6 | A joke; a religious note; a word from a signboard |
| The Hindi and the English of a list as two columns | the hub | Read as two lists |
| An act as a word with a plus | the hub | Looked like the links beside it |
| A lit block, or a folded line, for a page's act | the hub | The owner liked the prompt's line more |
| Phones and screens on the clients' seals | the hub | Too large, and of another world than the animals |
| An act alone at the far end of its row | the hub | Looked misaligned |
| A shape of its own for each class of badge | the hub | The square seal with its strokes is what they share |
| A seal's strokes that looked like letters or numerals, a leaf like a heart or a map pin, a stroke like a trident, a wash like blood | 2 to 4 | Taken out by us before the owner saw them: they said something nobody meant |

Never to be used, whatever the round: anything near a swastika (some Indus seals carry one),
deities, sacred syllables, anything traced or taken from the images on the board, Hindi as the only
carrier of a meaning.

## Lessons

**About finding out what the owner wants**

1. **Ask for references before drawing.** Then look at them for *how* they work (structure, share of
   colour, line), and say what you see before you use it.
2. **Show, never describe.** Whole screens with the same content, side by side, with the present
   one. No swatches.
3. **Take the principle out of a verdict and test it against numbers.** "It's not about the hue" was
   the most useful sentence of all rounds. It became the chroma table, and round 7.
4. **Liked does not mean more.** Rounds 3 and 6 failed by doing more of what had been praised.
5. **What the owner likes in one place explains what fails in another.** Round 4's own light theme
   had the ornament right. Compare the two in numbers.
6. **The agents' pick is worth stating and often wrong.** In rounds 3, 5 and 6 the owner chose
   against it.

**About the work**

7. **What people call cheap is misalignment.** Build the guides and a check that fails before you
   polish anything.
8. **Quiet is a number.** Contrast for ornament, chroma for the ground. A light mark on a dark
   ground weighs more than the reverse.
9. **A motif once is an accent, on each row it is noise.**
10. **Look enlarged three times, and at the meaning too.** We checked the headline's position to
    half a pixel and did not see that it changed the letters. Somebody who reads the script has to
    read the screen.
11. **A check knows only what it was told.** In rounds 4 to 6 every check was green on what the
    owner turned down.
12. **Draw from the source.** Count and measure the wheel on photographs; do not draw what you think
    it looks like.
13. **Take something out in each round and say what.** The list of what was thrown out is part of
    the report.

**About the way of working**

14. **One HTML file with everything in it** was the best way to show: no account, no quota, no
    network. A script draws it, so a change to a rule changes all screens at once.
15. **Few questions, answerable by looking**, with our pick and our doubt. At most four.
16. **Write the owner's words down the same day, as they were said.** The next round's brief starts
    with them.
17. **Mark what is settled and do not reopen it.** Each round had a list of it. That is why seven
    rounds came to an end.
18. **Never record the owner's screen.** One attempt made macOS ask for a permission: a mistake.
    The tools take their own pictures.
