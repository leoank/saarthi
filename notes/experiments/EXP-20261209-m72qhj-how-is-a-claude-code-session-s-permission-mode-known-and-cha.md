---
id: EXP-20261209-m72qhj
type: experiment
schema_version: 1
title: How is a Claude Code session's permission mode known and changed, and can a client see and switch it for a headless and a terminal session?
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-09
author: agent:claude
protocols: []
materials: []
tags: [tui, android, claude-code, permission-modes]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: How a session's permission mode is known and changed
found: 'positive (draft): every hook names it; a headless session switches by the SDK''s `set_permission_mode` (not to bypass unless started so), a terminal one by Shift+Tab, which cycles accept edits, plan, auto and default'
---

## Question
A session's permission mode (ask, accept edits, plan, bypass, and any newer ones) decides
what Claude may do without asking. saarthi sets it when it starts a headless session, and the
node keeps the mode the hooks report, but a client cannot see or change it afterwards. The
owner wants the app and `saarthi tui` to show a session's mode and switch it, as Shift+Tab
does in Claude Code's terminal ([[PHS-20261209-gmam6v]]). Which modes are there, how is the
mode in force known, and how can it be changed, for a headless and a terminal session?

## Hypothesis and predictions
H1: the mode in force is in every hook's input (`permission_mode`), so the node knows it
after the next hook, and the headless session's `system/init` message names it at start.

H2: a headless session's mode is changed with an SDK control request
(`set_permission_mode`), effective from the next tool call, and its next hook reports it.

H3: a terminal session's mode changes only at its terminal: Shift+Tab cycles the modes, so a
node holding the session's terminal (`saarthi run`) can switch it by typing Shift+Tab until
the hooks report the mode asked for; a session started outside `saarthi run` cannot be
switched from a client.

If H2 is false (no such request), a headless session's mode is fixed at its start, and the
client can only show it.

## Plan
1. A RUN page and script first: [[RUN-20261209-m73stm]].
2. Static: in the Claude Code binary, the modes it knows, the control request that sets one,
   and what Shift+Tab cycles through.
3. Live, headless: a session started in the default mode; its init message; a control
   request to `acceptEdits`, then a turn that edits a file (does it ask?), then `plan`, then
   one more turn; the hooks' `permission_mode` at each step.
4. Live, in a terminal: Shift+Tab typed into the session's terminal, the screen's mode line
   and the next hook's `permission_mode` after each press.

## Success criteria
- Known: the modes, where the mode in force is read, and how it is changed for each kind of
  session, with what the hooks report after.
- A recommendation for the phase: what the clients show and switch, and how the node does it.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-09), for the owner to approve. Positive: H1, H2 and H3 held.

- Modes: `default` (shown as "manual"), `acceptEdits`, `plan`, `auto` (newer than saarthi's
  spawn form, which offers ask, accept edits, plan and bypass), and `bypassPermissions`,
  only for a session started with `--dangerously-skip-permissions`.
- Known: every hook's `permission_mode`; a headless session's `system/init` and, on each
  change, `system/status`.
- Changed, headless: the SDK's `set_permission_mode` at once, answered and confirmed by
  `system/status`; `bypassPermissions` refused unless the session was launched with it.
- Changed, in a terminal: only at its terminal; Shift+Tab cycles `acceptEdits` → `plan` →
  `auto` → `default`, so a node holding the terminal (`saarthi run`) can type Shift+Tab until
  the next hook reports the mode asked for. A session outside `saarthi run` can only be shown.

For the phase (item 18): the node keeps each session's mode (hooks, the stream) as session
state; clients show it beside the model and switch it: by `set_permission_mode` for a spawned
session, by Shift+Tab through the wrapper for a terminal one (cycling until the hooks agree),
not offered for others; `auto` joins the spawn form's modes.
