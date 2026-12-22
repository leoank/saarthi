---
id: AGS-20261222-hanw7c
type: agent_session
schema_version: 1
title: "Test build experiments: checks.workspace in the dev profile instead of release"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-22T15:46+00:00
finished: 2026-12-22T16:26+00:00
created_entities: [EXP-20261222-hanze7, RUN-20261222-hap3hr]
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-22
author: agent:claude
---

## Task

After EXP-20261222-e11h8t found the tests' release build holding checks.workspace, measure
building it differently: release on deps built with the tests, and the dev profile.

## What happened

- RUN-20261222-hap3hr: after a change, alone, A (release, committed) 404 s, B (deps with
  the tests) 543 s, C (dev profile) 211 s; 275 tests passed in each. Caching the
  dev-dependencies saves nothing; the dev profile halves the check.
- The 14 to 18 minutes of the earlier run were the test build sharing the machine with
  both packages; alone it compiles in 5 minutes.
- Not changed in the flake: switching the check to the dev profile is for the owner.
