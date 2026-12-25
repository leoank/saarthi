---
id: EXP-20261225-n6fjn9
type: experiment
schema_version: 1
title: Does claude read and write a project's memory through a link that leads out of its config directory
asks: "whether claude reads and writes a project's memory through a link out of its config directory, in a box"
found: "yes to both (draft): the link is read and written through and stays a link"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey3n3]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
ADR-0105 gives each session a config directory of its own and keeps a project's memory one a profile. claude keeps the memory inside the config
directory, so a session's `projects/<project>/memory` would be a link to the profile's. Does claude read a memory through the link,
and write to it, in a box where the target alone is granted beside the session's own directory?

## Hypothesis and predictions
- P1. A new session finds in its memory what was written there by another, through the link.
- P2. Told to remember something, it writes a file that is afterwards in the profile's directory, and the link is still a link.
- P3. The session's own writing beside it (`projects/<project>/<id>.jsonl`) goes to its own directory, not to the profile's.

## Plan
`spikes/38-containment/memory.py`, on the Mac with real claude (haiku) in the box of `spikes/33-confinement`, through the deployed `saarthi run`: two turns, the
second in a new config directory with a link to the same memory.

## Success criteria
P1 and P2 hold: the link it is. If P1 fails the memory is mounted (Linux) or given up (macOS), and the guide says so.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-naf8cn]].

- **P1 to P3 hold**, with claude 2.1.354, in a box where the memory's own directory is granted beside the session's.

So a project's memory stays one a profile, in the directory it is in today, with a link in each session's config directory. A memory that sessions share is a
way for one to put words into the next, as it was.

Not tried: whether claude replaces the link when it reorganises its memory; a memory with directories in it.
