---
id: AGS-20261228-06dqtq
type: agent_session
schema_version: 1
title: E4 a model of ones own as an account of the hub
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-28T00:10+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-28
author: agent:claude
---

## Task
E4 of [[PHS-20261224-fy1g33]]: accounts of other providers at the hub, first for a model of the owner's own, so that Pi has it in a
sandbox and on every machine. "go with your plan for the Pi account" (the owner, 2026-12-28).

## What happened
- [[EXP-20261228-058fy4]] before the ADR was amended: our extension can make a server known to Pi, and a `models.json` of the person's
  with the same name does not lead the request elsewhere when it goes by a mark. 16 of 16.
- ADR-0108 amended: the address and the models are in the hub's own file; the key is an account's; no page and no call says where it is sent.
- Built: `--model-servers` and `servers.rs`, the relay for one call with the key covered, `Harness::takes`, an account's harnesses, the
  usual account by harness, the page's *at*, `saarthi node --account --agent`.
- `crates/hub/tests/own_model.rs` has the real Pi on the host and in a sandbox with no network, with a stand-in for the server.
- Surprise: with Claude Code's usual account set on a machine, a start of Pi without an account was refused; each harness has its own now.
- Not done: the owner's real model, whose key is theirs to put there; a key of Anthropic's, OpenAI's or Google's; a ChatGPT login.
