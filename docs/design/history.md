# How the design came to be

Eight rounds in two days, 24 and 25 December 2026. In each round an agent drew, another agent, the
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
## On the phone: the first build

The first build of the design in the Android app, used by the owner on a Galaxy Z Fold4 on 25
December 2026.

- **The owner:** *"Fix the app icon, i think it is still using the old one. The boot animation should
  start with saarthi's logo including the devanagri text as ascii art. Dusk is warm enough. The
  corner are beautiful and the hindi text in the new session box is sharp. The new session box needs
  more work though. There is an arrow in the box which should point upwards. And the whole thing
  should open up like a sheet and should be upwards draggable. In the session screen, the separation
  between the "working" title and the last msg or scrolling msg is very clear. Also ask to confirm
  before interrupting sessions. I also think a lot of white space is wasted on the left side of the
  screen in the sessions page. It is also difficult to view and navigate the steps that the agent
  took complete a task."*
- **Settled by it:** dusk, the corners, the Hindi.
- **To build:** the icon, the logo at the start, the new session as a sheet that rises from its line,
  a question before every interrupt.
- **To draw first:** the session's left side and the steps of a long task.
- **To mend:** the edge between the conversation and the *working* pane. "Very clear" stood among
  complaints; asked, the owner confirmed that it is **not** clear.

## On the phone: the second look

[A page](../../design/tools/steps.py) of screens that scroll, shown before the second build: three answers for a
session's left side, three for the steps of a long task, two for the edge over *working*, two for the
line of a new session.

- **The owner:** *"Use you pick for the left side margin. For steps of task, use your pick with the sheets
  as well and go with your unfolded suggestion with the option to hide the step sheet. for the edge over
  working, I like the today's version, I think if we make the edge line also fold aroud the corners and
  extend a bit vertical, then it will create enough contrast. And with the step sheet dialog above it
  we'll also have enough contrast. I think the problem was when "the latest" dialog shows up, that kills
  all the contrast. And now for the new session button, I like the sheet's own border approach. we might
  want to decorate "agents" section there a bit more, right now with only the read leaf below it is too
  subtle."* And of the page with the undrawn screens: *"I'll give the feedback for next set of screens
  after this."*
- **Chosen:** text at the margin, on every page; the steps folded between what Claude said, with the sheet
  that sifts them and goes from failure to failure; unfolded, the steps in a pane of their own that can be
  hidden; the sheet's own border over a new session.
- **Turned down:** the lit lip and the surface of its own under a conversation. The pane keeps the
  conversation's ground, and its line folds round both corners and runs down a little at the sides.
- **Learned:** the edge was weak because a strip, *the latest*, stood between the talk and the line. We had
  made the line louder; the owner saw what stood in front of it.
- **Asked for:** the chosen tab needs more than its leaf.

## On the phone: the screens no round had drawn

[A page](../../design/tools/rest.py) with history, notebooks, statistics, settings and a shell, folded and
unfolded.

- **The owner:** *"In the permission mode screen, the red leaf should be pointed in the opposite direction.
  History should be by project. If a session doesn't have a project tag, then both the app and tui should ask
  the user to add or select an existing tag. I'll later run a model to tag my sessions automatically, or
  suggest ways to do this. We should have project tags for all our sessions. For shells, between the borders
  version looks better. Go with your suggestion for the unfloded case. I am not sure about the single page
  settings, we eventually might have a lot of settings. I like the current separation and organization. Also
  in most screens you showed me, there is a lot of wasted space in the left. Everything else you asked me to
  look for is working and looks great."*
- **Chosen:** history by project; a shell between the borders; unfolded, a list at the left and what was
  chosen from it at the right; notebooks, statistics and the four new words as drawn.
- **Turned down:** settings as one page, and as a list that leads. The four sections stay.
- **Said again:** the left. These screens were drawn before the margin was chosen; it holds for all.
- **New:** every session belongs to a project. One without is asked for it, and never held up by it.
- **To mend:** a leaf that marks the chosen line points **at** it. At a line's right end it pointed away.

## Buttons, for all of saarthi

Drawn for the hub by another agent, beside each other in all states.

