---
id: AGS-20261228-2dk1xr
type: agent_session
schema_version: 1
title: "the terminal's session page: the session's state in one place beside the prompt, a table of its agents"
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-28T02:12+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-28T04:23+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-28
author: agent:claude
---

## Task
From the coordinator with the owner's words of 2026-12-28 (`docs/design/history.md`, *After 0.31 in use*): the prompt with the session beside it (D), its rows where the window is small (C), a key between them, and a session's agents as a table over its talk (B).

## What happened
- `tui/prompt.rs` holds both ways and what is known of a session; `session.rs` the talk, the table and the words. The block from 100 by 30 on, by the window alone. Ctrl-D; kept in the file `prompt` beside the filter's.
- Drawn by `spikes/33-terminal-design/sessions.sh`: 19 states at 80x24, 120x40, 200x40 and 240x60.
- Used in tmux against a hub, a node and a stand-in for Claude: started, asked, answered, a paste of 200 lines, killed, with 5 and with 15 agents, unanswered; the window dragged from 160 to 59 columns and from 45 to 16 rows and back, with one change at each border.
- **Surprises**: only in use was it seen that an agent's step names files by their whole path, whose telling end was cut: it is told from the session's folder now.
- Decided without asking: the borders, the key, and that the block's lines stay where they are when one is empty.
- **The models offered** (the owner on 0.31.1: *"The models selection sheet is wrong."*): asked for of the agent, the machine and the account that a form or a session names (`state/models.rs`). Tried with the real Pi, two made-up servers and no network.
- **The modes**: Shift+Tab goes on in its cycle, and Ctrl-Z lists all that `Caps.modes` has, bypass with one more question. Switched in a running session of the real Pi.
- **Code in three colours** (`tui/code.rs`): read by a thread of its own, drawn plain until then, kept by text and language. A line is broken alike before and after. In 16 colours none of the three, after counting blue and green on the grounds of six terminals, and looking.
- **The keys**, as every Ctrl letter means something in a terminal: the modes went under the models in the sheet of Ctrl-O, and where the session stands at the prompt is chosen in the sheet of `p`. Ctrl-D and Ctrl-Z do nothing.
- **The background shells** (answer A of [[ART-20261228-4em4vz]]): a list and a page for each, by the core's `tasks`, `task_output_since` and `Written`, in the app's words. Used in tmux with a stand-in that starts two, one of which writes over its line.
