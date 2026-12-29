# The terminal app

`saarthi tui` is the hub as an app in the terminal: the sessions on every machine and what
waits for you, any session's conversation full screen, your machines and your Claude
accounts. It finds the hub as [saarthi ctl](ctl.md) does: by this machine's node, or by
`~/.config/saarthi/ctl.toml`, through the CLI's own identity on the tailnet unless `--direct`. It
takes `--hub` and `--token-file` the same way.

```console
$ saarthi tui
```

```text
 ⢎⡱ saarthi   ▸1 agents   2 history   3 machines   4 accounts   5 stats
────────────────────────────────────────────────────────────────────────────────
 3/4 machines up · 6 live sessions · 2 waiting for you             all sessions

── needs you ──────────────────────────────────────────────────────────────── 2
▐ ▸ Colour ramps for the tide map                         ∩≡◇ laptop  9 min ago
▐   asks: Which ramp should the map start with?           tidemap:main  tidemap
  ▸ Retry uploads after a restart                          ⋈Ⅲ∧ heron  2 min ago
    allow Bash  cargo test --workspace               parcel:retry-queue  parcel

── working ────────────────────────────────────────────────────────────────── 1
  ⊕ Nightly import of the gauges                         ⋈φ≡ kestrel    3 h ago
    1 agent at work, 1 shell  Importing 2024. 11 of 14 s…  gauges:main  tidemap

── ready ──────────────────────────────────────────────────────────────────── 1
  ▹ What a sensor sends when its clock is wrong          ⋈φ≡ kestrel    2 h ago
    It sends 1970 until the first sync, so the im…  gauges:clock  no project: P
 work 5h 31% · 7d 58% · 212d left   lab 5h 92% · 7d 71% · 19d left
 ⏎ open   a allow, answer   d deny   p prompt   n new   → preview   ? keys
```

`▐` marks what is chosen, in every list, picker and form. The last line has the keys that work where you are,
those that matter most first and as many as there is room for; `?` shows all. The three strokes before a machine's
name are those of its badge on the phone and on the hub's page.

Five places, along the top; `1` to `5`, Tab and Shift-Tab move between them. The line
above the keys is the hub's Claude accounts: each window's use and, after ↻ where there is room, how long
until it resets, and how long the token has left. What just happened (a label set, a
reload) and the spinner while the hub is asked for something take the keys' line for a few
seconds, so the accounts stay in sight.

- **Agents**, the home: what waits for you first (permission requests and Claude's
  questions), then the live sessions at work and those ready for a prompt, each in two lines:
  its title, machine and age; the start of Claude's last reply, its directory and branch, and its project.
  What a session started stands under it, two cells in and counted with its section, as on the [phone's home screen](sessions.md#the-home-screen), and one that waits for you is
  at the top and says whom it is from, on a line of its own. A session is in the list once: one that waits has the row of its request, on which every key of a session works too.
  How it was started and its account are in the preview. Enter opens a session, or a
  request's session, where the box at the bottom asks the request. `f` filters it as the
  app's Home does: one machine, who launched the sessions (you, by hand at a machine, any
  client, another session, or one launcher; with what those started), one repository, one label. Enter on a field lists its values,
  with how many sessions each keeps; typing narrows the list (every word, in any case), ↑↓
  and PgUp PgDn pick, Enter sets it at once. A repository or a `key=value` label nothing
  listed has can be set as typed. A request goes with its session. The filter is
  named on the line above the list and kept for the next run (in `~/.cache/saarthi/tui`).
  Beside the list, or under it in a narrow window, a preview shows the session under the
  cursor: its machine and how it was started, its folder and branch, who started it and
  when, its account and the tokens it used under each account that served it, permission
  mode and labels, the requests it is waiting on, its running
  shells with their whole commands, then the end of its conversation as the open
  session draws it, followed live while the cursor rests on it, and the prompt it
  suggests next. → or `l` gives the preview the keys: ↑↓, PgUp PgDn, Home and End scroll the
  conversation, ← `h` or Esc go back to the list. The list keeps its own width beside it. `v` hides the preview and shows it again.
