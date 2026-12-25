# The terminal app

`saarthi tui` is the hub as an app in the terminal: the sessions on every machine and what
waits for you, any session's conversation full screen, your machines and your Claude
accounts. It reads the same `~/.config/saarthi/ctl.toml` as [saarthi ctl](ctl.md), reaches
the hub the same way (through the CLI's own identity on its tailnet unless `--direct`), and
takes `--hub` and `--token-file` the same way.

```console
$ saarthi tui
```

```text
 ◆ saarthi   1 Agents   2 History   3 Machines   4 Accounts   5 Stats       ● ghost001:7700
───────────────────────────────────────────────────────────────────────────────────────────
 ● 2/3 machines up · 2 live sessions · 1 waiting for you    f filter: all sessions

  ── waiting for you ───────────────────────────────────────────────────────────────── 1
▌  ▸ Bash  nix flake check
     neusis · rogue · 10 min ago   ⏎ open · a allow · d deny

  ── working ───────────────────────────────────────────────────────────────────────── 1
  ⊕ Fix the word count test                                                     working
    tally:main · ghost001 · headless · 10 min ago · work
    The test now passes. python3 -m unittest runs 1 test with no failures.
 work 5h 3% ↻2h10m · 7d 37% ↻4d6h · 399d left
 ↑↓ move · ⏎ open · → preview · p prompt · t account · a/d answer · i interrupt · x end · n new · f filter · ? keys
```

Five places, along the top; `1` to `5`, Tab and Shift-Tab move between them. The line
above the keys is the hub's Claude accounts: each window's use and, after ↻, how long
until it resets, and how long the token has left. What just happened (a label set, a
reload) and the spinner while the hub is asked for something take the keys' line for a few
seconds, so the accounts stay in sight.

- **Agents**, the home: what waits for you first (permission requests and Claude's
  questions), then the live sessions at work and those ready for a prompt, each a card with
  its title, its directory and branch, the machine, how it was started (*terminal* for
  `saarthi run`, *headless* for one started from the app or here, *bare* for plain
  `claude`), its account and the start of Claude's last reply. Enter opens a session, or a
  request's session, where the box at the bottom asks the request. `f` filters it as the
  app's Home does: one machine, who launched the sessions (you, by hand at a machine, any
  client, or one launcher), one repository, one label. Enter on a field lists its values,
  with how many sessions each keeps; typing narrows the list (every word, in any case), ↑↓
  and PgUp PgDn pick, Enter sets it at once. A repository or a `key=value` label nothing
  listed has can be set as typed. A request goes with its session. The filter is
  named on the line above the list and kept for the next run (in `~/.cache/saarthi/tui`).
  Beside the list, or under it in a narrow window, a preview shows the session under the
  cursor: its machine and how it was started, its folder and branch, who started it and
  when, its account and the tokens it used under each account that served it, permission
  mode and labels, the requests it is waiting on, its running
  shells with their whole commands, then the end of its conversation as the open
  session draws it, followed live while the cursor rests on it, and the prompt Claude
  suggests next. → or `l` gives the preview the keys: ↑↓, PgUp PgDn, Home and End scroll the
  conversation, ← `h` or Esc go back to the list. The list keeps its own width beside it. `v` hides the preview and shows it again.
- **History**: every session the hub holds, newest first under the day it started, a
  resumed or forked copy under the session it continues, each with how long it ran and what
  it cost. `f` filters it as the Agents tab is filtered, by machine, launcher, repository
and label (the line above the list says what is shown); `m` shows one machine, then the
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
  expires and its default model. `e` sets the day its token expires (`clear` goes back to a
  year after the hub first saw it), `m` the model its sessions start on.
- **Stats**: usage and time over the last 30 days, a line per project (the sessions'
  `project` label): sessions, turns, the time they took, the median and 90th-percentile
  turn, tokens out and in. `g` groups by account, model, machine, folder or launcher
  instead, `t` changes the period (7, 30, 90 days, all), `r` asks again; the group under the
  cursor shows its accounts, models and effort, and how far the agent went on its own. See
  [Labels and statistics](statistics.md).

## A session's conversation

