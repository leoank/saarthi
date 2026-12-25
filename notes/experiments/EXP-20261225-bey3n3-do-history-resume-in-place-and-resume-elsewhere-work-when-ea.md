---
id: EXP-20261225-bey3n3
type: experiment
schema_version: 1
title: Do history, resume in place and resume elsewhere work when each sandboxed session has a config directory of its own
asks: "whether history, resume in place and resume elsewhere work when each sandboxed session has its own config directory, and what the index costs"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey1ps, EXP-20261214-rkr5d2, EXP-20261224-g67txn]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [confinement]
---

## Question
EXP-F5 of `docs/cleanup-plan.md`. A profile's sessions share one config directory, so each reads the others' transcripts. With a
directory for each (`<state>/sessions/<id>/claude`), found by the node, do history, resume in place and resume
elsewhere still work, and what does the finding cost with a thousand of them?

## Hypothesis and predictions
Written before any probe.
- P1. With a patch of under 100 lines to the node, a session in a directory of its own is spawned, is in history, is
  resumed in place, and is resumed on another node from the hub's copy; the workspace's other tests still pass.
- P2. The scan of the registries, which the node does every 2 s, takes under 100 ms over 1,000 session directories, and
  so does listing all their transcripts.
- P3. Real claude resumes a session whose transcript was put into a config directory that has nothing else, and has its
  context.
- P4. **Something is lost: the project's memory.** claude keeps it in the config directory, so sessions apart no longer
  share it, and a session does not find what an earlier one of its profile learned. The profile's memory
  directory would have to be shared by itself.
- P5. `.claude.json`, plugins and the linked `claude_files` have to be in each directory; making one takes under 50 ms.

## Plan
1. `spikes/33-confinement/apart.patch`, on a copy of the repository: the directories apart, and a hub test,
   `apart.rs`, of the three flows with the stand-in claude of `lineage.rs`. The whole workspace's tests on a Linux
   builder (`checks.x86_64-linux.workspace`).
2. The scan's and the listing's time with the node's own functions, over 1, 100 and 1,000 directories, in a test of the
   same patch, on Linux and on macOS.
3. `f5-claude.sh`: P3 and P4 with real claude through the deployed `saarthi run`, three turns.

## Success criteria
P1 and P2 hold: then 6.4's first bullet is a directory a session. If a flow fails, the config directory stays one a profile
and the guide says that a profile's sessions can read each other's transcripts.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
