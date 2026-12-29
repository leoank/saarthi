# Sessions

The tabs at the bottom of the app are its parts: *agents*, your sessions; *yajna*, your
[notebooks](notebooks.md); *machines*, with a [shell](terminal.md) on each; and *more*, with
the settings and earlier sessions. The crimson leaf in the border under a tab says which one
you are in. Each keeps its place when you switch, and in another than *agents* a number beside
it says how many sessions need you: tap it to answer them there and then. A session has no tabs:
its foot is the prompt's. Back returns to a part's first screen, then to *agents*.

Drag up on the tabs, or in a session on the line under its prompt, for everything you have open;
a sideways swipe there steps through it.

## The home screen

*agents* is one list of live sessions across your machines, under the
[filter](#filtering), by what each needs:

- **Needs you**: sessions waiting on a permission dialog or a question, the longest first,
  each with one line on what it asks; you answer in its chat.
- **Working**, then **Ready**: the rest, busy or idle, newest first.

A session that [another one started](verbs.md#in-a-session) stands under it, a step to the right, in the order they were started,
three deep at most. Such a family is under *working* for as long as one of it works: one that is done stays there under
the one that started it until the others are done too, and the number beside *working* counts it with them. One that needs you is under *needs you* like any
other, and says there whom it is from, *from Prepare release 2.4*. So does one whose starter is not in the list, as it has ended or needs you
itself; if that one was deleted or is not yours to see, it says *by another session*. What an app that is
[installed on the hub](../building/apps.md) started says *by notes*.

A row shows the session's title and how long ago it started (for one that needs you, how long it
has waited); what it asks or last said; and the machine, by its seal and name, `repository:branch`
(or its folder) and the Claude account it runs under (`own login` for the machine's own). How it
was started and by whom is on *About this session*. A machine keeps the seal it got when this
phone first saw it.

The wheel at the top is a dial: how much of the five-hour window is used, of the account that has
used the most. Tap it for all of them. At the end of the list, *find an earlier session* opens
[all of them](#earlier-sessions).

What an **app** began, such as [yajna](notebooks.md) teaching a lesson, or runs on a node of its own, is not among them: it is
folded under *begun by yajna* at the end of the list, and among the earlier sessions you find it by who began it. When
such a session asks for something it comes up under *needs you* like any other.

### Filtering

The line under the name says what the list shows and of how many machines, *all 6 sessions, 3 of 4
machines* until you narrow it. Tap it for the filter, where each choice shows how many sessions you would get with it, the other choices kept, and applies at once. One that would give none is dim:

- **Launched by**: anyone; this phone; *by hand at a machine* (in a terminal, or under
  `saarthi run`); any client or app; *another session*; or one client or app by name. Each keeps what its sessions started too.
- **Labels**: the `key = value` labels on sessions: an app's, a directory rule's, or set by
  hand on *About this session* (see [Labels and statistics](statistics.md)). Write one as `key=value`, or
  pick one the sessions carry.
- **Machine** and **repository**, when there is more than one.

The line then says how many live sessions pass and what is set, `2 of 6: ghost001, by you`, and
the cross clears it. The filter's sheet also says which hub this is and how the phone reaches it. The filter is remembered. The [earlier sessions](#earlier-sessions)
have filters of their own.

Pull down to reload. The app keeps one stream open to the hub and
reconnects on its own with backoff when it breaks. A phone's link often drops for a
second or two, so the line says *reconnecting to …* only after about 4 seconds, or at
once when a prompt you sent is waiting on it.

## Starting a session

*new session*, over the tabs, starts Claude Code on a node, headless; on a machine that has another agent too, as [Pi](../setup/node.md#pi), the line *agent* says which, and begins with that of your last session there. What does not fit an agent is not
offered with it: Pi runs on the machine's own login or on [a model of your own](../setup/hub.md#a-model-of-your-own), in the modes that it has. In the lists its sessions say *pi* where others have their account, and Claude's say nothing.
[Codex](../setup/node.md#codex) runs in a sandbox alone: where the machine has one sandboxed profile *runs as* has it already, of several you pick one, and where it has none the sheet says so and starts nothing.
It can be used when a connected node allows it: the node must run
with at least one `--spawn-root` (see [A node](../setup/node.md#starting-sessions-from-the-app)).
Tap it, or draw it upwards, and a sheet rises from it: write what the session should do and
touch *start it*. It starts on the machine and in the folder shown, those of the last one you started. A drag
down, a tap beside the sheet or back closes it and keeps what you wrote. In it you choose:

- the **node**, when more than one allows it;
- the **directory**: one of the node's spawn roots, the directory of a live session under
  them, or any path you type below a root. With *made if it is missing* at *yes* (the
  default), a path that does not exist yet is made first;
- the **project** it belongs to (see [Projects](#projects)), filled in with what the folder's
  other sessions belong to;
- the **first prompt**, optional: left empty, the session starts idle and you type the
  first prompt in its screen;
- the **model**: Claude Code's default, the newest of a line (*Opus (latest)*, with the
  model it names now beside it), or any model the session's account can use, newest first,
  as the hub lists them from Anthropic's Models API: a new model shows up within the hour
  it is released, with no update to saarthi. It stands under the prompt, at the right.
  For Pi on the machine's own login they are Pi's own, as `pi` has them there, and the first line says which it takes when you pick none: look at that before you start, as Pi may take one whose server is not running. `saarthi models --node laptop --harness pi` prints the same;
- **runs as**, when the node has launch profiles: *the machine's user*, or a profile such
  as a sandbox (see [Sandboxed sessions](../setup/sandboxes.md)). A session
  under a profile shows its name beside it. A profile whose sandbox has less than the whole network says
  so: *no network*, or *a list of hosts*;
- the **Claude account**, when the hub holds [named tokens](../setup/hub.md#claude-accounts):
  the node's default account, another one, or *own login*, the Claude login of the machine
  itself;
- the **permissions**, under the prompt at the left: *plan* (Claude plans and changes nothing),
  *ask* (what needs approval comes to the app), *accept edits* (file edits go ahead, the rest
  asks), *auto* (Claude decides what is safe) or *bypass*, which runs every tool without asking
  anyone, as `--dangerously-skip-permissions` does. Until you choose, a session under an account
  of the hub runs in *auto*, and one under the machine's own login *as set there*, in Claude
  Code's settings on that machine.

Sending opens the new session as soon as its node has started it. It runs under the
account chosen (with no accounts at the hub, the node's own login, or a sandboxed
profile's token), as `claude -p` with its input and output owned by the node, so:

- prompts, interrupts and kill go straight to the process;
- its permission requests come to the app like any other, and wait as long as a wrapped
  session's (`--wrapped-hold-secs`); one left unanswered is denied, and Claude carries on
  without the tool. The node gives the session its hooks itself, so this works even if
  your `~/.claude/settings.json` has lost them, or the project's settings turn hooks off. If your own turn them all off
  (`disableAllHooks`) that stands: what the session would ask about is refused, and it says so at its beginning;
- **it goes by your own settings alone until you trust the folder**: without the project's hooks, servers, skills and variables, which it says at its start. `CLAUDE.md` is read. A folder that you trust in Claude Code is trusted here;
  when what it runs changes you are [asked again](../setup/trust.md#trusting-a-folder);
- it asks you its questions as any session does, over the prompt: AskUserQuestion does
  not exist in that mode, so the node gives the session a question tool of its own that
  waits for your answer (in a sandbox profile it has none, and asks in its messages);
- how full its context is after each turn is in the session's sheet, beside *about this session* (*12% full*),
  and from 80% on in its head;
- it ends if the node daemon stops, and you cannot attach a terminal to it while it
  runs. Afterwards `claude --resume` in its directory continues it.

A session of [Pi](../setup/node.md#pi) is much the same. **Your own Pi extensions are not there**, nor the project's: saarthi loads its own alone, which asks you before a call runs, as another could change the call after you allowed it. In a terminal `pi` has them as always. Its mode is known from the start and switched as Claude's is, to *bypass* too.

**To switch back from *bypass* counts from the next call on, and undoes nothing.** What ran meanwhile did so with all rights of the session, and what it left running runs on. If you do not trust what it did, end the session, look at what it changed, and start another.

A session of [Codex](../setup/node.md#codex) is started in a sandbox alone and asks before each command and each change, reading included, by its own rules. Its mode, *ask* or *bypass*, is switched between two turns.

## A session

Tap a session to open it. The conversation reads loosely like the terminal:

- what you said behind a chevron, Claude's replies as formatted text without a sign, its thinking
  folded;
- the steps Claude took between one thing it said and the next folded into a line, *20 steps, 8
  edits, 4 failed*, which a tap opens; a single step stands by itself;
- each step as one line: a file it changed, with how many lines came and went; a command by
  itself, such as `cargo test`; what it only read or searched, dimmer; with what came of it at the
  right, and for one that failed its first error line under it in pink. A tap opens the step alone:
  the changed lines on their colours, `+` and `−` at the left, a command's script and what it
  printed, an agent's task and its report; the first lines at once, and the whole thing full screen
  when you tap them;
- a question Claude asked you with your answer, which never folds;
- where Claude started an [agent](#agents-of-a-session), what for and how it stands now: *works*, *reported*,
  *limit reached*, *not heard of*; a tap goes to its conversation;
- what an agent wrote to Claude (`←` and its name) and what Claude wrote to it (`→`), with the first three lines, and
  whole when you tap it; the same for a message from another session. None is a prompt of yours;
- a turn that was interrupted or killed, and one the API refused, with its words, in pink at the turn's
  end;
- a turn refused at a [quota](../setup/hub.md#quotas), with how it can go on under it: raise the quota and send the prompt again, send
  it again, or go on under another account;
- notices from Claude Code and from saarthi (a slash command, a compaction) as quiet lines;
- a compaction as the line *Conversation compacted* and, folded under it, the summary
  Claude Code wrote for itself to carry on with, tapped to read. It is not one of your prompts: it does not
  start a turn, count as your last prompt, title a session among the earlier ones or turn up in search.

From four fifths of a quota on, the head says how much of the account the session's project has used and may use. While others are
answered before it near the end of a quota, *waits for its turn* stands over the prompt: it goes on by itself.

Opened, the steps hang from a line with a sign for what each did: a command, reading, an edit, a new file, a
search, the web, an agent, a list of things to do, or another tool. Steps of one kind that follow each other are one
line, *queue.rs ×2, job.rs +100 −6* or *git log, cargo test 2 commands*, which opens to them; what failed, what still
runs and an agent always stand alone.

Over each turn stands a line with how many **steps** it took and how many failed. It stays at the top while
you read that turn, with your prompt on it once that has scrolled away: a tap on the prompt's words goes
back to it, one on the rest opens the **steps** of the whole conversation at that turn.

They are the conversation as what was done, turn by turn: your prompt at the head of each, its steps, and between
them what Claude said on one line, which a tap shows whole, as it does the prompt. Going up brings in what is older;
the top says how far back it knows of any (*since 14:05*, or *of the whole talk*). *edits*, *failed* and *agents*
sift them, *failure before* and *next failure* go from one to the next and open it, and the line at the top searches:
files, commands, what was changed, what came back and what was said, every word of it, through the whole conversation
as it is fetched.

On an unfolded phone what you choose from a list, a machine, a notebook or an earlier session, stands at the
right of that list; *hide list* gives it the whole width. A session chosen from the home screen has the whole width, the conversation at the left
and its steps at the right, and a stretch of steps you tap in the conversation is gone to there. *hide
steps* gives the conversation the whole width, and *split* puts the session beside another
place, as the other tabs have it; the app remembers both.

### Agents of a session

Claude can start agents within a session, and those can start others. While any of them works the session is
among those that work, not among the ready ones, and its row says how many: *2 agents at work*. You are told that
it is done when the last of them is.

In the session the pane at the foot stays yours: you can write while they work. A line in it says how many do, unless
Claude asks you something, which comes first. Tap the line, or *agents* behind the title, for the list. Those at work
stand first with what each does, then those not heard of for long, then the latest to end, and one that an agent started hangs
under that agent. With each stand how long it worked, its tokens, its model and its kind, for one that is done the first words of its report, and for one that failed the reason.
When there are more than eight, *all*, *at work* and *failed* over the list sift them.

A tap on an agent, there, in the talk or among the steps, opens its conversation. It reads as the session's does, what it was
asked, its steps and its reports, but nobody writes in it: Claude does. At the foot stand how it is, and the
ways to the agent before it and the next in the list. When the session needs you meanwhile, the foot says so and
leads there. On an unfolded phone the list and an agent's conversation stand at the right, in place of the steps;
*agents* and *steps* at their head change between them.

*not heard of* is an agent that has said nothing for 20 minutes, or for two hours in the middle of a step. It may work still
or be long over; saarthi does not know, so it says neither and no longer waits for it.

While Claude is on a turn, the pane at the foot says *working*, with the tokens Claude has written
and how long since the prompt that began the turn (*3.4k tokens, 2m 14s*; opened in the middle of a
turn, the time only), and under it a turning wheel with the call it is on. The crimson leaf in the
upper border is your place in the conversation, from its beginning at the left to its end. The view
follows new output while you are at the end; scroll up to read, and three arrows in the pane's first line take you to the prompt before, to the next one
and back to the end.
Long-press any text to select and copy it.

Under a reply stand its time and *copy*, as *markdown* or as *text* (no `**`, ticks or
heading marks; a link keeps its address in brackets). Tap a prompt of yours for its time, *copy*, and
*edit*, which puts it back on the prompt's line to change
and send again, and asks first when something is written there.

The times are those Claude Code wrote. A prompt you send
stays on its line, *sending* over it, until the hub has it; it then shows in the conversation as
*sent*, until it is in the transcript. If the link is down it waits in the bar for the hub
to come back, up to 45 seconds. A link that breaks in the middle is tried again by itself, and
the prompt still goes out once. If the hub
refuses it, it stays in the bar with the reason, for you to
send again. If the hub does not answer, the prompt may have arrived: it stays too, and leaves
the bar by itself once the session shows it. You may send it again as it stands: if it had
arrived, it is not sent twice. Allowing, denying or answering a request shows no
confirmation: the request goes dim at once and leaves, and a message appears only when it did not
get through.

A session that another one started, or an app, says so under its title. Touch *from Prepare release 2.4* to go to that one, while it runs; there,
*started 3 others* has those of them that run, and says when one needs you. A request of a session that another one started is yours to answer: that
one cannot.

Under the title stand what it was begun by, what it began, and what it goes without. Three or more of these are one line, which a touch opens.
A quota that is nearly used up always has its own.

The session's title and the seal beside it open its sheet: how full its context is, and what can be asked of it. *about this
session* there puts everything known about it on one sheet: its model and effort,
machine and the tailnet it is reached over, folder, repository and branch, how it was started and by whom, the Claude account, the session
it continues, when it started and ended, its id (tap to copy), its context, its tokens
under each account that served it (two lines after a switch), its usage per model with the
cost, and how much of it the hub holds. Tap the account to move the session
to another of the hub's accounts: a running one from its next request, without a restart
(the new account writes the conversation to its cache once); an ended one when it is next
resumed. A session under the machine's own login cannot move while it runs. Time and tokens also appear under each turn.
Costs are estimates at list prices of 25 December 2026, counted once per message, subagents included.

### A folder's own settings

A project can bring hooks, servers and variables of its own. A session goes without them [until you trust the folder](../setup/trust.md#trusting-a-folder), and has a line under its title then, *tally's own settings are left out*. In the sheet
of a new session the same stands under the folder. A folder that brings nothing has no such line. **You need not do anything**: the session goes on without them.

Touch the line to see what they would run:

- first what you give away with it: these programs **run as you** on that machine, and a hook **may answer for you**, so that you are not asked;
- then each command whole, under the file that it stands in. *read check.sh* shows what a program of the folder's own says. One that is long is shown at its beginning, and says so; what a program calls in its turn is not shown;
- *trust it* can be touched once the end was in view, and *leave it out* at any time. It holds from the next start, and *start this one anew now* ends the session and goes on with it.

**When something of it has changed since**, by a pull for example, the line is orange, all of it is left out again, and what is new comes first. When it changes while you look nothing is trusted, and you see it as it is then.
A folder that is trusted has *its folder's settings* in the session's sheet, where you can also trust it no more.

Only a machine's owner can do this, and an admin.

### Finding your way

A session opens with its last 300 transcript lines; older ones come in as you scroll
towards the top, without moving what you are reading. *find in it*, in the session's sheet,
searches the session: the count shows which match of how many, *older* and *newer* step through
them (a folded turn opens to show its match), and the newest comes first. A
search brings in the session's older lines first, so it covers the whole session.

Down the right edge, a tick for each of your prompts, those on screen brighter: touch or
drag along it to see the nearest prompt, and let go to jump there.

### Wrapping long lines

A table in a reply has its columns where they fit the screen. On a narrow one each of its rows stands by itself, a line for
each column with its name before it. A table or a diagram that is drawn with letters keeps its lines, and scrolls sideways
whatever is chosen for other code.

Code, diffs and commands have their parts in three quiet colours, also in what waits for you to allow it, where each program that would run is strong. Code, diffs and command output scroll sideways by default. *wrap long lines* in the session's
sheet (also in the full-screen viewer) wraps them to the screen instead. It is one setting
for the whole app and is remembered.

### What it changed

*what it changed* in a session's sheet shows what is uncommitted in the repository the session works
in, and its recent commits: the changed, staged and untracked files, each opening its diff
in one column, and each commit with the files it touched. *Open* on a diff opens the whole
file in a viewer that follows it as it changes, with the repository's files beside it. It
works for an ended session too, as long as its directory is still there, and shows the
repository as it is now, not as the session left it. It is read-only.

saarthi does not serve this view: it is yajna's, and the entry is in the sheet only where the
session's machine offers a [local service](../setup/node.md#local-services) named `changes`. Up
to 0.28.10 every node served one itself. yajna does not serve it yet, so a newer node has no
such entry until it does.

## Prompting

Type on the prompt's line at the foot and tap send. While the line is empty a photo and your voice are
at its end; with something on it they move up, to the line over it. What you type and do not send stays as
that session's draft: leave the session, open others, and it is there when you come back,
also after the app restarts. The hub keeps it too, so the same draft is in the session's box
on every phone and in `saarthi tui`: start typing on the phone, finish in the terminal. A
change made elsewhere replaces what the box holds, unless something stands there that the hub does not
have yet; sending the prompt empties it everywhere, and what you write after that stays. The new-session sheet's prompt is a draft
of yours the same way. What happens when you send depends on the session:

- **Under `saarthi run`**: the prompt is typed into the session's terminal, exactly as if
  you had typed it: a tab goes in as four spaces, characters that nobody sees are left out, and a
  prompt with a control character in it, which would be a key there, is refused. While Claude waits there for a permission or an answer, a prompt sent at
  once is refused, as its keys could be taken for the answer: answer first, or queue it.
  Switching the model or the mode is refused there too.
- **Started from the app**: the prompt goes to the process's input as your next turn.
- **Started with plain `claude`**: the prompt goes through Claude Code's own messaging
  socket and arrives as a message from another session; Claude sees it that way. The
  prompt says so before you send.

### Slash commands

They are typed as a prompt, and work as far as the agent has them where it runs. **Begin one with `/` and the app and `saarthi tui` list what this session takes**: yours and the project's first, then an extension's or a server's (MCP), and the
agent's own. It is the agent's own word, asked as you type the slash, so a skill that you have just added to Claude Code is there; Pi has it from its next start. A session that you started without `saarthi run` and one of Codex have
no list, as they cannot say; you type the command as before. What the list says of a command is what its file says. <!-- crates/cli/src/tui/state/tests.rs; crates/hub/tests/slash.rs; EXP-20261229-3jbtdk -->

**A session under `saarthi run`** cannot say it itself, so `saarthi run` starts a second Claude Code beside it for a moment, asks that one and ends it. No prompt is sent and no model is asked, and none of your hooks, MCP servers and helpers is started, nor any of the project's: the system lets that second one start no program at all.
So the prompts of MCP servers are not in its list, and neither is most of what opens a menu at the terminal: type those as before. A `saarthi run` that was started with an older version has no list until you start it again. <!-- crates/cli/tests/run.rs; spikes/58-beside; EXP-20261229-7p3mmd -->

**In the app** they stand over the line that you write on, each with what it does and whose it is. More letters narrow them. Touch one and it is on the line, for you to add words or to send; what words
it takes stands dim behind the cursor. Nothing is sent by picking. A touch on the conversation or *back* closes the menu, and what you wrote and the keyboard
stay; it comes again with the next `/` that begins a prompt. It goes by itself with a blank, with a second `/`, as in a path, and when something needs you. With little height the session's head is one line while the menu is open.

- **Claude Code**: your own commands and skills, and `/compact`, with or without what to keep in mind, work everywhere. Under
  `saarthi run` a command that opens a menu, such as `/model` or `/config` with nothing after it, opens it at that terminal: until it is
  closed there, or by an interrupt from here (some want two), no prompt goes in. In a session started from the app Claude Code
  answers in text, or says that it has no such command there. `/clear`, `/reset` and `/new` are refused in those, as they would leave the
  session for one that saarthi does not know: start a new session.
- **Pi**: your own skills (`/skill:name`) and templates, which stand in the conversation as you typed them, `/compact`, `/model provider/id`, `/thinking level` and `/mcp` work. The other commands
  of Pi's own terminal, such as `/settings` or `/new`, are refused and never sent to the model as text.

`/compact` sent while a turn runs waits for its end. With Pi it stands in the queue for that long, and so does a prompt that you send while Pi compacts:
an interrupt loses neither, and `send --wait` waits for that very one unless others were queued before it. Claude Code keeps such a one itself, where nobody
sees it, and a `--wait` for it ends with the turn that runs. An interrupt also lets go a command of Pi's that hangs, as `/mcp reconnect` with a server that does not answer.
A prompt that comes while such a one waits goes behind it, and what still waits when the session ends stands in the conversation with its words.
A command that switches the model or the mode [takes the right to that](../setup/hub.md#who-may-do-what). What does more than work on this conversation, as `/config` of Claude Code's, and under `saarthi run` also `/logout`, `/export` and the like and a prompt that begins with `!` and so runs in the shell at once,
is taken only from the person whose session it is. Anything else that only begins with a slash, such as `/etc/hosts is wrong`, is a prompt.

Under the prompt's line stand, as in Claude Code's terminal, the
permission mode in force at the left, and at the right the model the session replies with, its reasoning
effort as five steps. Each half opens its sheet, where a tap switches it, and the effort stays in view under however many models; what you switched is bright
until the next reply has taken it. *Stop* shows only while Claude is working, beside what it does.

The model and effort come from the session's latest reply (or a `/model` or `/effort` it
just answered). Tap them for the sheet to switch either, to a line's newest or to any model the account
can use; the efforts offered are those the picked model takes. A session started from the
app switches at once, through Claude Code's own controls; one under `saarthi run` gets
`/model`, the Enter that confirms Claude Code's *Switch model?*, and `/effort` typed at its
terminal. Claude Code saves a typed `/model` and `/effort` as your default for new sessions;
saarthi puts the `model` and `effortLevel` in `~/.claude/settings.json` back as they were,
so the switch changes that session only; a default you set yourself in those few seconds
stays, unless it is the very model you switch to. Sessions switched at the same time take
turns, and one that would wait too long is refused. The next reply is the new model's. A
session started with plain `claude` shows its model but cannot be switched from here.

After a turn the empty line may show, dim, the prompt Claude Code expects next,
*commit this*, as its own terminal does; *take* puts it on the line to send or change. It
goes at your next prompt. Sessions started from the app are asked for one after each turn
(the node's `--no-prompt-suggestions` turns that off: each costs one more request on the
session's account); a session at a terminal shows one when Claude Code suggests there, which
it does with `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` set.

The mode (*plan*, *ask*, *accept edits*, *auto*, *bypass*, each with the prompt's chevron and what holds
it back) is the one the
session's latest hook reported. Tap it to switch: a session started from the app
switches at once; one under `saarthi run` gets Shift+Tab typed at its terminal until it
reaches the mode, as you would, and its next prompt confirms it. Bypass is only for a
session started in it; a session started with plain `claude` shows its mode but cannot be
switched from here.

When Claude runs a command in the background (a dev server, a long build, a watch, or a
command moved there after its two minutes), the session counts as working on Home while it
runs, and a line over the prompt's names the one running longest, what it does and for
how long, and how many more run: *Run the test suite, 4m +1*. Tap it
for the list, running shells first: each with what Claude said it does, how it goes on or how it ended (*running 41m, quiet for
12m*, *failed with 101 after 6m*), and the last line it wrote, or of one that failed the first line that begins as an error. Unfolded, the
list stands beside the conversation.

Tap one for what it wrote, the end of it first. It is followed every two seconds while the shell runs, until you scroll up;
*follow it* goes back to the end, *to the first of 3 errors* to where it went wrong. It is shown as a terminal has it at the end:
a line that writes over itself is one line, and lines that only repeat are one with how many times. The last 5,000 lines are kept.
The arrows go to the next shell. Under it is the command, folded: touch it for all of it, and to copy it. *find* keeps the lines that
have your words, *copy* and *share* take what is there, at most the last 200,000 letters. An address that another machine can
reach stands over it, whole, and is opened in the browser once you say so. A quiet shell need not be a stuck one: a server is
quiet for hours. *stop it* asks first. A session started from the app stops it at
once; any other is sent a prompt asking Claude to stop it, as Claude Code offers no other way
in from outside its terminal, so it stops at Claude's next turn. The list keeps the running
shells and the latest ten that ended; one of a terminal session shows *ended* when its node
did not hear how it ended. `saarthi tasks <session>` lists them with the exit code, where Claude Code says one, and the last line
that each wrote, or the first that begins as an error. One that a signal ended has the code that Claude Code makes of it, which is 1.

While Claude is working, send becomes *queue* (three lines).
A queued prompt waits on the node, not in Claude Code, and shows as a line over the
prompt's until the turn ends; then the node sends the oldest, one per turn. Each
has *now*, which hands it to Claude straight away (Claude takes it at its next step,
without stopping the turn), and a cross that drops it. The queue is the same on every
device, and survives the app closing; a restart of the node loses it, and says in the conversation what it lost (ADR-0062).

A session in bypass-permissions mode holds socket messages for approval at its
terminal. The app tells you when that has happened rather than pretending the prompt
landed.

## When the model does not answer

A session whose model says nothing says so beside *working*: **no answer from the model for 3 min**, and where the last try failed, what it came to: *it is asked again: 429: rate limit*. The line goes by itself when words come. A wait for a turn at a [quota](../setup/hub.md#quotas) is said as that, and is not counted here. It is no request to you, and nobody is notified.

- **It is said** two minutes after a request of which nothing came, one minute after one that failed and is tried again, and after five minutes without a word in the middle of an answer. <!-- crates/node/src/unanswered.rs -->
- **It is no error yet.** A model that runs on a machine of your own may read a long prompt for some minutes before its first word. When you know better, interrupt, and prompt again.
- **Not said**: while a tool runs, while you are asked, while a request waits for its turn at a [quota](../setup/hub.md), and of an [agent](#agents-of-a-session) within the session whose own model is silent: the session waits for that agent then.
- The words behind it are the provider's, or of whoever is at that address, cut to a line and with what could be a key left out.
- Of a session that you started yourself in a terminal it is not known: Claude Code says it there.

`saarthi about` has the line too, and `--json` the field `unanswered`. It needs 0.32 on the machine and on the hub.

## Interrupting and killing

**Interrupt** (*stop* beside what Claude does, or the session's sheet) ends the current turn, for
sessions under `saarthi run` (it presses Escape, as you would at the keyboard) and sessions
started from the app. It asks first. With text on the prompt's line, that text goes in as the next
prompt once the turn has stopped; while a prompt is still on its way it only interrupts, and says so. A session started with plain `claude` cannot be
interrupted from outside, so it has no *stop*.

**End the session** (the session's sheet) ends any session's Claude Code process after a confirmation:
a wrapped one through its wrapper, one started from the app by interrupting it and
closing its input, and one started with plain `claude` by sending it SIGTERM, which
ends that terminal's session too. The transcript stays; nothing else is saved.

## When a session ends

It leaves the home screen's live list, and its screen says *ended* beside where it ran.
With the `ended` notification on, you get a push.

A session whose machine went away while it ran (a reboot, a live disk restarted, a crash)
ends when that machine's node connects again and no longer has it, without a push; it
can then be resumed, from the hub's copy of its transcript if the machine lost it.

## Earlier sessions

*find an earlier session*, at the end of the home screen's list with how many there are, and *history* under *more*, open the
page of **earlier sessions**: every session the hub knows, live and ended, the newest first and by day; the next ones come as you
scroll. Each row shows the session's title or the first thing typed in it, and *live* or how long it ran; under that its machine,
repository and branch, and estimated cost. Tap a row to read the whole conversation. A session resumed
or forked from another (`claude --resume`, `--fork-session`, or continued after its
context filled) is listed under the one it came from, behind a fork, not as a row
of its own; a search that matches lines it copied finds the session that wrote them.
The agents Claude starts are part of their session and never rows.

**By words.** The line at the top searches them all: what you typed, what Claude replied, and
session titles and folders (not tool output). Every word must match; the last may be the
start of one, so results come as you type. Sessions come best match first, 30 of them, a match in a
title counting most and older sessions lower, each with the words around its match. Tap
one to open it already searching for the same words. A line is searchable a second or
two after it arrives (ADR-0063).

**By what they are.** The button beside that line opens the filters, a line each: the [project](#projects), the machine, who began
them, whether they are live or ended, the person where there are several, and each other label. Touch one and its choices stand
under it, each with how many sessions you would get with it, the other filters and the words kept; those that would give none are
named in one line. The button counts how many are on, and each stands under the line at the top, where a touch takes it off. They
are this page's own, not the home screen's, and are kept until you close the app. A hub before 0.32 does not count: then the
numbers are not there.

When nothing is found, the page says what stands in the way and what you would get without it.

With the project *without one* on, *give them a project* lets you touch several that belong together and give them one at once.

Long-press an ended session here, or use *delete the session* in its sheet, to delete it
from the hub for good: its conversation goes, and its machine cannot send it back. Claude
Code's own transcript on that machine stays, so `claude --resume` still works there. A
running session has to be ended first.

## Projects

Every session should belong to a project; history and [usage](statistics.md) are kept by it. A project is
the label `project`, so it can be given and changed wherever [labels](statistics.md) can.

- A **new session** gets one as it starts: the sheet fills in the project of the last session in the same
  folder, or else in the folder of that path on another machine, or in the same repository. Touch
  the line to change it.
- A session **without one** says *which project is this?* under its title. It is never asked again and
  never held up by it. Touch the line, and the likely one comes first, then the others, and at the end you
  can write a new one. Later the same sheet is behind the session's title.
- Several **earlier ones** get a project at once among the [earlier sessions](#earlier-sessions).

## Resuming a session

A finished session can be continued from the phone when its node is online and its directory is
under one of the node's spawn roots (see [Starting a session](#starting-a-session)), whether it
was started from the app or in a terminal. Its screen then keeps the prompt: type and send,
and the node runs `claude --resume` on it in its directory, headless, with your text as the
next turn. *resume* in the sheet resumes it without a prompt, waiting for one. Its directory is
the one it started in, also when Claude had changed to another since; if that one is gone, the
conversation goes on in the one it was last in, as a new session listed under the old.

It continues in place: the same session, the same conversation, with everything Claude
knew before, under the Claude account it last ran under. From then on it is like a session started from the app: prompts, interrupt
and kill all work, and it ends if the node daemon stops. It runs in your default
permission mode, whatever mode it was started in. Among the earlier sessions it moves to the top,
with its start time and duration from the latest run.

A session that is still running somewhere cannot be resumed; end it first.

The node resumes the conversation you see in the app, which is the hub's copy. When the
node's own copy of the transcript is behind it (restored from a backup, say), the node
first adds the lines it is missing, then resumes in place; the file as it was stays beside it, as
`<session id>.jsonl.before`. When the two went different
ways (the node's copy has lines the hub never got, and the hub's lines the node lost), the
hub's copy resumes as a new session, listed under the old one, and the app opens it; the
node's copy is left as it was, so nothing is merged or lost (ADR-0099).

## Forking a session onto another machine

*fork* in a session's sheet starts a copy of it on any machine, the same or another, in
a directory there: a sheet like a new session's, with the machine, the directory (made if it
is missing), a first prompt, the model and the account. The new session has the
conversation, with every path under the old directory, and under the old home, moved to the
new ones, so Claude works in the new place. The old session is left as it was, and the new one lists
under it (ADR-0099).

**What Claude is told.** The fork's first line of its own is a note that you see too: on which
machine and in which directory the conversation took place, and where it goes on, each with its
branch, commit and number of uncommitted changes. It is facts and no more: making the files
match, or saying what else differs, is yours to do, in the first prompt.

**Where it is cut.** A fork has everything up to the end of the last finished turn. While the
session works, the turn it is at is left out, and the message after the fork names it. From the
command line you can fork at any earlier item, or inside a turn, with
[`--at`](ctl.md#forking-a-session). A tool call cut off from its result counts as interrupted
in the fork, its outcome unknown: Claude checks before it runs it again.

**The memory.** What Claude Code remembers of the project, which all the worktrees of a
repository share, is added to the project's memory in the new place, keeping what that already
had. It comes from the old machine, so that must be online; without it the fork goes ahead and
says the memory stayed behind, and that the newest lines of the conversation may be missing if
they had not reached the hub. With the machine online, the fork waits up to five seconds for
them, and says if they did not come.

**The sandbox.** A fork of a session in a [launch profile](../setup/sandboxes.md) starts in the
profile of the same name. A machine that has none of that name refuses it.

**What it costs.** The hub keeps the shared part of the conversation once, however many forks
there are, and each fork's tokens are what it used itself. Deleting the old session, or having
old conversations dropped, leaves its forks whole.

What a fork does not carry:

- what Claude thought, as opposed to what it said and did, except into the session's own
  directory on its own machine, and not there either in a sandbox;
- subagents' own transcripts, though what they answered is there;
- background shells;
- the snapshots of files behind Claude Code's `/rewind`;
- the old machine's settings, MCP servers and `CLAUDE.md`: the new one's apply;
- the working tree: the files are what the new directory has.

The old directory is the one the session belongs to, where it started, also when Claude has
changed to another since. Forked into a directory below it that Claude had gone to, which the
dialog offers, or the same one in another checkout of a repository, the old directory's paths
go to the directory at the same height there.

A machine that does not have the conversation fetches it from the hub first, which takes a
while when it is long and the network slow. After three minutes it gives up and says so, and
nothing was started. If the machine itself does not answer, the message says that the fork may
still have been made: look for it in the list before you fork again.

A session started from the app can be continued at a terminal on its machine too: end it
here (*end the session*), take Claude's id for it with *copy its id* in its sheet, then run
`claude --resume <id>` in its directory. Killing a session whose process is already gone
(its machine restarted) just marks it ended.

A node that no longer has the session's transcript (a reinstalled machine, a live disk
after a reboot, a deleted `~/.claude`) gets it back from the hub when you resume: the hub
keeps every line of the conversation, and the node writes them where Claude Code looks,
in the launch profile the session ran under, before running `claude --resume`. The
session's directory must exist on the node again, cloned or created. Sessions recorded
before 0.11.0 lack the attachments Claude Code adds between turns (a file you mentioned,
a hook's output); they resume with their prompts, replies and tool calls, without those.
Subagents' own transcripts are not restored.
