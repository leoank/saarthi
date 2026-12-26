---
id: AGS-20261225-rtf377
type: agent_session
schema_version: 1
title: "A prompt that was sent stays in the box: found, brought about and mended; the ninth build of dusk"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T22:35+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T23:00+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The owner: *"I also found today in the app, that even after sending a msg, the msg stayed in the prompt box. It doesn't happen always so I am not
sure how to reproduce it. but do check."* And: *"I was not using voice or folding/unfolding the phone. Also the msg was sent"*. Which build it was is not known.

## What happened

Each moment was brought about in the emulator with the eighth build and then with the ninth: a hub that comes to a save late
(a build of ours), a link that can be slowed, made deaf or cut, a hub held still, and an input method of ours that writes when it is told.

| Moment | The eighth | The ninth |
|---|---|---|
| The prompt arrives, its answer does not (the link is cut, or 45 s without a word) | **the whole prompt stays**, a line says *Not sent*, and the session goes on with it | it leaves as the link is back and the session shows it |
| The session is left and opened again while the prompt is on its way | **the whole prompt stays**, and nothing is said | empty |
| A save that is under way as one sends, and reaches the hub after the prompt | the box is empty, the hub has the text, and **on coming back it is there again** | empty; the hub is put right |
| The echo of an older save over a slow link | **what was typed since is lost** | stays |
| Typed without a link, and the app ended | **lost** | there, and saved once connected |
| The keyboard writes its composing word again on the emptied line | that word stays, not the prompt | empty |
| The keyboard mends its word while the prompt is on its way | nothing: the line takes no writing then | the same |
| A space at the end, on the same screen or after the app was ended | nothing | the same |

With the emulator's own keyboard (Gboard, composing) the line was empty in both; it does not write its word again.

The first is the likeliest for the owner, as it says so only in one line in pink over the box; the second and third say nothing.

- The rule stands alone in `Draft.kt`, with nine tests; the model has one for each session, whatever screen shows it. [[ADR-0089]] has what changed.
- Also tried: a new session, *interrupt and send*, a prompt that is queued and words written after it, a draft written in the terminal while
  the phone shows it.

This was a hunt for a fault, tried without an experiment's page before it.

Not tested: a real phone, Samsung's keyboard, swiping, a dictation's last words after the send. A prompt under way when Android ends the app is not
known as one afterwards: if the hub never had it as a draft it stays on the line.
