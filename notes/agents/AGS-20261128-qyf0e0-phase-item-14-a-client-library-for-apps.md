---
id: AGS-20261128-qyf0e0
type: agent_session
schema_version: 1
title: "Phase item 14: a client library for apps"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-28T21:48+00:00
finished: 2026-11-28T22:08+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-28
author: agent:claude
---

## Task
Item 14 of [[PHS-20261126-f3e51h]], asked for with item 13 before 12: a client library for
apps, the Rust client the core and `ctl` use, published as a crate with the protos; other
languages generate from the protos.

## What happened
- There was no shared client: `ctl` (and its TUI) and the core each wrapped
  `ControlServiceClient` with a bearer header put on by hand on every request. New crate
  `crates/client`, `saarthi-client`: `Client` derefs to the generated client behind a tonic
  interceptor that adds the token, so every RPC is a method taking its message; `node_id`;
  `collect_turn` (item 13's `AwaitTurn` asked again until done; named so it does not shadow
  the RPC); `endpoint()` with the phone's connect timeout and keepalives; `with_channel` for
  the core's tailnet channel. Re-exports `saarthi-proto` (`control`, `event`) and `tonic`.
- `ctl`, the TUI and the core moved onto it: their own client structs and the
  `request(...)` wrapping at some 50 call sites removed (done by a script that unwraps the
  balanced call, then checked by the build). The core's exported API is unchanged.
- The guide's Apps page now uses it (its examples compiled in a throwaway example target)
  and says how other languages generate from the protos; the architecture has the crate.
- Not published: the repository has no license, which crates.io requires, and publishing
  is outward and lasting, so it is the owner's call. `saarthi-proto` got `description`
  and `repository`, and would be published first. The guide says to depend by git
  revision until then.
- Checked: workspace tests and clippy, the crate's doctest, the guide's examples compiled,
  `nix build .#docs .#saarthi-hub`, and the Android app built on the changed core.