Enter on a session opens it full screen, the way Claude Code's own terminal shows a
conversation (and the app follows it): your prompts after `❯` on a band, Claude's replies
after `⏺` with their Markdown, each tool call as `⏺` and what it did, with `⎿` and the first
lines of its output under it (an edit's diff at once), a question Claude asked
(AskUserQuestion) with every question and its options, the one picked marked ✔ or *waiting
for an answer*, a task list (TodoWrite) as ☒ done, ◼ under way and ☐ to do,
thinking as `✻ Thinking…`, and each
finished turn folded under a line such as *✻ Worked for 2m 36s · 2 edits · 3 reads*,
keeping its last reply in view, what you typed while it ran, and its agents. What stopped a turn is in red at its end: *INTERRUPTED*, *KILLED*,
or *FAILED* with the API's words under it. While Claude works, *✻ Working… (2m 14s · ↓ 3.4k tokens)*
under the last row says how long the turn has run and the tokens it has written. It follows the session live and stays at the end while you
do; move up and it stays where you are. A reply taller than the window scrolls line by line.

```text
 Fix the word count test  ~/tally  Opus 5.5 high · 42% context · $0.31
  ❯ The test in test_tally.py fails. Find out why, fix tally.py so it passes.

  ✻ Worked for 7s · 1 edit · 2 commands  (⏎ for every step)

▌ ⏺ The test now passes. python3 -m unittest runs 1 test with no failures.
                                                  14 s · 3.2k in · 410 out · $0.01
╭──────────────────────────────────────────────────────────────────────────────╮
│ > ▏type a prompt for Claude                                                  │
╰──────────────────────────────────────────────────────────────────────────────╯
 esc back · ⏎ send, or fold/open · ↑↓ scroll · ctrl-c interrupt · ? keys
```

As in Claude Code you type straight into the box at the bottom and Enter sends; with the
box empty, Enter folds or opens the row under the cursor. While a request of the session's
waits, the box asks it instead: *Do you want to proceed?* with *1. Yes* and *2. No, and tell
Claude what to do differently*; a question of Claude's shows every option with its
description and *Type your own answer* after them, as Claude Code asks it (↑↓ and Enter, or
an option's number; type on the last line for your own words). A question still open after
the node stopped holding it (nine minutes, a keystroke at its terminal, a restart) shows in
the box too, from the transcript: for a session under `saarthi run` you answer it the same
way and the node types your answer into Claude Code's dialog at its terminal; another
session's says to answer it there. Prompts the node holds for when Claude is next idle show
above the box.

While Claude runs shells in the background, the session is listed with the working ones and
their count stays in view, as in Claude Code:
at the right end of the line under the box (*◌ 2 shells · ctrl+b*), on the session's card in
Agents, and in total on the line above the list.

**Agents.** Where Claude starts an agent, the line says what for and how that agent stands: `⊕` *works* or
*waits*, `◦` *reported*, `×` *failed* or *limit reached*, `■` *stopped*. What an agent sends Claude is after
`←`, what Claude sends it after `→`, each with the agent's name and its first lines; Enter shows the rest.
None of it is a prompt of yours. While any works, the list of them is beside the talk (in a window of 100
columns or more), those at work first, each with what it did last, its tokens, model and kind. Ctrl-A goes
into the list, or shows it in a narrower window; Enter on an agent there, or on the line it was started at,
opens its own conversation. That one you read: `[` and `]` go to the agent before and after, Esc back to
the session.

A session whose turn is over while agents work says so in the list, *2 agents at work*, and stands with the
working ones: Claude goes on by itself when they are done. You can send a prompt meanwhile. An agent that has
said nothing for longer than one that works does (20 minutes, or two hours in the middle of a call) is *not heard
of*: it may still work, or its end was lost, and nothing waits for it any more.

An ended session opens the same way, read from the hub; a prompt typed in its box resumes
it there, under the account it last ran on, and its conversation goes on live.

The title line has the session's directory, the account it runs under, the model and
effort it replies with, how full its context is and what it has cost.

A session opens with its last few hundred lines; moving above the first brings the page
before it. What it has read is kept in `~/.cache/saarthi/tui` (or `$XDG_CACHE_HOME`), so
opening it again shows it at once and reads only what is new. The folding, the Markdown
and the cache are the app's own (ADR-0083): the terminal and the phone show a session the
same way.

## Projects

Every session should be of a [project](statistics.md#labels), so that history and statistics can
be read by it. One that has none says so in a quiet line, and nothing more happens until you ask:

- on its card in Agents and in the preview, *no project: P*; in an open session, *no project yet ·
  ctrl-g files it* above the box;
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

- In the preview (after →), `y` copies Claude's latest reply; over a shell's output
  (Ctrl-B, Enter), `y` copies all of it. In an open session, where letters go into the
  prompt box, Ctrl-Y copies the row under the cursor: a prompt, a reply as Claude wrote it
  (Markdown), or a tool call with what it returned.
- `V` in the preview or over a shell's output, Ctrl-V in an open session, shows its text
  to select from: ↑↓ PgUp PgDn Home End extend the selection from where it started, `y`
  or Enter copies it, Esc cancels. Long lines are cut on the screen and copied whole.

Inside tmux, the copy needs `set -g set-clipboard on`, or `allow-passthrough on` for tmux to
hand it to the terminal outside. A terminal that does not take OSC 52 copies nothing; the
status line still says what was sent.

## Keys

| Where | Key | Does |
|---|---|---|
| Agents | ↑↓ | move between requests and sessions |
| | Enter | open the session (a request: its session, where the box asks it) |
| | `a`, `d` | allow or answer, or deny, the request (on a session, its first) |
| | `p` | send the session a prompt |
| | `i` | interrupt its turn (a terminal session needs `saarthi run`) |
| | `x` | end it, after a `y` |
| | `P` | the project the session is of (see *Projects*) |
| | `f` | filter the list: ↑↓ a field, Enter its values (type to narrow, ↑↓ pick, Enter set, Esc back), Backspace any, `c` clear all |
| | `v` | hide or show the preview of the session under the cursor |
| | → or `l` | the preview has the keys: ↑↓ PgUp PgDn Home End scroll its conversation, `y` copies Claude's latest reply, `V` selects lines to copy; ← `h` or Esc back to the list |
| | `t` | move the session to another of the hub's accounts, from its next request (Ctrl-T in it) |
| a question | ↑↓, a number, Enter | pick, or type on *Type your own answer*; Enter moves on and sends after the last; space ticks for a multi-select |
| an open session | typing | goes into the prompt box; Enter sends it, Ctrl-J starts a new line, Ctrl-W deletes a word, Ctrl-L clears it; Esc goes back with it kept as the draft |
| | Ctrl-E | edit the prompt in `$VISUAL` or `$EDITOR` (`vi` without either); what you save is the box's |
| | Ctrl-Y, Ctrl-V | copy the row under the cursor; select lines to copy from it (see *Copying*) |
| | (drafts) | what is in the box is kept on the hub as the session's draft, shown in the app and every other `saarthi tui`; a change made there replaces the box unless you typed in the last two seconds |
| | Tab (box empty) | takes the next prompt Claude Code suggests, shown dim in the box, as in its own terminal |
| | Enter (box empty) | on a turn's line, fold or open the turn; on a tool call, thinking or a compaction, show it whole or fold it again |
| | ↑↓ | a row; through a row taller than the window, a line; above the first row, older lines come in |
| | PgUp PgDn, Home End | ten rows; the top, the end (following it again) |
| | Ctrl-P, Ctrl-N | your previous or next prompt |
| | Ctrl-C | interrupt Claude's turn (a terminal session needs `saarthi run`) |
| | Ctrl-X | end the session, after a `y` |
| | (what cannot be done) | a key for something the session does not take from here, such as an interrupt, another mode or another model for a plain `claude`, says so |
| | Ctrl-O | switch the model it replies with (↑↓: a line's newest, or any model its account can use) and its thinking effort (←→: those the model takes, of low, medium, high, xhigh, max) |
| | Ctrl-T | move it to another of the hub's accounts, from its next request, without a restart |
| | Ctrl-F | fork it onto a machine, this or another, in a directory there, with its paths moved and its project memory |
| | Ctrl-G | the project it is of (see *Projects*) |
| | Shift+Tab | the next permission mode, as in Claude Code: accept edits, plan, auto, ask; shown under the box |
| | Ctrl-A | its agents: ↑↓ pick, Enter one's conversation (`[` `]` the agent before or after, Esc back) |
| | Ctrl-B | the shells Claude runs in the background, running first, the one under the cursor shown beside them (what Claude said it does, its command folded to two lines, its state and how long it ran, and the end of what it wrote, followed every three seconds while it runs): ↑↓ pick, Enter what it wrote (followed every three seconds while it runs, fetched in the background so keys keep working; ↑↓ PgUp PgDn scroll it, `r` fetch it again), → or `l` its detail, to scroll a long command (← back), `y` copy the command and `V` select from it (over its output, the output's), `e` the whole command, here and over its output, `s` stop it, Esc back |
| | Ctrl-U, Ctrl-K | send the first queued prompt now, or drop it |
| | ↑↓ or 1 2, Enter | in a request's box: choose, decide (No asks what to tell Claude) |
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
| anywhere | `1`–`5`, Tab, Shift-Tab | Agents, History, Machines, Accounts, Stats |
| | `n` | start a session: machine, directory (made if missing), prompt, model, permissions, account and project; ←→ changes a choice |
| | `r` | reload everything, in the background, a spinner on the status line until it comes |
| | `?` | every key, for every screen, the one you are on first; ↑↓ PgUp PgDn scroll it, Esc closes it |
| | `q` | quit (Ctrl-C from a session) |

Everything updates as it happens, from the hub's watch stream. If the hub goes away the
header says so and the dashboard reconnects on its own.
