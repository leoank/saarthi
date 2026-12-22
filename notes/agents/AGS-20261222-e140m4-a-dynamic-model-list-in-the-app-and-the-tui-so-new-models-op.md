---
id: AGS-20261222-e140m4
type: agent_session
schema_version: 1
title: A dynamic model list in the app and the TUI, so new models (Opus 5.6, Sonnet 5.6) can be picked
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-22T12:46+00:00
finished: null
created_entities: [EXP-20261222-e14df0, RUN-20261222-e1g04a, RUN-20261222-e1gcwz, RUN-20261222-e5n60a, RUN-20261222-ebmn40]
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-22
author: agent:claude
---

## Task

The app's and the TUI's model pickers offer a fixed list of aliases; Opus 5.6 and Sonnet
5.6 (released 2026-12-21) could not be picked. Find by experiment where a dynamic list can
come from, then build it.

## What happened

- EXP-20261222-e14df0: the Models API answers through the hub's relay to both accounts with
  every model, name, line and efforts (RUN-20261222-e1g04a); Claude Code 2.1.354 knows the
  5.6 models and takes full ids everywhere (RUN-20261222-e1gcwz); a typed `/model` asks
  "Switch model?" after a first turn and saves the choice as the user's default
  (RUN-20261222-e5n60a), and an Enter confirms it while putting the settings key back
  leaves the session on its new model (RUN-20261222-ebmn40).
- Side effect on the owner's machine: the first attempt of RUN-20261222-e5n60a (a mistaken
  `-- claude` that made "claude" the first prompt) left `model` in `~/.claude/settings.json`
  at `claude-opus-5-6`; no backup holds the value from before. Reported to the owner; the
  later runs restore the key they found.
- The owner chose: aliases plus every active model; the node confirms the dialog and puts
  the user's defaults back (ADR-0093).
- Built: the hub's `ListModels` (the relay's client, kept an hour, stale on failure), the
  core's `list_models` and `model_choices`, the TUI's three pickers and its background
  fetch, the app's four (both new-session forms, the account's default, the session's
  sheet), and the node's typed switch (`type_switch`, `defaults.rs`).
