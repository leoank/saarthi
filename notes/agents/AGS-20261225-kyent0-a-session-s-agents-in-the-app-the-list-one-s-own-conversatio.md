---
id: AGS-20261225-kyent0
type: agent_session
schema_version: 1
title: "a session's agents in the app: the list, one's own conversation, the ways between them"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T18:09+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T18:25+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The last part of C9 of [[PHS-20261224-fy1g33]]: a session's agents in the app, by ADR-0104 and the drawings, brought together with
what the seventh build changed; and a page of pictures for the owner.

## What happened

- `session/Agents.kt`: an agent's line in the talk and among the steps, a message, the line in the prompt's pane, the list, one's own
  conversation. That is the session's `Conversation`, read alone.
- `core`: where an agent was started stands by itself between the stretches of steps, in the TUI too. In a list those not heard of for
  long stand after those at work.
- The page: [[ART-20261225-m2n113]], 20 pictures the app took, three questions.
- Tried with main's hub, four nodes and made-up transcripts as Claude Code writes them: eight agents (three at work, nested two deep, one woken
  again, one in the foreground, one at its limit, one silent) and thirty (twelve at work, four nested, two failed); a request while
  agents work; folded, unfolded, by day, letters at 1.3.
- What looking changed: "3 agents at work" beside a request left less than a line of the command at 1.3, so it goes meanwhile; the
  session's menu said *ready* while agents worked; the steps' sheet was gone on the way back from an agent; *hide steps* put an
  agent's page over the talk; thirty agents ran under the status bar.

Decided without asking: an agent's start never folds; a silent one is in no number and has no time; back from an agent goes to where one
came from (the list, the steps or the talk), not to the agent before.

Not tested: a real claude's agents, a real phone, TalkBack. The silent one was made so in the test hub's own database, as twenty
minutes are the hub's rule and tested there.
