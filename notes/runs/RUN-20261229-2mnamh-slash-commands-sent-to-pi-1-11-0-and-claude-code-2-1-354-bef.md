---
id: RUN-20261229-2mnamh
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261229-26appq
asks: "what Pi 1.11.0 and Claude Code 2.1.354 make of lines that begin with a slash, alone and through a hub and a node, before and after the change"   # what was tried; with found:, its line in lists
found: "Pi has its own commands said to the model as words; Claude Code does its commands, but whoever waits for one waits for ever, what it answers headless is not shown, and /clear loses the session; after the change none of these"   # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-29
author: agent:claude
script: spikes/56-slash/run.sh           # executable that re-creates this run, relative to the repo root
---

## Notes
2026-12-29, macOS 26.5.2. Each agent confined, with a home of its own and the stand-in model; no real account. *Before* is 91237fdf, *after* the same with the change.

**Pi, by its own RPC** (`rpc.py`, `compact.py`)

| Sent | What came |
|---|---|
| as `prompt`: `/compact`, `/model`, `/settings`, `/context`, `/clear`, `/llama`, `/nosuchthing`, `/etc/hosts is wrong` | to the model as text, a turn like any other |
| `/skill:mine`, `/greet Ada` of the person | expanded; those of the project's `.pi` go as text |
| `/mcp`, of `builtin:mcp` | a `notify` and `disposition: "handled"`; no turn begins or ends |
| `get_commands` | extensions' commands, templates, skills; **none of Pi's own** |
| request `compact`, with `customInstructions` or without | `compaction_start`, `compaction_end`, the answer; a line `compaction`; no `agent_start`, no `agent_settled` |
| the same, with too little said | `success: false`, *Nothing to compact (session too small)*; twice running, *Already compacted* |
| the same while a turn runs | **the turn is broken off** (`agent_settled`, `aborted`), then it compacts |
| a prompt while it compacts | refused: *Cannot submit a prompt while compaction is in progress* |

**Claude Code headless** (`headless.py`)

| Sent | What came |
|---|---|
| `/compact`, with words or without | done; `result` with `num_turns: 0` |
| `/model`, `/config`, `/context`, `/mcp`, `/effort high`, `/rename` | the answer as text in the `result` and in a line `system/local_command`; the model is not asked |
| `/help`, `/status`, `/exit`, `/quit`, `/resume`, `/branch`, `/fork`, `/login`, `/logout` | *… isn't available in this environment*, the same way |
| own skill, own and project's command file | expanded |
| `/nosuchthing` | to the model, with a reminder that it is no command |
| `/etc/hosts is wrong`, `/tmp is full` | prompts |
| `/clear`, `/reset`, `/new` | `conversation_reset`; the same process goes on under **another session id**, in another file |
| any while a turn runs | waits for its end, and has a `result` of its own |

**Claude Code at a terminal** (`terminal.py`): `/compact` runs, with neither UserPromptSubmit nor Stop. `/model`, `/config` and `/status` open a dialog, and the registry says `waiting`, `dialog open`. An unknown one is *Unknown command: …* in a line `system/informational`. `/clear` ends the session (SessionEnd `clear`) and begins another, which is found.

**Through a hub and a node** (`whole.py`), with `saarthi send --wait`:

| | before | after |
|---|---|---|
| Pi `/compact`, `/model p/x`, `/thinking low` | words to the model | done, shown, the wait ends |
| Pi `/settings` | words to the model | refused, the model is not asked |
| Pi `/mcp` | busy for good, the wait never ends | idle, shown with what it said |
| Pi `/compact` at work | words that joined the turn | after the turn |
| Claude headless `/compact`, `/model`, `/config`, `/mcp`, `/context` | done, the wait never ends; the answers of all but `/compact` are not shown | the wait ends, the answers are shown |
| Claude headless `/clear` | the session is ended for us, with its process still there | refused |
| Claude at a terminal `/compact`, `/context`, `/nosuchthing`, `/model sonnet` | `/compact` shown, idle, the wait never ends; the others were not sent alone | the wait ends |
| Claude at a terminal `/model`, `/config` | waits at a dialog; other prompts are refused | the same; `saarthi interrupt` closes it, `/config` at the second only |
| own commands and skills, paths | right | right |

A session at a terminal is said to be busy for up to 3 s after such a command, by design (`TAKES_A_PROMPT`).

**Not tried**: a compaction whose model fails, and one interrupted through the hub (the driver's test alone has it); a bare `claude`; Linux; a real model; the screens of the terminal UI and of the app.

## Reproduce
`CLAUDE=<claude-code>/bin/claude spikes/56-slash/run.sh pi|compact|headless|terminal`, and with `BIN` a folder that has `saarthi`, `saarthi-node` and `saarthi-hub`, `run.sh whole pi|headless|terminal [command ...]`, in the dev shell on a Mac.
