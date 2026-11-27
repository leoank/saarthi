---
id: AGS-20261127-me7vwb
type: agent_session
schema_version: 1
title: "Phase item 10: who resolves an app session's held requests and whether they notify the phone, by policy"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-27T18:36+00:00
finished: 2026-11-27T18:48+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-27
author: agent:claude
---

## Task
The owner asked to fix the `saarthi run` test that hung under a saarthi session, commit and
push, then build the next item of [[PHS-20261126-f3e51h]]: item 10, who may answer an app
session's held requests and whether they notify the phone, set per app by policy.

## What happened
- The test fix first (4d63d79, pushed): the wrapper tests in `crates/node/tests/run.rs`
  start `saarthi run` without `SAARTHI_RUN`, which leaked in from the session the tests
  ran under and made the wrapper exec directly, never saying hello.
- Item 10, decided without asking: who answers is the existing `Resolve` action, already
  expressible per app as `resource.launched_by == "client:<app>"` with an `unless` on the
  principal, so no `launcher` attribute was added to `Session`. Whether one hears of it is
  a new action `Notify` on a session, in the `read` group (a forbid on `read` hides a
  session's notifications too; a monitor hears of what it reads).
- The notifier checks `Notify` per recipient for every message carrying a node and
  session (permission, question, turn, ended): each push endpoint by its client, each held
  stream by its client, the ntfy topic as `Person::"owner"`. Usage and expiry alerts name
  no session and still go to everyone.
- Tests: a unit test of the per-app pair of forbids, and an end-to-end one in
  `crates/hub/tests/client.rs` with stored policies silencing the phone, then the topic,
  then the stream; it fails with the filter turned off.
- Docs: "An app's requests" in the hub guide, a line in Notifications and in Apps, and the
  architecture's authorization bullet.
- Left for later: the pending list still shows requests a client may not resolve; the
  usage and token alerts are not filtered by `ViewAccount`.
