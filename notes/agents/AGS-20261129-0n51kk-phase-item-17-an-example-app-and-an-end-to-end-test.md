---
id: AGS-20261129-0n51kk
type: agent_session
schema_version: 1
title: "Phase item 17: an example app and an end-to-end test"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-29T00:36+00:00
finished: 2026-11-29T00:47+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-29
author: agent:claude
---

## Task
Item 17 of [[PHS-20261126-f3e51h]]: an example app and an end-to-end test, an embedded node
and a client in one process, spawning and collecting a session against a test hub.

## What happened
- `crates/node/examples/app.rs`: `run(Config)` starts an embedded node, connects a
  `saarthi-client`, finds its node as the one whose `Node.app` is the hub's `you` for
  this client (item 16), spawns a session labelled `job=<job>` under a hub Claude account
  (an embedded node has no login of its own), collects the reply with `collect_turn`
  (item 13) and stops the node; `main` reads the hub, token files, directories, account
  and prompt from the environment.
- Decided without asking: the test includes the example's file (`#[path]`) and calls its
  `run`, so the test runs the example's own code and `cargo test` keeps the example
  compiling; no separate example crate.
- `crates/hub/tests/example_app.rs`: a test hub relaying for one Claude token, the app as
  `test-client` with `app-node`'s line naming it; the stand-in `claude` reads the hook URL
  from its `--settings` and posts UserPromptSubmit and a Stop with `last_assistant_message`
  for each prompt, as Claude Code does.
- The first run of the test took 93 s; every run after, about 0.6 s (five in a row). The
  60 s timeout around `run` did not fire, so the time went outside the example (the test
  hub's start or stop, or the first launch of new binaries); not reproduced.
- Docs: Apps ("An example"), Embedding a node, the architecture.
