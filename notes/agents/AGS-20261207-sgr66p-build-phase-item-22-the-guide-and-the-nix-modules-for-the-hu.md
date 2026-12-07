---
id: AGS-20261207-sgr66p
type: agent_session
schema_version: 1
title: "Build phase item 22: the guide and the nix modules for the hub's new options"
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T23:13+00:00
finished: 2026-12-07T23:20+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task
Build phase [[PHS-20261126-f3e51h]] item 22: the hub's new options in the NixOS module and
the guide (policy file, secrets key, admin listener), and how to add an app.

## What happened
- `policiesFile` was in the module already (item 8). Added `secretsKeyFile` and an `admin`
  group of options; decided without asking: assertions mirror the binary's start-up checks
  so a bad configuration fails at evaluation, and `admin.openFirewall` exists but the guide
  recommends the tailnet interface's firewall instead.
- Two module tests (`test-hub-admin`, `test-hub-admin-checks`); breaking one expectation on
  purpose failed the check, naming the test, so they run.
- The guide: the NixOS example with the new options and a `tailscale cert` renewal service
  (the shape of what the owner runs), the admin page section no longer pointing at
  `extraArgs`, node and embedded-node tokens from the page, and *Adding an app* rewritten
  around the page; its example Cedar policy was checked against the schema with a
  throwaway test.

