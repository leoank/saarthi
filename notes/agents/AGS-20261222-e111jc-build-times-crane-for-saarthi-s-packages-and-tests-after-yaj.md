---
id: AGS-20261222-e111jc
type: agent_session
schema_version: 1
title: "Build times: crane for saarthi's packages and tests, after yajna's build-time experiments"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-22T12:46+00:00
finished: null
created_entities: [EXP-20261222-e11h8t, RUN-20261222-e5azs4, RUN-20261222-h08hq7]
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-22
author: agent:claude
---

## Task

Apply what yajna's build-time experiments found (yajna's b9azzq, 0jm6ws and crmb4p experiments:
no LTO, crane, tests in checks only) to saarthi's flake, and the test-related fixes.

## What happened

- saarthi's release profile already had no LTO and its packages already skipped their
  tests, so crane was the lever left: the two packages and checks.workspace each built
  every dependency again. They now share one dependency derivation (crane), and the git
  dependency (yajna-serve) needs no hash of its own.
- crane vendors each crate as a symlink, which broke uniffi_bindgen's askama templates
  (their config is found through `..` from a canonical path); the vendored sources are
  copied with the links resolved.
- checks.workspace already failed before this change, on macOS: the hub's exec tests start a
  command in `$HOME` (`/homeless-shelter` in the sandbox) and a node test needs `lsof`,
  which the sandbox's PATH lacks. The check now has a home of its own and nixpkgs' lsof.
- EXP-20261222-e11h8t measures the rebuild after a one-line change, today's flake against
  crane (RUN-20261222-e5azs4); the first attempt stopped on the old check's failures, so the
  baseline gets the same two check fixes.
- RUN-20261222-e5azs4: 1044 s before, 1200 s with crane for both packages and the tests
  after a one-line change, held by the tests' release build either way. The owner asked
  whether crane helps neusis, which builds the packages only: RUN-20261222-h08hq7 rebuilt
  each alone, `saarthi` 143 s to 58 s, `saarthi-hub` 119 s to 43 s. crane shares nothing
  with other projects' Rust builds. The owner keeps the test fixes; crane awaits their word.
- `checks.workspace` with crane, a HOME and lsof builds and passes on macOS (both runs).
