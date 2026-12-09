---
id: AGS-20261209-krtvqr
type: agent_session
schema_version: 1
title: "Experiment: how Claude Code's next-prompt suggestion works and whether the app and the TUI can show it"
model: "claude-opus-5-5"
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-09T18:00+00:00
finished: 2026-12-09T18:46+00:00
created_entities: [EXP-20261209-krtvaq, RUN-20261209-ks25n2, EXP-20261209-m72qv9, RUN-20261209-m72rrd, EXP-20261209-m72qhj, RUN-20261209-m73stm]
edited_entities: [PHS-20261209-gmam6v, PRJ-0001]
outcome: done             # done | failed | aborted | pending
created: 2026-12-09
author: agent:claude
---

## Task

The owner: how Claude Code suggests the next prompt and whether the app and the TUI can offer
it, as an experiment and a phase item; push the commits (the deploy on neusis is theirs). Then,
in the same stretch: Claude Code's background shells and its permission modes, each its own
experiment, to expose them in the clients.

## What happened

- Pushed 14 commits (dfba3c7). Phase items 16, 17 and 18 added.
- Three experiments, a run and a script each, run on rogue against throwaway repositories
  under `target/live-work-*` (ignored by the node): see [[RUN-20261209-ks25n2]],
  [[RUN-20261209-m72rrd]], [[RUN-20261209-m73stm]]; conclusions drafted, `review: pending`.
- Surprises: nixpkgs' Claude Code launcher sets `DISABLE_NON_ESSENTIAL_MODEL_CALLS=1`; rogue
  has no Claude login of its own, so the turns ran on this session's node relay with the
  placeholder token; the folder-trust question defaults to "No, exit"; suggestions came only
  with `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1`; a terminal session's suggestion reaches the
  node as a `SubagentStop` hook; every `Stop` hook carries the session's background tasks;
  `auto` is a permission mode.
- Decided without asking: the raw captures stay out of git (`.gitignore` in each run's
  directory) since they carry this machine's environment and Claude Code's prompts; the runs
  record what they showed. The plan-mode turn left a plan file in `~/.claude/plans`.
- Not committed: the experiments wait for the owner's word.
