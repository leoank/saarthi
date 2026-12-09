---
id: AGS-20261209-ghvxnr
type: agent_session
schema_version: 1
title: "Plan a phase: the saarthi TUI at parity with the Android app, for sessions on every machine from a terminal"
model: "claude-opus-5-5"
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-09T15:04+00:00
finished: 2026-12-09T15:10+00:00
created_entities: [PHS-20261209-gmam6v, EXP-20261209-gmkec8]
edited_entities: [PRJ-0001]
outcome: done             # done | failed | aborted | pending
created: 2026-12-09
author: agent:claude
---

## Task

The owner: start a phase bringing `saarthi tui` to parity with the Android app, so that from
rogue's terminal they see and drive sessions on every machine; reuse the app's code.

## What happened

- Found that `saarthi tui` already shows every machine's live sessions through the hub (with
  rogue's `ctl.toml`) and prompts, interrupts, ends, starts and answers; what it lacks is the
  conversation (ADR-0047 left it to Claude Code, which only works on the machine one sits at),
  history, and the machines' and accounts' settings. It calls 10 of the control service's 35
  calls.
- Found the app's non-drawing logic still in Kotlin (pairing, turns and folding in
  `Session.kt`, the open session and cache in `AgentsModel.kt`, `Filter.kt`, `History.kt`,
  `Pending.kt`, `Markdown.kt`), the items themselves already from `saarthi_core`.
- Asked the owner (twice; the second time framed by reuse, as they asked). Chosen: move the
  Kotlin logic into the core and share it; a conversation view, not attaching to the
  session's terminal; the dashboard as home with a full-screen session; history, search and
  resume, and machines and accounts in scope; terminals and notebooks out.
- Created [[PHS-20261209-gmam6v]] from a Progress line with `yajna phase migrate` (`yajna new`
  has no phase type) and wrote its goal, twelve items and scope.
- Planned [[EXP-20261209-gmkec8]] first: moving per-frame folding behind uniffi is the one
  assumption nobody has measured. Its fallback (folding stays in Kotlin, the TUI ports it with
  a shared fixture) is written into the predictions. Measured on the emulator; the phone only
  if the owner installs the test build.
- Decided myself: the ADR superseding ADR-0047 comes after the experiment (item 2), since the
  core API's shape rests on it; versions bumped together at the phase's release.
