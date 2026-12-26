---
id: AGS-20261226-pd5e1d
type: agent_session
schema_version: 1
title: "F9: the modules' options, the threat model in the guide, and profiles for the Linux nodes"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T20:23+00:00
active: 2026-12-26T20:24+00:00
finished: 2026-12-26T22:14+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-26
author: agent:claude
---

## Task
F9 of `docs/cleanup-plan.md`: what F and D brought as options of the two Nix modules, one page of the guide that somebody reads before they trust saarthi with a machine, each claim of it read in the code, and the edits for the owner's fleet as a patch outside this repository.

## What happened
- What a repository can do was known for Pi and not for Claude Code: [[EXP-20261226-pd5shb]] first.
- Then [[EXP-20261226-phcx0z]] and ADR-0114: our hooks cannot be turned off by a project, nor the machine's own login sent to an address that it names.
- Writing the page found a claim that was false: the word by which a session asks was in Claude Code's arguments, for every user of the machine to read. It is in a file now.
- The two modules, with a test that a profile's options are the fields that the node reads.
- The fleet's edits as a patch, evaluated against this tree in a clone. The fleet itself was only read.

## Left open
- The Mac's Nix daemon trusts its admins, and a sandbox reaches it: as good as root. The owner's to decide.
- The hook port takes events from every user of a machine, and the node's log on macOS lies in `/tmp`, readable by all. The page says both; neither is mended.
