---
id: RUN-20261229-393mam
type: run
schema_version: 1
kind: bench               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261229-26appq
asks: "which slash commands of Claude Code 2.1.354 switch the model, the effort or the permission mode, headless and at a terminal, and what waits, is lost or hangs with Pi 1.11.0"   # what was tried; with found:, its line in lists
found: "headless and at a terminal /model, /effort and /config model= switch the model; at a terminal /plan switches the mode, and /config permissionMode= the default of every later session; an interrupt leaves an extension command of Pi hanging"   # what it showed
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-29
author: agent:claude
script: spikes/56-slash/rights.sh           # executable that re-creates this run, relative to the repo root
---

## Notes
**Predictions, written before.** After a review of the change, whose probes for Pi are run again as they came.

- R1. Headless `/model x` and `/effort x` switch the running session; `/config model=x` does too.
- R2. **`/config permissionMode=x` switches the mode of the running session**, or at least that of the next start, as it is written to the settings. `/plan` works at a terminal and is not there headless. `/permissions` is a dialog.
- R3. A command with a space before it is one at a terminal, and none headless.
- R4. Of Pi: whatever an extension's command waits for, `abort` does not end it.

**What came.** R1 and R4 held. R2 held at a terminal, and headless not: there Claude Code refuses it. R3 held.

| Sent | headless | at a terminal |
|---|---|---|
| `/model opus` | the next request is Opus's | asks first when something was said, then the same |
| `/effort high` | this session | this session, and saved as the person's default |
| `/config model=opus` | this session, **and the person's settings** | the same |
| `/config permissionMode=plan`, `/settings …` | *Not changed. You can use /config in a terminal* | **`permissions.defaultMode` of the person's settings, any but bypass**; the session stays in its mode |
| `/plan`, `/plan <words>` | *isn't available* | **the session is in plan mode** |
| `/pla`, `/pl`, `/PLAN` | words to the model | the menu completes them to `/plan`, and Enter runs that. `/lan` and `/pla do it` are unknown |
| `/permissions`, `/sandbox`, `/add-dir /tmp` | *isn't available* (`/add-dir` not tried) | a dialog |
| `/fast on`, `/advisor opus` | unavailable | unavailable here |
| `/config verbose=true` | the person's settings | not tried |
| ` /model opus` | words to the model | a command |
| `!touch x` | words to the model | **run at once in the shell, and nobody is asked** |
| `/auto` | words to the model | the menu completed it to `/autofix-pr`, which asks |

**Pi, before and after the mends**, by the reviewer's probes (`send` and `wait` of the client, real Pi):

| | before | after |
|---|---|---|
| `/compact` while a turn runs: who waits for it hears | the turn's reply | *Compacted* |
| a prompt while it compacts: the same | *Compacted* | its own reply |
| the same, then an interrupt | the prompt is lost | it is answered |
| a prompt in place of a compaction (`--interrupt`) | nothing within 12 s | answered |
| the model after a compaction | `unknown` | the session's |
| two commands and two prompts in the queue | the prompts after 18 and 48 s | after 3 and 5 s |
| `/mcp reconnect` with a server that is silent, then an interrupt | busy, a `/compact` after it waits | idle, `/compact` goes |
| `/thinking banana` | thinking is off | refused with the levels |
| `/model` by one without `SetModel` | switched | refused, also queued, after an interrupt and in a resume |

A prompt sent within some milliseconds of a `/compact` may still hear the end of that one first: the hub did not know yet that anything ran.

The terminal's screen was looked at for Pi and headless Claude Code: a refused command stands on the line with why, `/compact` at work is in the queue (Pi) or shown as sent until it is done (Claude Code), and then once in the conversation.

## Reproduce
`CLAUDE=<claude-code>/bin/claude spikes/56-slash/rights.sh headless|terminal [command ...]`, in the dev shell on a Mac.
