---
id: AGS-20261225-bnj37n
type: agent_session
schema_version: 1
title: The app in saarthi's design merged with the core that reads facts, in a clone, and what came of it
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T10:37+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T10:37+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

Merge `saarthi/design-system` into main in a clone, after the lists in [[AGS-20261225-aan1gf]], [[AGS-20261225-6mxjmz]] and
[[AGS-20261225-512wz0]]; take out of the app what the core has now; try it with a hub and nodes built from the same tree.

## What happened

- `rows.rs` is main's, with the stretches written anew on it: by a call's kind and not its name, a result being the call's own.
  A subagent's items fold with the step that asked for them and are no steps of the session. A `Step` has the core's
  `ToolKind`, and what was said is `said`. `ConversationView::doing` is new: the call that is open, for the pane under the talk.
- The app goes by `Session.caps` where main's did, reads an open question as questions, and shows what stopped a turn with its words.
- Three clean-ups: the projects' functions, the formatters, and the words of modes and tools (`mode_word` and `verb` are
  exported, `tool_verb` is gone).
- Tried against a hub and four nodes of this tree with a stand-in claude, folded and unfolded: every page once, and the
  review's findings 1, 3, 6, 9 and 11 again.
- Two calls made at once have each its own result now. Before, by the order of the lines, the app gave one to the other.
- C9 came to main meanwhile and was merged after it. `rows.rs` merged by itself. A message, or an agent's report, is a folded line
  that says what it is; a turn that one began has no prompt on its line; a prompt typed during a turn is on the map of prompts. Tried
  with a stand-in that writes an agent's start, its report, another session's word and a prompt typed meanwhile.

Not tested: a real phone, a real claude, a record that `migrate-v1` moved, a harness that cannot do everything.
