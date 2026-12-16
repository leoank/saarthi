---
id: AGS-20261216-ctpk15
type: agent_session
schema_version: 1
title: "Move the owner's notes from using saarthi into Morphing sessions and build them: a TUI preview pane, a complete scrolling shortcuts list, drafts kept on the hub with $EDITOR in the TUI, a better background-shells view, and History filtering"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-16T11:40+00:00
finished: 2026-12-16T12:27+00:00
created_entities: []
edited_entities: [PHS-20261214-rk9bm8]
outcome: done             # done | failed | aborted | pending
created: 2026-12-16
author: agent:claude
---

## Task
The owner added five notes from using saarthi to `notes/tasks.md` (2026-12-16) and asked to
move them onto *Morphing sessions* and build them all, asking where unclear: a preview pane on
the TUI's Agents tab; a complete, scrolling shortcuts list with no F1; drafts kept on the hub
across machines, the app and the TUI, with `$EDITOR` in the TUI; background shells shown whole
and better in the app and the TUI; History in the TUI quick and filtered like Agents.

## What happened
- Asked two questions first. The owner chose drafts one per session, shared live, last
  write winning; and `?` on an empty box for the keys in an open session.
- Items 5 to 9 on [[PHS-20261214-rk9bm8]], built in order 9, 5, 6, 8, 7, one commit each:
  48dc5c8 and 9d6496a (History: the jank was each load awaited inside the TUI's event loop,
  now in the background with stale answers dropped, plus its own filter); 3565b34 and
  cf3e15c (preview pane; 3565b34 went in with a view test failing, fixed in cf3e15c);
  4c46d21 (shortcuts); 2016a9e (background shells); 15a76f1 (drafts, ADR-0089, accepted as
  the owner chose it here).
- No experiment: nothing rested on an outside system's behaviour; drafts are the hub's own.
- Checked by hand in tmux against the owner's hub: History's filter and responsiveness, the
  preview pane wide and narrow, the shells window on a real session, Ctrl-E with a stand-in
  editor. Not seen: the app's new shells sheet and drafts (the emulator's hub was not
  running), and drafts end to end on the real hub, which needs this version.
- Left alone: the fork experiment's ORCHID sessions in the owner's history (rogue, 14
  December), which the owner may want to delete.
