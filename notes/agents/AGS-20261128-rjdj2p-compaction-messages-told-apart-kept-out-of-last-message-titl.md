---
id: AGS-20261128-rjdj2p
type: agent_session
schema_version: 1
title: "Compaction messages told apart: kept out of last message, titles and search, folded in the app"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-28T22:22+00:00
finished: 2026-11-28T23:05+00:00
created_entities: [EXP-20261128-rjdjkt, RUN-20261128-rjktqx]
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-11-28
author: agent:claude
---

## Task
The owner asked to push, use git revisions for `saarthi-client` for now, and whether
compaction messages can be told apart; if so, handle them so they cannot stand in for the
real last message, and fold them by default in the app.

## What happened
- Pushed 60d6944..a1f4128.
- In this session's own transcript (25 compactions) each is a `system` `compact_boundary`
  line and a `user` line with `isCompactSummary: true` holding the summary. What hooks a
  compaction fires was unknown and `AwaitTurn` rests on the Stop hook, so
  [[EXP-20261128-rjdjkt]] / [[RUN-20261128-rjktqx]] ran a `/compact` with logging hooks,
  isolated from the owner's hooks: no Stop and no UserPromptSubmit for it (PreCompact,
  SessionStart `compact`, PostCompact), the next Stop carrying the real reply; the summary
  only on the `isCompactSummary` line. Concluded positive as a draft.
- The probe first failed twice: run from this `saarthi run` session, it needed the relay's
  socket and the placeholder `CLAUDE_CODE_OAUTH_TOKEN` (`saarthi-proxied`). The first try,
  without the socket, sent a request to `http://api.anthropic.com` in plain HTTP, refused
  by the API; the same setup without the socket said "Not logged in", so no credential
  appears to have gone with it.
- Where a summary stood in for the person's message: the core made it a User item, so the
  app started a turn at it, offered "Edit and resend", jumped to it as the last prompt and
  listed it among the prompts; the hub's session opening (History's title, for a session
  resumed from a compacted one) and search took it as a prompt; `ctl`'s prompt listing too.
- Now: `Role::Compaction` in the core, folded in the app under "Compaction summary" (the
  boundary stays the caption "Conversation compacted"); the hub's opening and search leave
  it out, migration 0017 takes already-indexed summaries out of the index; `ctl` skips it.
- Decided without asking: not to subscribe the node to PostCompact so a manual `/compact`
  ends an `AwaitTurn` wait; it would rewrite every machine's hook settings and the Nix
  module, for a case no app has yet. Noted in the architecture as a known limit.
- Not seen on the emulator: the demo, which could show it without a hub, appears only with
  no hubs configured, and clearing the emulator's two hubs would lose its test setup. The
  app's change reuses the folded row thinking uses; the Android build passes.
