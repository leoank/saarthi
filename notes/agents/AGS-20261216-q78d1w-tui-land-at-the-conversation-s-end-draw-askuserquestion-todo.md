---
id: AGS-20261216-q78d1w
type: agent_session
schema_version: 1
title: "TUI: land at the conversation's end, draw AskUserQuestion, TodoWrite and Agent, an open question from the transcript, and answering it by keys under saarthi run"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-16T21:08+00:00
finished: null
created_entities: [AGS-20261216-q78d1w, EXP-20261216-qbhtsh, RUN-20261216-qbjfq6]
edited_entities: [PHS-20261214-rk9bm8]
outcome: pending          # done | failed | aborted | pending
created: 2026-12-16
author: agent:claude
---

## Task
The owner, 2026-12-16: an AskUserQuestion open in a session did not show in the TUI. Draw
Claude's tools properly (AskUserQuestion, TodoWrite, Agent), show a question still open, and
answer it from the TUI and the app for sessions under `saarthi run` only; no longer hold.

## What happened
- The question was in the TUI's view, below the window: the session opened short of its
  end (item 24, not reproduced afterwards). Its hold had ended at nine minutes (19:06 and
  19:19 questions), so the hub no longer counted it.
- Item 25 (4da3fd6): every question with its options and the one picked; TodoWrite as
  checkboxes; an Agent's report folded longer. Then (1ceecce) the row's detail became the
  questions as JSON so clients can draw and answer from `questions_of`; the app formats it.
- [[EXP-20261216-qbhtsh]]: the October PTY driver sent keys before the dialog was drawn (its
  wait matched the prompt's echo); a new driver rendering with pyte (from nixpkgs for the run)
  showed the dialog's tabs and what each key does. Four rounds on haiku under mrclmb.
- Items 26 and 27 (1ceecce, ADR-0091): `AnswerQuestion` to the hub and node; the node answers
  through the hold if any, else types through the wrapper. Decided myself: the node builds the
  keys (not the client), refusing own words on a multi-select and more than nine options.
- Checks: workspace tests (one spawner test failed once under load and passed alone and on
  the rerun), clippy, the APK builds. Not tried end to end on the fleet.