- **History**: every session the hub holds, newest first under the day it started, a
  resumed or forked copy under the session it continues, each with how long it ran and what
  it cost. `f` filters it as the Agents tab is filtered, by machine, launcher, repository
and label (the heading's right end says what is shown), and says beside each choice how many sessions it would give, where the hub counts them (from 0.32 on); `m` shows one machine, then the
next, then all again. The list stays while the hub answers, and keys work meanwhile; `/` searches what was
  typed and replied in every session, and its titles and folders (Esc goes back to the
  list). Enter reads a session in full; `R` resumes an ended one under the account it last
  ran on, another of the hub's or the machine's own login, with a prompt or idle; `D`
  deletes an ended one from the hub for good (Claude Code's own transcript on its machine
  stays). Moving past the last loads the next 50.
- **Machines**: each machine online or when it was last seen, its version, live sessions,
  default account, whether it holds shells, and where it starts sessions. The one under the
  cursor shows its health over the last hour, each of CPU, memory, disk, GPU, battery and
  load as its latest value and a line of its course, and whether keep-awake is on (and
  holding the machine awake). `w` switches keep-awake, `a` picks the account the machine
  starts sessions under, Enter fetches its health again.
- **Accounts**: each Claude account's 5-hour and 7-day usage as bars with when each resets, when its token
  expires and its default model, and under it its [quotas](../setup/hub.md#quotas), each with a bar that is full when it is used up. `e` sets the day its token expires (`clear` goes back to a
  year after the hub first saw it), `m` the model its sessions start on.
- **Stats**: usage and time over the last 30 days, a line per project (the sessions'
  `project` label): sessions, turns, the time they took, the median and 90th-percentile
  turn, tokens out and in. `g` groups by account, model, machine, folder or launcher
  instead, `t` changes the period (7, 30, 90 days, all), `r` asks again; the group under the
  cursor shows its accounts, models and effort, and how far the agent went on its own. See
  [Labels and statistics](statistics.md).

## A session's conversation

Enter on a session opens it full screen: your prompts behind `❯`, Claude's replies with their Markdown, tables
as columns or, in a narrow window, a line for each column of a row, and
its tool calls as a timeline of steps. A step is a line with its sign, what it did, and at the right end how it
came out: what an edit added and took away, *failed*, or the wheel while it runs. Under it are the first lines of its
output, or an edit's diff; Enter on it shows the rest. Code, commands, files that were read and diffs have their parts in three quiet
colours, and so has what waits for you to allow it, where each program that would run is bold. With 16 colours or none only the bold is there.

| Sign | Step | Sign | Step |
|---|---|---|---|
| `$` | ran a command | `↓` | fetched a page |
| `◦` | read a file | `⊕` | started an agent |
| `~` | edited one | `☐` | kept its list of things to do |
| `+` | wrote one | `?` | asked you |
| `/` | searched | `·` | used another tool |

A question Claude asked (AskUserQuestion) has every question and its options, the one picked marked ✓, or *waiting
for an answer*; a task list (TodoWrite) has ✓ done, ▸ under way and ☐ to do. Thinking folds under `› thinking`,
and each finished turn under a line such as *› 2m 36s, 2 edits, 3 reads* (`▾` when it is open),
keeping its last reply in view, what you typed while it ran, and its agents. What stopped a turn is marked `×` at its end: *INTERRUPTED*, *KILLED*,
or *FAILED* with the API's words under it. While Claude works, *⊕ working  2m 14s, 3.4k tokens*
under the last row says how long the turn has run and the tokens it has written. It follows the session live and stays at the end while you
do; move up and it stays where you are. A reply taller than the window scrolls line by line.

```text
 ▹ Fix the word count test  from The morning's list
────────────────────────────────────────────────────────────────────────────────
  ❯ The test in test_tally.py fails. Find out why, fix tally.py so it passes.

  ▾ 7s, 1 edit, 1 command

  ~ Edited tally.py                                                       +1 −1
  │ @@ -4,2 +4,2 @@
  │ -    return len(text.split(" "))
  │ +    return len(text.split())
  $ Ran python3 -m unittest
    Ran 1 test in 0.001s

▐   The test now passes.
                                              14 s · 3.2k in · 410 out · $0.01
── your prompt ─────────────────────────────────────────────────────────────────
 ❯ █what next?
   ▹ ready for 4 min    ⏵⏵ accept edits    42% ━━━───── context    Opus 5.6 ▁▂▄▆█ high
 ⏎ send   esc back   ctrl-c interrupt   ↑↓ scroll   ? keys
```

**The session, where you type.** In a window of 100 columns and 30 rows or more, how the session stands is in a block at the
left, each fact always on its own line, and your words are beside it:

```text
── your prompt ─────────────────────────────────────────────────────────────────────────────────────

 ⊕ working 4m 36s               │ ❯ and then the docs█
 $ cargo test queue             │
 ⏵⏵ accept edits                │ no project yet: ctrl-g files it
 42% ━━━───── context           │
 Opus 5.6 ▁▂▄▆█ high            │
 ⋈Ⅲ∧ heron                      │
 ~/work/tally:main              │
```

First how it stands and for how long; then what it does, or what is the matter: that the model does not answer, a quota nearly
used up; its permission mode; how full its context is; the model and effort it replies with; its machine; its folder and branch; in a
high window also its account and what it has cost. In a smaller window the same facts are in a row under your words, and those that matter least
are left out: `p` in the list shows them all. There Tab says where they stand in the session itself, whatever the window: *beside your words*, *under your
words*, or *by the window's size*; what you chose is kept for the next start (in `~/.cache/saarthi/tui`).

As in Claude Code you type straight into the box at the bottom and Enter sends; with the
box empty, Enter folds or opens the row under the cursor. While a request of the session's
waits, it is asked there instead: what the agent wants to do, with *1 Yes* and *2 No, and say
what to do differently*; a question shows every option with its
description and *Type your own answer* after them, as Claude Code asks it (↑↓ and Enter, or
an option's number; type on the last line for your own words). A question still open after
the node stopped holding it (nine minutes, a keystroke at its terminal, a restart) shows in
that place too, from the transcript: for a session under `saarthi run` you answer it the same
way and the node types your answer into Claude Code's dialog at its terminal; another
session's says to answer it there. Prompts that wait until Claude is next idle stand over your words.

While Claude runs shells in the background, the session is listed with the working ones and
their count stays in view, as in Claude Code:
under your words (*⊕ 2 shells ctrl-b*), on the session's card in
Agents, and in total on the line above the list.

**Ctrl-B** lists them, those that run first, each with how it goes on, *running 41m, quiet for 12m*, or how it ended, *failed with 101 after 6m*, and
its last line, or of one that failed the first that says why. Enter opens the page of one: what it wrote takes the room, in its own colours, and is
followed until you scroll up; End follows it again. A line that a program writes over stands there once, and lines that only repeat are one. A
line that begins as an error has a ground of its own, and `!` goes to the first. `/` keeps only the lines with what you type. What runs stands
under it, folded until `e`. `y` copies all that it wrote, `Y` the command, `[` and `]` go to the shell before and after, and `s` stops it,
after a question. The last five thousand lines are kept. How it goes on, and its colours, need the hub and the machine at 0.32.

**Agents.** Where Claude starts an agent, the line says what for and how that agent stands: `⊕` *works* or
*waits*, `◦` *reported*, `×` *failed* or *limit reached*, `■` *stopped*. What an agent sends Claude is after
`←`, what Claude sends it after `→`, each with the agent's name and its first lines; Enter shows the rest.
The arrows are the same in the agent's own conversation: *→ The session asked*, *← Its report*. None of it is a
prompt of yours. While any works, a table of them stands over the talk, those at work first, each with what it
does or came to and for how long, and in a wider window its tokens, model and kind. What it has no room for is counted. Ctrl-A goes
into the table, or shows it when all are done; there ↑↓ picks, and Enter on an agent, or on the line it was started at,
opens its own conversation. That one you read: `[` and `]` go to the agent before and after, Esc back to
the session.

A session whose turn is over while agents work says so in the list, *2 agents at work*, and stands with the
working ones: Claude goes on by itself when they are done. You can send a prompt meanwhile. An agent that has
said nothing for longer than one that works does (20 minutes, or two hours in the middle of a call) is *not heard
of*: it may still work, or its end was lost, and nothing waits for it any more.

An ended session opens the same way, read from the hub; a prompt typed in its box resumes
it there, under the account it last ran on, and its conversation goes on live.

The title line has the session's name and what started it.

A session opens with its last few hundred lines; moving above the first brings the page
before it. What it has read is kept in `~/.cache/saarthi/tui` (or `$XDG_CACHE_HOME`), so
opening it again shows it at once and reads only what is new. The folding, the Markdown
and the cache are the app's own (ADR-0083): the terminal and the phone show a session the
same way.

## How it looks

By default the TUI stands on your terminal's own background and brings only its inks: those for the dark, or for
the light when the terminal says that its background is light. Four themes paint the window instead, the ones the app
and the hub's page have: `dusk`, `soot` (a warmer black), `lac` (red in the shade) and `day` (light).

```toml
# ~/.config/saarthi/ctl.toml
theme = "dusk"   # or soot, lac, day; "terminal" is the default
hindi = false    # leaves the Hindi out of the headings
```

`--theme` and `--hindi`, or `SAARTHI_THEME` and `SAARTHI_HINDI`, win over the file, to try one. A `saarthi` from before
0.30 refuses a `ctl.toml` with these two lines: set them when every `saarthi` on the machine is new.

**The Hindi.** On the phone each heading has a Hindi word beside the English. Here it is there only in a terminal that
can draw a word larger than a line, which the TUI finds out as it starts: today kitty 0.40 and later, and not inside
tmux. Everywhere else the headings are English alone.

**Colours.** The TUI goes by `COLORTERM` and `TERM`: 24-bit colours, the nearest of 256, or the terminal's own 16. With
`NO_COLOR` set it uses none, and weight, dimness and the signs say the same. If the colours are pale or wrong inside tmux
or over ssh, `COLORTERM=truecolor` is most often what is missing.

## A folder's own settings

A session goes without the hooks, servers and variables that its folder brings [until you trust it](sessions.md#a-folders-own-settings). Its preview says so, and a line with your words in an open one. `T`, or Ctrl-S in an open session and in the form of a
new one, shows all that they would run: PgDn goes on, `r` reads the programs, `1` leaves it out and `2` trusts it once the end was in view.

**On a machine that joined with `saarthi join` it cannot be done here**, as an agent there could type it too. Do it on your phone, or in `claude` itself in a terminal there.

## Projects

Every session should be of a [project](statistics.md#labels), so that history and statistics can
be read by it. One that has none says so in a quiet line, and nothing more happens until you ask:

- on its row in Agents and in the preview, *no project: P*; in an open session, *no project yet ·
  ctrl-g files it* with your words;
- `P`, or Ctrl-G in an open session, opens a box with the projects there are. The first is the likely
  one: that of the last session in the same folder, else of the same path on another machine or the
  same repository; where none is known, a new one called as the folder. Type to narrow the list or to
  name a new project, Enter files the session, Esc leaves it as it is;
- the same key corrects it later: the project it has is marked *now*, and *no project* takes it off;
- in History, Space marks sessions and `P` files all that are marked.

The form that starts a session has a *Project* field, filled in with the likely one: type another, or
step through them with ←→. A fork has its session's.

## Copying

The terminal's own selection works, since the TUI leaves the mouse alone, but it takes whole
screen rows: the list beside the preview comes along. The keys copy without it, through the
terminal's clipboard (OSC 52), which reaches the clipboard of the machine you sit at over
ssh too:

- In the preview (after →), `y` copies the latest reply; over a shell's output
  (Ctrl-B, Enter), `y` copies all of it and `Y` its command. In an open session, where letters go into the
  prompt box, Ctrl-Y copies the row under the cursor: a prompt, a reply as Claude wrote it
  (Markdown), or a tool call with what it returned. On the line of a turn's time and tokens it is the
  reply over that.
- For a part of it, Ctrl-V opens the row under the cursor in `$VISUAL` or `$EDITOR` (`vi`
  without either), where you search, select and copy as you are used to. `V` does so with
  the latest reply in the preview, and with a shell's output. It is a copy to read: what you
  change there goes nowhere.

Inside tmux, the copy needs `set -g set-clipboard on`, or `allow-passthrough on` for tmux to
hand it to the terminal outside. A terminal that does not take OSC 52 copies nothing; the
status line still says what was sent.

## Keys

`q` waits, for half a minute at most, for a prompt or a draft that is on its way to the hub; pressed again it leaves
at once.

| Where | Key | Does |
|---|---|---|
| Agents | ↑↓ | move between requests and sessions |
| | Enter | open the session (a request: its session, where the box asks it) |
| | `a`, `d` | allow or answer, or deny, the request (on a session, its first); one that its row has not all of is opened, to be read |
| | `p` | send the session a prompt (Tab: where its state stands in the session itself); one that was not taken is there again, with the reason, and so are the forms of a new session (`n`), a resume and a fork |
| | `i` | interrupt its turn (a terminal session needs `saarthi run`) |
| | `x` | end it, after a `y` |
| | `P` | the project the session is of (see *Projects*) |
| | `f` | filter the list: ↑↓ a field, Enter its values (type to narrow, ↑↓ pick, Enter set, Esc back), Backspace any, `c` clear all |
| | `v` | hide or show the preview of the session under the cursor |
| | → or `l` | the preview has the keys: ↑↓ PgUp PgDn Home End scroll its conversation, `y` copies the latest reply, `V` opens it in your editor; ← `h` or Esc back to the list |
| | `t` | move the session to another of the hub's accounts, from its next request (Ctrl-T in it) |
| a question | ↑↓, a number, Enter | pick, or type on *Type your own answer*; Enter moves on and sends after the last; space ticks for a multi-select. An answer that was not taken stands there again, and so does what you wrote to a denial |
| an open session | typing | goes into the prompt box; Enter sends it, Ctrl-J starts a new line, a pasted text goes in whole with its lines, Ctrl-W deletes a word, Ctrl-L clears it; Esc goes back with it kept as the draft |
| | `/` (box empty) | the commands that this session's agent takes, over the end of the conversation ([Slash commands](sessions.md#slash-commands)). More letters narrow them, ↑↓ PgUp PgDn pick, Tab or Enter puts one in the box, with what it takes shown dim behind it. Enter sends once the name is whole. Esc lets the list go and keeps your words; it comes again with the next `/` that begins a prompt |
| | Ctrl-E | edit the prompt in `$VISUAL` or `$EDITOR` (`vi` without either); what you save is the box's |
| | Ctrl-Y, Ctrl-V | copy the row under the cursor; open it in `$VISUAL` or `$EDITOR` (see *Copying*) |
| | (drafts) | what is in the box is kept on the hub as the session's draft, shown in the app and every other `saarthi tui`; a change made there replaces the box unless something stands in it that the hub does not have yet |
| | (not sent) | the box is free as soon as you press Enter, with `sending` over it until the hub has answered. A prompt that the hub did not take stands in the box again, before what you typed since, with the reason over it. When the link breaks on the way it is asked for again for half a minute, and goes out once. If no answer came then either, it may have arrived: it leaves the box by itself once the session shows it, and sent again as it is it still goes out once |
| | Tab (box empty) | takes the next prompt Claude Code suggests, shown dim in the box, as in its own terminal |
| | Enter (box empty) | on a turn's line, fold or open the turn; on a tool call, thinking or a compaction, show it whole or fold it again |
| | ↑↓ | a row; through a row taller than the window, a line; above the first row, older lines come in |
| | PgUp PgDn, Home End | ten rows; the top, the end (following it again) |
| | Ctrl-P, Ctrl-N | your previous or next prompt |
| | Ctrl-C | interrupt its turn (a terminal session needs `saarthi run`) |
| | Ctrl-X | end the session, after a `y` |
| | (what cannot be done) | a key for something the session does not take from here, such as an interrupt, another mode or another model for a plain `claude`, says so |
| | Ctrl-O | switch the model it replies with (↑↓: a line's newest, or any model that its account, or its agent on that machine, has) and its thinking effort (←→: those the model takes). Where they cannot be listed it says why, and a line takes a model's name. Under them is every permission mode that the session can be switched to while it runs, with *bypass* where that is one of them: it asks once more before every tool runs unasked |
| | Ctrl-T | move it to another of the hub's accounts, from its next request, without a restart |
| | Ctrl-F | fork it onto a machine, this or another, in a directory there, with its paths moved and its project memory |
| | Ctrl-R | after a turn that was refused at a [quota](../setup/hub.md#quotas): ↑↓ how it goes on, ←→ to how much the quota is raised, Enter |
| | Ctrl-G | the project it is of (see *Projects*) |
| | Shift+Tab | the next permission mode, as in Claude Code: accept edits, plan, auto, ask. *bypass* is not among them; from it the key opens the modes under Ctrl-O |
| | Ctrl-A | its agents: ↑↓ pick, Enter one's conversation (`[` `]` the agent before or after, Esc back) |
| | Ctrl-B | the shells that Claude runs in the background: ↑↓ pick, Enter the page of one, `s` stop it after a `y`, `Y` copy its command, Esc back. On a page: ↑↓ PgUp PgDn Home End scroll, `/` find, `!` the first error, `y` copy, `V` select lines, `e` the whole command, `[` `]` the shell before and after, `r` ask again where it could not be read |
| | Ctrl-U, Ctrl-K | send the first queued prompt now, or drop it |
| | ↑↓ or 1 2, Enter | in a request's box: choose, decide (No asks what to do instead); while there is more of it than the box has, PgDn and PgUp read it, and Yes waits for its end |
| | `?` (box empty) | the keys; typed into the box when it has text |
| | Esc | back to the dashboard; Ctrl-Q quits |
| History | ↑↓, PgUp PgDn | move; past the last loads older sessions |
| | Enter | read the session in full (a prompt in an ended one resumes it) |
| | `/` | search every session; Esc back to the list |
| | `f` | filter by machine, launcher, repository and label: ↑↓ a field, Enter its values (type to narrow, ↑↓ pick, Enter set, Esc back), Backspace any, `c` clear all |
| | `m` | one machine, the next, then all |
| | `R` | resume an ended session: ←→ its account, type a prompt or none, Enter |
| | `F` | fork the session onto a machine, this or another: the new-session form, its directory there prefilled |
| | `L` | label the session: `key=value` sets one, `-key` takes it off (on the Agents tab too) |
| | `P`, Space | the project the session is of; Space marks several, to file them together (see *Projects*) |
| | `D` | delete an ended session from the hub, once you press `y` |
| Machines | ↑↓, Enter | a machine, and its health of the last hour |
| | `w` | keep-awake on or off |
| | `a` | the account it starts sessions under |
| Accounts | `e` | when the token expires: `YYYY-MM-DD`, or `clear` |
| | `m` | the model its sessions start on |
| Agents, an open session, a new one | `T`, Ctrl-S | what the folder's own settings would run, and to trust them |
| anywhere | `1`–`5`, Tab, Shift-Tab | Agents, History, Machines, Accounts, Stats |
| | `n` | start a session: machine, folder (made if missing), prompt, model, permissions, account and project, and the sandbox of an [agent that needs one](../setup/node.md#codex); ←→ changes a choice. The models are those of the agent, the machine and the account that the form names, the default with the model that it is now; where nobody can list them, type a name |
| | `r` | reload everything, in the background, a spinner on the status line until it comes |
| | `?` | every key, for every screen, the one you are on first; ↑↓ PgUp PgDn scroll it, Esc closes it |
| | `q` | quit (Ctrl-C from a session) |

Everything updates as it happens, from the hub's watch stream. If the hub goes away the
header says so and the dashboard reconnects on its own.
