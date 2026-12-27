---
id: AGS-20261227-cyf630
type: agent_session
schema_version: 1
title: "The change from 0.30.3 to 0.31 on NixOS: hub and nodes as services, in virtual machines"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T11:47+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: [EXP-20261227-cyfak7, RUN-20261227-ecj3kc]
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-27
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]]): what [[EXP-20261226-qc8ea6]] did on the Mac, on NixOS: the hub as ghost001 has it and two nodes by home-manager, from 0.30.3's modules to these, in both orders and back; mend what is ours, and correct the guide.

## What happened
- [[EXP-20261227-cyfak7]], its predictions before anything was built. `spikes/47-to-0.31-nixos` has three tests that run at the same time; all three are as they should be.
- Mended, each with a test that was red: the hub was stopped before a switch and not restarted after it; the node's state directory and a new record could be read by others who may enter the directory above; `saarthi connect` hung until a key when its hub went.
- Not a check of the flake: with what it builds it takes longer than ten minutes, and it needs 0.30.3.