- **The owner:** *"For buttons, I like a mix of A and B. The prompts for the main call to actions looks
  really nice. And A buttons looks nice and more readable inside a table. B buttons in the dialogs looks
  nicer. [...] I also liked the B buttons in the app more."*
- **In the app:** B, a word behind the prompt's chevron, for a page's or a sheet's main act and in every
  question that asks before something is done.

## The area over the tabs

- **The owner,** on the garland and on the acts: *"go with you suggestions. Also, for each tab, the new
  session area should also morph into the main call to action on that tab. Add some good transition effects
  there."*
- **Settled:** the garland under the chosen tab.
- **New:** the area over the tabs is on every tab, one area whose words change, and carries what that tab is
  for.

## On the phone: the third build in the hand

- **The owner:** *"for the app, in the session page, drop the vertical lines further and make meet the bottom
  corners tastefully. And then think about showing steps properly again. Opening a steps accordian in the
  transcript should show me catergory icons like bash, read etc. there should also be proper separation
  between two actions.. maybe use a timeline like thing to make it clear. Also, things should be added to
  sheet as well. Now the steps sheet right now currently feel like a part of the prompt box. which looks odd.
  because of our border which already separates the prompt box from the rest. So, try making the sheet line a
  part of the scrolling transcript. Also, I no longer have a way here to jump back to previous prompt or
  latest prompt/end of transcript."*
- **And on the steps' line, after that:** *"the steps line shouldn't scroll with the conversation. it should be
  sticky but not attached to the prompt box but rather the "transcript box". Or maybe also try the scrolling
  version."*
- **Our mistake:** the ways to the prompt before and to the end were lost when the strip went that had killed
  the edge. A way to move is not an ornament of the place it stood in.

## On the phone: the sixth build in the hand

- **The owner:** *"Feedback for the app: The main call to action in the "more section" should be search settings and
  not search old session. I think we can remove the white boundary around the prompt box and replace it with how we
  have in the home page around the main call to action there: the ornate border. And on the homepage, the prompt style
  call to action is not really working there. It works on the web but not on the app. it reads more like a text field.
  change it. The steps sheet now look nice. I'll go with variant C. But also, it doesn't show me all the steps in the
  sessoin but only the last msg. I was thinking of the sheet as the "steps view" of the whole transcript. It can start
  with the last msg. Maybe also add a search bar there? And also the msgs should be expandable in the sheet view as
  well. Now in the machine tabs I can see "yajna-rogue-node" which is not a machine but an app. We need to show them
  grouped separately. Same with the sessions launched by the apps. The permission icon is missing sometimes is some
  dialogs, for example in the fork this session dialog and in a new session with no msgs. Rest of things looks good.
  Good job."* And: *"badges looks good."* Of the terminal's two answers: *"For TUI: go with your picks."*
- **Chosen:** steps in variant C, like ones together and a failure always alone. The line of a turn stays at the head
  of the talk. The screens no round had drawn, and the badges, are good as they are.
- **Turned down:** the line that folds round the prompt's pane; a word with a cursor as the act over the tabs.
- **The act over the tabs**, three answers on all four tabs, folded and unfolded, drawn by the app
  ([ART-20261225-jpkfn9](../../notes/artifacts/ART-20261225-jpkfn9-the-act-over-the-tabs-three-answers-on-every-tab.md),
  [script](../../design/tools/area.py)): **A, the keystone**, a tile in the middle of the border with the act's sign and its words
  under it; **B, the plate**, a full ground from margin to margin; **C, the seal**, a square at the right with the words before
  it. A is in the seventh build. B is louder than what needs you; C pushes its words into a corner.
- **New:** the steps of the whole conversation in one sheet, with a search, and what was said opens in it. What an app
  runs, its node and its sessions, stands apart from the person's own.
## On the phone: a session's agents

Drawn before the app had its steps in a sheet (`agents.html`, with three answers for where agents stand) and built after, so
the drawings and the seventh build had to be brought together. The owner saw it as pictures
of the app itself ([[ART-20261225-m2n113]]), as their phone cannot run it before its hub is of the same version, and said: *"go with your picks on the
agent screens."* So these are settled: the talk in the order it happened and each agent by itself in it, the
pane the person's, the list saying how many work, the word दल.

