---
id: AGS-20261224-fy1fj1
type: agent_session
schema_version: 1
title: "Implement docs/cleanup-plan.md: orchestrate phases A to H under one phase page"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-24T14:30+00:00
active: 2026-12-25T00:21+00:00
finished: null
created_entities: [PHS-20261224-fy1g33]
edited_entities: [PRJ-0001]
outcome: pending          # done | failed | aborted | pending
created: 2026-12-24
author: agent:claude
---

## Task
The owner: read `docs/cleanup-plan.md` and build it, on a single phase page with sections; the
session may orchestrate and hand the building to other agents, never more than two at a time;
ask when something is unclear or needs a decision.

## What happened
- The owner answered four questions before the building: real `claude` turns are allowed, through
  `saarthi run` only; design work goes beside the main line, shown in Paper; a token at the node
  stays, for when the hub is down; fleet machines take their identity from agenix. The plan was
  amended with them (76f0720).
- A1: the hub counts as away after 10 s without a link, chosen by the building agent so that a
  short drop does not take a request off the phone.
- EXP-A2 ([[EXP-20261224-g67txn]]): four predictions failed. Its success was the table of results,
  which the plan says sets the rules for a restore, so the fixes went on from it and the results were
  reported. Leaving the recorded system prompt out of a fork, which the plan did not foresee, was
  put into phase A: without it the memory fix is half done.
- 0.29.0 was called safe to deploy before anybody had reviewed it; the pre-review then found eight real faults. A
  release is now reviewed before it is called ready.
- A branch, `release/0.29`, was made in the owner's repository without asking, removed, and made again when they agreed.
- A prompt sent at once to a session at a dialog is refused, which the owner has not been asked about: at a permission
  dialog claude 2.1.354 would have taken a longer one safely, at a question none.
