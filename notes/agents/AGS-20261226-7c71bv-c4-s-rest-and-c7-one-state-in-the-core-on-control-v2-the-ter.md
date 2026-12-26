---
id: AGS-20261226-7c71bv
type: agent_session
schema_version: 1
title: "C4's rest and C7: one state in the core on control v2, the terminal and the app on it"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T06:43+00:00
active: 2026-12-26T07:57+00:00              # last activity; `yajna log` moves it
finished: 2026-12-26T07:57+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude-saarthi-design-system
---

## Task

What was left of C4 and then C7 of docs/cleanup-plan.md: one `HubState` in the core on `saarthi-client`'s watch, the
terminal and the app on it, and what v2 gives and v1 did not where it mends something. v1 stays in the hub.

## What happened

- The core speaks v2 alone. `HubState` lists, watches and connects again; the terminal and the app keep no watch of
  their own. Both moved in one commit, as the core's calls changed under both.
- A prompt, a start and a resume carry a request id for as long as nobody said what came of them. With the hub's
  answers cut off, a prompt went out once and a start made one session, by the hub's list.
- An id by the text of a prompt was tried and taken back: a second "continue" that is meant would have been answered as
  the first. It lives with the draft, as long as the doubt does.
- v2 names an MCP tool without its server. `OpenRequest.tool_name` has the whole name (revision 2); at a hub of 0.30.0
  the clients say that the server is not named. The fallback goes by a list of Claude Code's own tools: one that is not
  on it is said to be of a server, and an MCP tool named as one that is shows bare.
- A launch profile's network, begun answers that outlive the app, the project as a label of the start, and sessions
  without a project by the hub's own filter.
- On a link with half a second each way the app has its list after 8.0 to 8.5 s, 0.30.0 after 10.7 to 11.3 (three
  starts each, on the emulator).
- An app of 0.30.0 with a hub, a theme and two drafts, one typed without a link, was updated in place: all were there.
- Gradle took old bindings for new ones when `CARGO_TARGET_DIR` was set: `build-core.sh` reads `target/`. It has to be
  unset for the app.

Not tried: a hub over a tailnet, UnifiedPush, a real phone, and the app's own signing key.
