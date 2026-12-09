# The terminal app

`saarthi tui` shows the hub in a terminal: every node with its live sessions, what waits
for you, your Claude accounts, and any session's conversation, on whichever machine it
runs. It reads the same `~/.config/saarthi/ctl.toml` as [saarthi ctl](ctl.md), and takes
`--hub` and `--token-file` the same way.

```console
$ saarthi tui
```

```text
 saarthi ghost001:7700
╭ Sessions ──────────────────────────────────╮╭ Waiting (1) ─────────────────────╮
│▾ ● ghost001  online · 1 live · account work││Bash  nix flake check             │
│    ◐ saarthi  ~/workspace                  ││  rogue / neusis · 10 min ago     │
│      working · terminal · 10 min ago · work││                                  │
│▾ ● rogue  online · 1 live · account work   ││                                  │
│    ! neusis  ~/workspace/hub/leoank        ││                                  │
│      waiting for you · terminal · 10 min ago││                                 │
│▸ ○ curiosity  offline                      ││                                  │
╰────────────────────────────────────────────╯╰──────────────────────────────────╯
 work 5h 3% · 7d 37% · 399d left
 ↑↓ move  ⏎ open  space fold node  p prompt  i interrupt  x kill  n new  tab waiting  ? help  q quit
```

On the left, each node with its default account, and under it its live sessions: `◐`
working, `!` waiting for you, `·` idle, then how it was started (*terminal* for `saarthi
run`, *headless* for one started from the app or here, *bare* for plain `claude`) and the
account it runs under. Space on a node folds its sessions away.

On the right, the permission requests and questions waiting, the oldest first. Tab moves
between the two. The line under them is each Claude account's 5-hour and 7-day usage and
the days until its token expires, red in the last month.

## A session's conversation

Enter on a session opens it full screen, as the app shows it: your prompts, Claude's
replies with their Markdown, each tool call on one line with its output folded to a count
of lines (or a failure's first line), and each finished turn folded under a line such as
*Worked for 2m 36s · 2 edits · 3 reads*, keeping its last reply in view. It follows the
session live and stays at the end while you do; move up and it stays where you are.

```text
 Fix the word count test  ~/tally
                                    ── 5 min ago ──
  ❯ The test in test_tally.py fails. Find out why, fix tally.py so it passes.
  ▸ Worked for 7s · 1 edit · 2 commands
  The test now passes. python3 -m unittest runs 1 test with no failures.
▌ 14 s · 3.2k in · 410 out · $0.01
 esc back  ↑↓ move  ⏎ fold/open  p prompt  [ ] prompts  g/G top/end  i interrupt  x kill  ? help
```

Its title line has its directory, the account it runs under, the model and effort it
replies with, how full its context is and what it has cost; under the conversation, what of
it waits for you and the prompts the node holds for it.

A session opens with its last few hundred lines; moving above the first brings the page
before it. What it has read is kept in `~/.cache/saarthi/tui` (or `$XDG_CACHE_HOME`), so
opening it again shows it at once and reads only what is new. The folding, the Markdown
and the cache are the app's own (ADR-0083): the terminal and the phone show a session the
same way.

## Keys

| Where | Key | Does |
|---|---|---|
| a session | Enter | open it |
| | `p` | send it a prompt |
| | `i` | interrupt its turn (a terminal session needs `saarthi run`) |
| | `x` | end it, after a `y` |
| a request | `a` or Enter | allow it |
| | `d` | deny it, with a message Claude sees (optional) |
| a question | Enter | answer it: ↑↓ picks, space ticks for a multi-select, Enter moves on and sends after the last |
| an open session | ↑↓, `j` `k` | move a row; above the first, older lines come in |
| | PgUp PgDn | ten rows |
| | `g` / Home, `G` / End | the top; the end, following it again |
| | Enter or space | on a turn's line, fold or open the turn; on a tool call, thinking or a compaction's summary, show it whole or fold it again |
| | `[` `]` | your previous or next prompt |
| | `p` | send it a prompt; Ctrl-J starts a new line. It shows as sent until the transcript has it |
| | `a`, `d` | answer or allow, or deny, a request of this session's (shown under the conversation) |
| | `u`, `U` | send the first queued prompt now, or drop it |
| | `m` | switch the model it replies with |
| | `i`, `x` | interrupt or end it, as on the dashboard |
| | Esc or `q` | back to the dashboard |
| anywhere | `n` | start a session: node, directory (made if missing), prompt, model, permissions and account; ←→ changes a choice |
| | `r` | reload everything |
| | `?` | the keys |
| | `q` | quit (Ctrl-C from a session) |

Everything updates as it happens, from the hub's watch stream. If the hub goes away the
header says so and the dashboard reconnects on its own.
