---
id: RUN-20261229-4d9kmr
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261229-26appq
asks: "which prompts are keys, commands or the shell to Claude Code 2.1.354 at a terminal, by their control characters, spaces and spellings; and are `!` and /config more than text headless, by the mailbox and to Pi 1.11.0"   # what was tried; with found:, its line in lists
found: "a carriage return is an Enter and a tab completes; a prompt with an unseen character can stay in the box and take the next one behind it; the menu completes any beginning of a command; ! is text everywhere but at a terminal"   # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-29
author: agent:claude
script: spikes/56-slash/rights.sh           # executable that re-creates this run, relative to the repo root
---

## Notes
**Predictions, written before.** The review showed that shift-tab and ctrl-u in a prompt are keys at a terminal. The owner decided that a prompt which begins with `!` or `/config` is taken from the session's own person alone.

- Q1. A carriage return in a prompt is an Enter: `hello<CR>!touch x` runs the second line. A line feed is a new line in the box and nothing else.
- Q2. The end of a bracketed paste (`ESC [201~`) in a text is swallowed, and what follows it is typed on. It has an ESC, so what refuses control characters refuses it.
- Q3. U+FEFF before a command is trimmed. A zero-width space, a word joiner or a mark of direction is not, before or in the name.
- Q4. ` !touch x` runs, as a space before `/plan` is nothing.
- Q5. `/CONFIG verbose=true` is `/config`; `/conf` alone is completed to it, and `/conf verbose=true` is unknown. A tab completes nothing when the text comes at once.
- Q6. `!touch x` is only text to Pi over RPC, and to a Claude Code started by hand, which gets it by its mailbox. `/config verbose=true` is text there too.

**What came.** Q1, Q5 but for the tab, and Q6 held. Q2 held. Q3 and Q4 were wrong.

| Typed | What it did |
|---|---|
| `hello<CR>!touch x` | sent *hello*, then **ran the second line** |
| `hello<LF>!touch x` | one prompt of two lines |
| `<TAB>!touch x` | the tab is lost, and **it ran** |
| ` !touch x`, `<LF>!touch x` | a prompt |
| `say x<TAB>y` | `xy`: the tab is lost |
| `/conf<TAB>verbose=true` | **completed to `/config` and done** |
| `a<ESC>[201~<CR>!touch x` | the end of a paste is swallowed, and all of it is one prompt |
| U+FEFF, U+200B, U+0085 before `!touch x` or `/plan`, U+202E or U+061C within | *Removed 1 invisible character · review your prompt*: **it stays in the box, and the next prompt is typed behind it** and goes with it |
| U+200D, U+2028, U+3164, U+034F within words | taken out, and the prompt goes |
| what joins an emoji, a word in Hindi or in Persian; the flag of England; U+200F after a Hebrew letter | stays |
| a prompt that ends with `\\` | the Enter makes a new line of it: it stays in the box |
| `/conf`, `/Config`, `/con`, `/set` | the settings' menu. `/co` is `/copy`, `/c` is `/cd`, `/mode` is `/model`, `/` is whatever stands first |
| the same with a space behind it | completed all the same |
| `/CONFIG verbose=true`, `/conf verbose=true`, `/pan`, `/cfg`, `/panel` | unknown |
| `/config` with U+00A0 or a line feed before `verbose=true` | done |

`!touch x` and `!!touch x` made nothing headless, by the mailbox of a session that was started by hand, and to Pi; `/config verbose=true` and `/plan` were words to one started by hand.

**After the change**, through a hub, a node and `saarthi run`: shift-tab, `abc<ctrl-u>/plan` and the end of a paste are refused; `say hello<CR>!touch x` and `<TAB>!touch x` ran nothing; a path that ends with a backslash, a tab and the emoji came as they were meant; `/plan` behind a U+FEFF was refused by the policy that forbids it.

**Pi, by the reviewer's second probes**

| | before | after |
|---|---|---|
| `/compact` behind a hanging `/mcp reconnect`, after a turn beside it | busy for good, also after an interrupt | busy until the interrupt, then it goes, and the queue behind it |
| a prompt in place of a hanging command: who waits hears | the end of the command | its own reply |
| three that wait for a compaction, and one that comes as it is over | the late one first | in their order |
| `/mcp` as a start, `/compact` at once | once a wait without an end | 7 of 7 ended; when `/mcp` is over before the hub heard of it, a wait hears that end first |
| what waits when the session is killed, or its node stops | gone | a notice with its words |

A hub of the day before with this node, and the other way round, did `/compact`, a prompt beside it and the refusals as before.

## Reproduce
`CLAUDE=<claude-code>/bin/claude spikes/56-slash/rights.sh terminal [text ...]`, in the dev shell on a Mac; for Q6 `whole.py bare` and `whole.py pi`.
