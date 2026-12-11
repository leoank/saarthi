---
id: AGS-20261211-j4436y
type: agent_session
schema_version: 1
title: The CLI's own tailnet identity for tui, ctl, connect and cp, with --direct; an experiment first, a per-user agent if needed
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-11T16:30+00:00
finished: 2026-12-11T16:54+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-11
author: agent:claude
---

## Task
The owner asked (2026-12-11) that `saarthi tui` and `ctl` (and so `connect` and `cp`) reach
the hub through the tailnet by default, with an option for the local network; they chose an
identity of the CLI's own (it must work with no node), an experiment first, the agent design if
needed, and the node's auth key.

## What happened
- [[EXP-20261211-j444nn]] ([[RUN-20261211-j47j61]], probe `crates/core/examples/tailnet_probe.rs`
  on the app's path): about 1 s per start from saved state; two processes on one identity
  knock each other off the tailnet. So a per-user agent: ADR-0085 (proposed).
- Built: `saarthi agent` (on demand, exclusive lock, private unix socket, `dial host:port`
  then bytes both ways, gone after ten idle minutes, `--stop`), a `Route` every command takes
  (`tailnet_hub`, default `http://saarthi-hub:7700`, `tailnet_authkey_file`, default the
  node's file; `--direct`, `SAARTHI_DIRECT`, `direct = true` for `hub`), `Hub::over` in the
  core for the TUI's sessions.
- A mistake caught: the agent first kept its files in the node's state directory and set its
  mode, which the node also sets to 0700 for its changes socket; the agent now has `cli/` of its
  own and the directory is back at 0700. The identity was moved, not joined again.
- Checked against the owner's hub from rogue: ~2.5 s for the first command (the agent's start),
  then 0.2 s each (0.28 s with `--direct`); six `ctl` calls and a `connect karkinos uptime`
  at once with the TUI open, all answered.
- neusis (edits only, for the owner to test and commit): ctl.toml names `tailnet_hub` and the
  node's key on every machine but ghost001, which keeps loopback with `direct = true`; its
  machine test's expected text follows. The experiment's device `saarthi-cli-exp` is left in
  the tailnet for the owner to remove.