What is other than drawn, and why:

- **An agent's start does not fold.** In the drawings the talk had few steps. Folded among twenty steps, one that hit its
  limit would be a number in a line.
- **A finished agent has no first line of its report in the list**, only its state, as the hub keeps an agent's state and not its
  words. It has them there as soon as the hub gives them.
- **The way to the next agent** has its name and that of the one before has not: two names had ten letters
  each, and said nothing.
- **"3 agents at work" goes while Claude asks something.** At 1.3 letters it left less than a line of the command to be allowed.

## Round 8: the terminal

[ART-20261225-cmdb7v](../../notes/artifacts/ART-20261225-cmdb7v-the-design-s-gallery-round-8-the-terminal.md)

- **Asked:** the TUI in the design (step G7 of the cleanup's plan). The owner's words on it are of round 4 to 7: *"a fully graphic
  capable terminal, but nevertheless a terminal first"*, calm grounds and clear edges, dusk with soot, lac and day, the headings with
  the Hindi in the line. The owner was away, so we built our pick for them to judge running.
- **Measured first** ([EXP-20261225-c28vgz](../../notes/experiments/EXP-20261225-c28vgz-what-do-terminals-and-tmux-make-of-the-design-s-hindi-its-co.md)): what kitty, tmux and Ghostty's own library make of the
  Hindi, of the signs and of being asked.
- **Shown:** six screens at 80, 120 and 200 columns, dusk and day, beside the TUI as it was, all from its own cells. **A, the open
  page**: headings on a rule with the Hindi hanging, two lines a session with rest, a timeline of steps, a box where Claude asks.
  **B, the ledger**: sections as strips, one line a session in columns, the time in a gutter, a step in one line until it is opened, the
  whole line lit where one is, agents over the prompt, sheets as drawers.
- **Built:** A, on the terminal's own ground.
- **Thrown out before anybody saw it:** Hindi as tight as its word (कोष lost its last letter: another font, another width); the page's
  keys under a sheet's keys, twice the same; rules that broke where a word had been taken off; a table 200 cells wide with
  nothing between a title and its machine.
- **Asked with it:** whose ground; two lines or one; a step's output at once or when it is opened; an edge or a lit line, each with our
  pick and our doubt.
- **The owner:** *"For TUI: go with your picks."* So A, with the terminal's own ground, two lines, the output at once and the edge.
- **Learned:** drawing the program itself, with a test that writes its cells, showed in an hour what a drawing of it had hidden:
  narrow windows, long titles, a sheet over a heading.

### In use

- **The owner,** with the page on main: *"Feedback for the hub: There is no statistics shown in the accouts
  page. I would like to know the usage metrics for the accounts. For machines, I think there are more
  metrics that we can show when expanded. same with people and clients. The rest of the fixes looks good."*
  and *"badges looks good."*
- **Built at once** on the page, without a round of proposals: what the hub knew already, chosen by the
  question it answers. *Numbers* in the README has the rules.
- **Left out** because it answers nothing: a machine's calls to the hub and their wave, its tailnet beside
  its address, when an account was heard of first.

## On the phone: the seventh build in the hand

- **The owner:** *"For home action, the previous design was fine. I was talking about what happens when you expand the home
  action. In the expanded state, at the bottom there is prompt style button that says start it. right now, that feels like a
  text field and like a proper button."* (Meant: and **not** like a proper button.) And: *"go with your picks on the agent screens. The
  hindi words are also fine for now. I might do another pass on the words later."*
- **Our mistake:** "the main call to action on the homepage" was for us the line over the tabs, and for the owner the act of the
  sheet it opens. We drew three answers to the wrong question and showed only those. When words can point at two things, both are to be shown, or it is to be asked.
- **Back:** the area over the tabs as the sixth build had it. That had an arrow and never a cursor; the cursor was the button's.
- **What a sheet ends in**, three answers in all states on the real sheets, dusk and day
  ([ART-20261225-qm5nc9](../../notes/artifacts/ART-20261225-qm5nc9-what-a-sheet-ends-in-as-a-button-three-answers-on-the-real-s.md)): **A, the plate**, filled and from margin
  to margin, as the hub's page has it in its tables; **B, the lit plate**, the text's colour as its ground; **C, the key**, no wider than its word, at the right, with an
  edge that goes down when it is pressed. A is in the eighth build. B is the loudest thing on any screen, louder than what needs
  the person; C is a small target and a new idea of depth in a flat design.
- **Chosen:** *"For button, A looks fine."*
- **Settled:** a session's agents as built, each by itself in the talk; दल; the Hindi words for now.

## On the phone: several questions at once

- **The owner:** *"I have also noticed that the claude ask prompts in the app is just a single long list. I prefer the way it is
  displayed in a tui. each question with it own section. On a long set of questions, it is hard to stay oriented in the current long
  list."* And, of the two answers described to them: *"go with A"*.
- **A, one at a time**, as Claude Code's own dialog has it, with the names of all over it and a page at the end to look them over. **B**, all in one list, each
  folded but the open one, was not drawn: the owner decided from the words.
- **Seen on the way**, and changed: a row of names whose ticks came as one answered grew from one line to two under the finger; at 1.3 letters three lines of names
  left one answer to be read; a fourth answer under the button's edge could not be known to be there.

## What is allowed, quotas and invites

Three rounds of drawings at once, on 2026-12-26, before anything of them was built: [ART-20261226-hfgmf9](../../notes/artifacts/ART-20261226-hfgmf9-what-one-sees-before-one-allows-drawn.md),
[ART-20261226-hfgry8](../../notes/artifacts/ART-20261226-hfgry8-the-quotas-screens-drawn.md) and [ART-20261226-hfgww6](../../notes/artifacts/ART-20261226-hfgww6-invites-and-joining-drawn.md). Eight questions, each with our pick.

- **The owner:** *"go will all your picks except 3: A"*.
- **What one allows** (questions 1 and 2, both A). *allow* waits until the end of the call was in view, and *deny* never waits. A notification has *Allow* only
  where its one line is all of the call; else *See all* and *Deny*. Not chosen: *allow* that says "with lines you have not seen", and one that is there because the
  notification could be opened.
- **The account's page** (question 3, **A, against our pick**): the week cut into the projects it went to, and under it each quota with a bar of its own, full when it
  is used up. We had picked one scale for all, every bar the account's week with a mark at its limit, as it is right for quotas that overlap. What the owner chose says at a
  look how near each one is to its end.
- **A session that waits for its turn** has a word of its own, प्रतीक्षा (question 4), over कार्यरत with a line under it.
- **After a refusal** one button raises the quota and sends the prompt again, with *only raise it* beside it (question 5).
- **An invite's code** stands there at once with its options beside it, over a form that is filled in first (question 6). Closing it withdraws an invite that nobody used.
- **`saarthi join` in lines**, over the sentences it had (question 7). Question 8 was not about looks.
- **Changed before they were shown:** "29% of its 30%" can be read as 29 percent *of* the 30, so it is "has used 29% of work, may use 30%". A line that is only wrapped
  looked like a command of its own, so several lines have their numbers.

## Sharing, the agent, and sessions that something else started

Three small rounds, drawn on 2026-12-26 and answered in writing on 2026-12-27: [ART-20261227-4c0r1y](../../notes/artifacts/ART-20261227-4c0r1y-an-account-that-is-shared-drawn.md),
[ART-20261227-4c0xaj](../../notes/artifacts/ART-20261227-4c0xaj-claude-or-pi-drawn.md) and [ART-20261227-4c118p](../../notes/artifacts/ART-20261227-4c118p-sessions-that-something-else-started-drawn.md).
Nine questions of looks, and two of what is right.

- **The owner:** *"go with your pick"* to each but one, and to that one: *"go with B. But if a session needs me, show it as usual in the needs you section."*
- **An account that is shared.** On its page each person is one line with a bar that is full at their limit. How much is asked in the same step as with whom, "at most 20% of the week" filled in. The other person's own part has
  the bar, full at their limit, with the account's total in a line under it. They are told when an account is shared with them, and at the end only when a session of theirs is under it. They see how full it is, what they
  used, and what everybody else did as one number. Whoever owns an account may share it, an admin or not.
- **Claude or Pi.** The agent is a line of its own in the form, and the word *pi* in the list. A machine that has Claude alone has no such line. *"Leave gemini, but we do need codex support"*, so the line lists whatever a machine says that it has.
- **Sessions that a session started** (**B, against our pick**): indented under the one that started them. We had picked each at its own state, as a request must not end up in the middle of *working*. The owner takes both: the
  family stays together, and what needs them leaves it for आज्ञा, where it still says from whom it is.
- **An app's session** says *by notes*, in the list and on its page.
- **Changed before they were shown:** "her" and "his", as the hub knows that of nobody; a sentence over the request that repeated the title of the one that waits, and with a long one pushed the command off a small screen.

## A folder that nobody trusted

One round, drawn and answered on 2026-12-27: [ART-20261227-8zrzxd](../../notes/artifacts/ART-20261227-8zrzxd-a-folder-that-nobody-trusted-drawn.md). A session that a client starts goes without the settings of a repository until its person has seen what they would run and trusts it (ADR-0114).
Shown were three ways to meet that, the page that all three lead to, what is there when it has changed, and what is there when it cannot be answered.

- **The owner**, to four questions: *"go with your picks"*.
- **It is said, and nobody is asked.** A quiet line under the session's title, and one under the folder in a new session's form. Whoever is in a hurry does nothing. Nothing rings, and nothing of it is under आज्ञा. Our doubt stays written down: somebody
  whose hooks matter to them may miss for days that they do not run.
- **Orange when a folder that was trusted has changed**, as something that one had is gone. Where the settings change every week it is orange every week.
- **The programs themselves can be read**, and not only their names: else one trusts `.claude/check.sh` without knowing what it does. What it calls in its turn is not shown, and the page says so.
- **One tap trusts, once the end was in view**, as for a command. *leave it out* never waits.
- **Changed before it was shown:** "without what tally would run", which nobody understands at a glance; what comes first is what trust gives away, in plain words; an event is said once over its hooks and not over each of forty.

## On the phone: 0.31.0 in the hand

- **The owner**, on 2026-12-27, to whether *Allow* in a notification should ask to unlock a locked phone: *"Yes, unlock first"*.
- So whoever holds the phone locked can deny, which only stops something, and cannot allow. Android has that for a button since 12. Before, *Allow* is not in a notification.

## Projects on the hub's page

One round, drawn and answered on 2026-12-27: [ART-20261227-r6rfc6](../../notes/artifacts/ART-20261227-r6rfc6-projects-on-the-hub-s-page-drawn.md). What a session was for is its label `project`, and the hub now knows who set it and by which rule (ADR-0117). Shown were two answers on the page
as it is built, with today's beside them, a member's view, the form for a rule, day and a phone.

- **The owner**, to four questions: *"go with your picks for the projects page"*.
- **A project has a page of its own**, and is no row that opens: its sessions need a filter and a way to move several at once. It is the first page of the hub that lies behind another, so its address opens it, and *back* leads to the list.
- **What is of no project is always in view**, by the folder or the repository that it began in, each a rule away. Our doubt stays written down: whoever does not want to file has it before their eyes.
- **A session that counts for two quotas** is said under the quota and under the session.
- **परियोजना**, as the app has it in *new project*; काम, work, was the plainer word.
- **What a rule would do stands over its button** before it is done, and the button says how many: *file 6 sessions*.
- **Changed as it was built:** a title leads into the app on a phone, for a session that runs, and gives the line for a terminal elsewhere, where a link would open nothing; an admin's rule for a member says *by* whom; projects of before 30 days are behind one line.

## Motion, and the one mark

One round of two pages, drawn and answered on 2026-12-27: [ART-20261227-q7pwcs](../../notes/artifacts/ART-20261227-q7pwcs-what-moves-and-what-is-felt-drawn.md), three phones that play the same moments,
and [ART-20261227-q7q1mc](../../notes/artifacts/ART-20261227-q7q1mc-the-one-mark-drawn.md), the wheel at seven places. Two answers each, beside what was there.

- **The owner:** *"For motion, go with A, and for mark go with B."* Both **against our pick**.
- **Motion: A, carried** (ADR-0118). What one touches becomes what comes: a title goes to be the page's head, a pane's border is the next one's, a row walks to its new section. B, *printed*, wrote each page line by line as a
  terminal does, and lit what was new for a second. We had picked it as the quieter one; the owner takes the one that says where a thing went.
- **What is felt** went with A: a light tick at the touch for whatever is sent, two knocks for *deny*. We had asked it apart, with B's: one knock once the hub has it.
- **The mark: B, the carved wheel.** Sixteen spokes from 24 px up, eight below, where a thin one is a third of a pixel. We had picked eight at every size, as one sign that is known again; the owner keeps Konark's count.
- **Not answered apart, and built by our pick:** the lines of a session's head are one line that opens them once there are three. The launcher stays black. The terminal has ⢎⡱ beside the name, as B had it.
- **Learned.** Of two answers we picked the plainer both times, and both times the owner took the one with more of the design's own in it. A mark is not judged at the size where it is weakest.

## After 0.31 in use

Three pages, drawn and answered on 2026-12-27 and 28: [ART-20261228-3np7mz](../../notes/artifacts/ART-20261228-3np7mz-the-earlier-sessions-the-agents-table-and-the-terminal-s-pro.md). The background shells and colour in code were drawn after them, and answered on 2026-12-28: [ART-20261228-4em4vz](../../notes/artifacts/ART-20261228-4em4vz-background-shells-and-colour-in-code-drawn.md).

- **The owner**, on 2026-12-27, having used 0.31: *"On the hub phone's view, In most sections there is wasted white space in the left column. In the webview of the hub, scrolling long content results in things going under the ornate border which
  looks ugly. For the saarthi tui, please redesign the prompt, it doesn't look nice. something is off. Also, the agent bar is the session page is too feels too small on a full width terminal. In the app, the earlier sessions page feels off when
  using. It should start with a search bar as that is the call to action in the homepage. Also, it should show all the recent session, not just the filters. filters should be accessible through a button. Also, when filters are applied, the
  number of sesssion don't change on the other filters, which should for a good UX."* And: *"In the the app, there is also an issue with the selecting models page, when there are a lot of models, the effort section is hidden, and the user
  might miss it."* The agent bar is the pane of a session's own agents: *"you interpreted right about the agent session."*
- **The left column on a phone.** What opened under a row began under the row's name, and the badge's column, 52 to 68 of 412 px, stood empty beside all of it: beside up to 75% of a page's height. It begins on the page's edge now, and at most 12% is left.
- **The border.** At the head the page went under it and came out above, at the sides a long word ran over it, a high dialog covered it. There is ground over all four sides now. We had looked at it only at rest: a check scrolls it now (`frame`).
- **The effort** stands still at the sheet's foot, and the models scroll over it.
- **The numbers beside filters** are the hub's, of all sessions and with the other filters kept. A choice that would give nothing says so. We had counted what the phone had loaded, and the projects not at all.
- **The terminal's prompt, its agents' pane and the app's earlier sessions** were drawn, two answers each. **The owner**, on 2026-12-28: *"For the prompt: The issue is not with the hindi text. I think i just need more breathing space and important
  information about the session state should be visible in one glance, so maybe it should be clustered in the left. Right now i have to glance left and right. For agent screen go with B. For earlier sessions go with A, A and A."*
- **Earlier sessions: A**, three times: they open on the list and the keyboard waits; the filters are a line each that opens, where we had picked all of them at once; the home's line says in words where it leads, where we had picked the bar itself.
  Built so. What one gets without a filter is said where nothing is found.
- **The agents: B**, a table over the talk, against our pick of a wider pane beside it.
- **The prompt: neither.** Both had taken the Hindi word from its place and moved the facts nearer, and the owner wants air and one place to look at. It is drawn once more.
- **The prompt, drawn again**: C, the facts in rows under the words, and D, all of them in one block at the left. **The owner**, the same day: *"I like D. Maybe we can switch to C on narrow terminal. Built both and give option to toggle and by default
  keep D and on narrow swithc to C"*.
- **Changed as it was built:** the block's facts keep their lines, so an empty one stays empty; the drawing had moved them up. A session's agents have no sheet any more at any width, as the table is there for both looking and picking.
- **The motion in the hand.** **The owner**, the same day: *"The app feels good, but it sometimes stutter. Also some tearing like artifact happens when i jump to the machines tab. May something happens with the graph rendering?"* It was the seals
  more than the graphs: the tone of an animal is some hundred dots, and each was drawn anew in every frame; so were the borders' leaves. They are pictures now, drawn once. And the machines' numbers change together, once the page has come.
- **Tables.** **The owner**, the same day: *"i think markdown rendereing is broken in the app. especially tables are not rendered and narrow screen the ascii tables are always mangled up"*. A table was shown as code and its strokes wrapped. It has columns
  while their words have room, else each row stands by itself, a line for each column; with large letters the column's name stands over it. One that is drawn with letters keeps its lines, whatever *wrap long lines* says.
- **The background shells.** **The owner**, the same day: *"Also, work on the background shells sheet. Selecting a single shell, doesn't really show much, also the unwrapped button there is i think not working. redesign it properly"*. The button stood
  outside of what it switches. The sheet was drawn anew: A, a list and a page for each, and B, all on one page. **The owner**: *"go with your picks"*. So A, with the command folded under what it wrote, and a shell that has been quiet said so in plain words.
- **Colour in code.** **The owner**, the same day: *"And can we add syntax highlighting to the shell commands? or in general to our transcripts? both in app and tui?"* Drawn by ink alone, A, and with three quiet colours, B. **The owner**: *"go with your picks"*. So B, the same before one allows a call, with its programs strong, and in a diff.
- **The motion in the hand, again.** **The owner**, on 2026-12-28 with dusk 16: *"I still stutters... maybe even worse for the transition between agents and machines screen."* The phone's own numbers said why: it draws 60 frames a second and saves power,
  and the frame in which a tab changed made, measured and drew the whole page. We had measured a faster machine. Such a page is made before it is asked for now. And what one looked past: a line under the pages was another object each time, so that
  Compose made every page anew with whatever changed around it.
- **To and fro.** **The owner**, the same day: *"are all the motions interruptible? like how apple use to do it, very refined and with attention to detail? When i very quickly jump back and forth between the shell sheet and prompt or agents sheet and
  prompt, it stutters as well"*. They went on from where they were, and from rest: each movement had its own clock. A thing has one place and one speed now ([ADR-0118](../decisions/ADR-0118-what-one-touches-becomes-what-comes.md)). This is the bar for what moves from here on.
- **The verdict.** **The owner**, on 2026-12-29 with dusk 19: *"It's definelty much more polished now and feels very nice. good job. There were a few stutters that i noticed, but i was kind of stress testing it. And even then, the stutters
  were not persistent and only happened ocassionaly."* Over 75 seconds on the phone, saving power, 4.0% of the frames came late where dusk 17 had 6.7%, and after the start one took over 50 ms where seven had. The two were not used alike.
- **Learned.** Four of the seven are a thing out of sight that nothing announced: under a list, under a border, behind a number that did not move.

## The menu at a slash

One page, two answers each for the terminal and the phone, that one could type in, drawn and answered on 2026-12-29: [ART-20261229-4qmbwj](../../notes/artifacts/ART-20261229-4qmbwj-the-menu-at-a-slash-drawn.md).

- **The owner**: *"build the menu for the next version"*. Who types `/` was to see the commands that this session's agent takes.
- **The terminal.** A, a list over the end of the talk, a line for each command; and B, the names where the session's facts stand, with the whole of what one does beside them. B covers nothing at 120 by 36 and cuts no description, and has seven names in view where A has twelve.
- **The phone.** A, a list in the prompt's pane; and B, the names on a ledge over the keyboard.
- **Which are first**: one's own and the project's, or the agent's own, as `/compact` would then be the 69th of 80.
- **The owner**, on the picks: *"for menu design, go with your picks"*. So A, A, and one's own and the project's first. B went in both.
- **Changed as the terminal's was built:** a skill has no word of its own, as Claude Code does not say which command is one, so it is *yours* or *project*. A server's (MCP) has. What a command takes is cut at 28 columns in the list, as Claude Code's are long, and is whole once it is in the box. The keys of the menu
  stand over *sent*, which would have hidden them for six seconds.
- **Changed as the phone's was built:** where nothing matches it does not say that it goes as a prompt, as `/clear` does not. Unfolded over the keyboard it has two and a half lines where three and a half were drawn, and the head is one line meanwhile.
- **Learned on the phone:** one whole line alone reads as if there were no other, so half a line is always in view. What closes the menu is not what puts the keyboard away.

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
| A tile in the middle of the border for the act over the tabs | the seventh build | An answer to words we had misread; the line was fine |
| Several questions in one long list | the ninth build | One does not know where one is |
| A sheet's act as a line with the prompt's chevron and a cursor | the seventh build | Reads as a field, beside a real one |
| The prompt in a box with a row of tools | today, 1 to 5 | Looked laid over the design |
| Hindi words from the chariot (reins, chariots, fruit) | 6 | The owner wrote plain working words instead |
| शंख, conch, for *shells*; तप for *effort*; निषेध for *refusals* | 6 | A joke; a religious note; a word from a signboard |
| The Hindi and the English of a list as two columns | the hub | Read as two lists |
| An act as a word with a plus | the hub | Looked like the links beside it |
| A lit block, or a folded line, for a page's act | the hub | The owner liked the prompt's line more |
| Phones and screens on the clients' seals | the hub | Too large, and of another world than the animals |
| An act alone at the far end of its row | the hub | Looked misaligned |
| A shape of its own for each class of badge | the hub | The square seal with its strokes is what they share |
| A conversation's pane on a surface of its own under a lit edge | second look | The edge had been killed by the strip in front of it; without the strip the quiet line is enough |
| History by day | the undrawn screens | Work is remembered by project |
| Settings on one page, or as a list that leads | the undrawn screens | There will be more of them, and today's four sections are good |
| A shell on the whole screen, without the borders | the undrawn screens | Four rows more were not worth the page's look |
| Every quota's bar on one scale, the account's week, with a mark at its limit | the quotas | The owner, against our pick: the week by project, and each quota full at its own end |
| *working* with "waits for its turn" as the line under it | the quotas | Nothing is being done then |
| *allow* before the end of a call was in view, with a word that it was not | what is allowed | One decides by what one sees |
| *Allow* on a notification that has to be opened to be read whole | what is allowed | Closed, its line is cut and the button stands under it |
| A form before an invite's code | the invites | One step more each time, and a second way for one's own phone |
| A list of names beside the account, with their limits among the other quotas | sharing | One person stood in two places |
| The others' part and one's own in one bar, with a mark at one's limit | sharing | The mark stands in the others' part and reads as theirs |
| The agent chosen together with the account | Claude or Pi | Who does the work was asked last, and under another name |
| π for a session of Pi | Claude or Pi | A sign to be learned, and a third agent would need one more |
| Sessions that a session started each at its own state, with "from …" | something else started | The owner, against our pick: the family stands together, and only what needs them leaves it |
| A question over the prompt, in the first session of a folder that nobody trusted | trusting a folder | It takes a third of the page, looks like a request that holds the session up, and holds nothing up |
| The folder's settings as a choice in the new session's form | trusting a folder | A session that an app or another session starts has no form, so the line on the session is needed all the same |
| A project as a row that opens | projects on the hub | Forty sessions need the page |
| The names of commands where the session's facts stand; on the phone on a ledge over the keyboard | the menu at a slash | The owner, with our pick: a list has a line for what each does |
| A seal or a colour for a project | projects on the hub | Its name says it; an account has no colour either |
| Pages written line by line, with what is new lit for a second | motion | The owner, against our pick: what one touched should become what comes |
| A page that slides in from the side; springs that swing past their end; a leaf that flies | motion | Not drawn: a session does not lie beside the list; what leaves its line looks misaligned; on its way a leaf says nothing |
| One knock, once the hub has it | motion | Went with the lines |
| A wheel of eight spokes at every size | the mark | The owner, against our pick; large, it is near to a car's |
| ☸ and ⎈ in the terminal | the mark | A religious sign, and another project's mark |
| A tile behind the wheel in a browser's tab | the mark | Takes three pixels from the wheel and looks like a seal |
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
