---
id: AGS-20261225-aan1gf
type: agent_session
schema_version: 1
title: "What a fresh review found in the app: touches, words and answers that could go to another session, and the sixth test build"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T09:24+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-25T09:24+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

After [[AGS-20261225-6mxjmz]] and under [[REV-20261224-gwvy1h]]: a reviewer with a fresh context read the app and found twenty
things, seven of them serious. All are fixed, and the sixth test build has them. The fifth was never installed on the phone.

## What happened

- Another session is another screen. One request is shown at a time; it is dim once answered, and deaf for 400 ms when it has just
  come under the finger. Words go when they were taken and not before.
- What a pane shows is moved and not built again when the phone is folded: choices, a sheet with a prompt in it, the place in a
  talk, a shell and a notebook's page were folded and unfolded and stayed.
- With text at 2.0 and the keyboard up what is asked had no height left, and unfolded its parts lay over each other. Now all but the
  question, its answers and the line steps aside there. Tried at 344 and 690 dp.
- Main thread over 20 new messages in a talk of 1,600 items and 400 turns, on the emulator: 160 to 202 ms before, in eight runs, and 135 to 159 after,
  in four. The reviewer was right about the cause; the cost was about 1.5 ms an event on this machine.
- Found while trying it: **a cold start that never draws**. The screen and the service that holds the link each made the first call
  into the core, and JNA 5.17 let them wait for each other (its threads' stacks show it). Once in about a hundred starts here; I could not
  bring it back in 40 more. The core is now loaded on one thread before both. 60 starts of the build drew. v0.29.2 has the same.
- Also found: with large letters the photo and the microphone lay over "your prompt".

Decided without asking:

- One request at a time, the oldest first, with a line that goes to the next, in place of all of them over each other.
- An answered request that the hub does not close within 10 s can be answered again.
- Words begun as a prompt are not sent as an answer when a question comes meanwhile, nor the other way: the app says so and the
  second touch sends them.
- From 80% on, how full the context is stands in a session's head, in the colour of what waits.
- A tab held opens its workspace in the other pane also when that shows a page which would take both.
- An app from before this build cannot read the sealed token: going back means pairing again.

Not tested: a real phone, TalkBack itself (a wheel stood for it, and what lies behind the open area was gone from the
accessibility tree), a real claude, dictation and a photo during a fold, a project changed elsewhere, history's *give* with a
failure (both have unit tests).

## For whoever merges main

To the lists in [[AGS-20261225-6mxjmz]] and [[AGS-20261225-512wz0]]: `Connection.kt`'s `withHub` takes `taken`, called with whether it went through, and
`spawn` has it too; `Hubs.kt` writes `token_sealed` and no `address` and `token` keys; `AgentsModel.kt`'s `interrupt`, `resume`, `fork` and
`answer` have new parameters, and requests have `reply` and `taken`; `ConversationView::turn_rows` is new; the application class is `SaarthiApp`.
