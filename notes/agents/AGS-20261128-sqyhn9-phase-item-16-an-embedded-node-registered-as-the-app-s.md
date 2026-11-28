---
id: AGS-20261128-sqyhn9
type: agent_session
schema_version: 1
title: "Phase item 16: an embedded node registered as the app's"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-28T23:26+00:00
finished: 2026-11-28T23:45+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-28
author: agent:claude
---

## Task
The owner asked to push the compaction work and build item 16 of [[PHS-20261126-f3e51h]]:
an embedded node registered as the app's, recorded by the hub and kept apart from the
owner's machines in the app's Agents list.

## What happened
- Pushed a1f4128..642f4a5.
- ADR-0082 says a node belongs to a person or is embedded in one app, with identities the
  hub records, never claimed, and the agenix files as the bootstrap; App principals and
  their tokens come with item 20. So, decided without asking: the node-token file's line
  may end in `app=<client>`, naming the app by its client name; the hub records it on the
  node at each registration (`nodes.app`, migration 0018) and lists it as `Node.app` in
  the launcher form `client:<name>`, to compare with `ListNodesResponse.you`. The hub
  refuses `app=` in the client-token file and warns when it names an unknown client.
- Cedar does not see it yet: the schema's `Node.app` is an `App` entity, and apps are
  plain clients until item 20; `node-accounts` already holds an embedded node to its app's
  grant once they exist.
- The phone: the Agents header counts machines and app nodes apart, the filter lists app
  nodes in a section of their own with their app, and New session offers only the
  person's machines (decided without asking: an app node's spawn roots are the app's).
  `ctl nodes` marks `app: <name>`.
- Test: `crates/hub/tests/embedded.rs`, an embedded node on an `app=` line listed as the
  app's and a machine without; `tokens.rs` unit test of the line's forms. Docs: the hub
  setup's token files, Embedding a node ("The app's node"), the architecture.
