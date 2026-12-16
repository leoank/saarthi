---
id: AGS-20261216-gk75wv
type: agent_session
schema_version: 1
title: "TUI: background shell output fetch, conversation preview with Tab focus, copy key and selection mode, long commands folded, filters that scale"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-16T15:06+00:00
finished: 2026-12-16T15:42+00:00
created_entities: [AGS-20261216-gk75wv]
edited_entities: [PHS-20261214-rk9bm8]
outcome: done             # done | failed | aborted | pending
created: 2026-12-16
author: agent:claude
---

## Task
The owner's notes of 2026-12-16 on the TUI, as items 10 to 14 of [[PHS-20261214-rk9bm8]]:
move a background shell's output fetch off the event loop (after a hang on Ctrl-B Enter),
fold long shell commands with a key to expand, make the Agents preview show the live
conversation with Tab focus, copy without the mouse (a copy key and a line selection), and
replace the ←→ stepping of the Agents and History filters with something that scales.

## What happened
- Tried to reproduce the hang on the live hub: terminal sessions' shells opened at once;
  a small headless probe session on rogue (`purpose=bg-probe`, ended after) answered
  `ctl bg` in 0.4 s idle and in a 45 s foreground command. Not reproduced; the owner said
  it was a session in the yajna repo and works now. The fetch was awaited in the event
  loop, refetched every 3 s while following, so a slow answer stopped every key: moved to
  a spawned task (651065a).
- Folded commands (64d8a62): Claude Code gives the command itself as the description when
  told none, which is why the sheet showed it twice; such a description is now dropped.
- Filters (58f51e3): Enter on a field lists its values, typing narrows them by every word;
  a repository or `key=value` label not loaded can be set as typed, since the hub may hold
  sessions the client has not paged in. Decided myself; conventional.
- Preview (dd45b29): a second `OpenedSession` follows the session under the cursor after a
  200 ms rest, shares the open session's cache, and is ended before a full open so the
  open starts from it. Decided myself: Tab gives the preview the keys on the Agents tab,
  so Tab no longer moves to History from there (1-5 and Shift-Tab still do).
- Copying (7a3fe6d): OSC 52, and inside tmux the same wrapped for passthrough. Ctrl-Y and
  Ctrl-V in an open session, since letters go into the prompt box. The preview's `y` copies
  Claude's latest reply, falling back to the hub's record when a long turn of tool calls
  fills the 300 lines the preview holds. Not checked into a real clipboard: no tmux client
  was attached here; the escape's bytes are tested.
- Checks: `cargo test -p saarthi`, clippy (only the known warnings outside the CLI),
  `nix build .#saarthi .#docs`, each feature driven in tmux against the live hub.
