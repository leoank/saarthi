---
id: AGS-20261227-47key2
type: agent_session
schema_version: 1
title: Codex as a third harness for 0.31, in a sandbox of ours
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T03:51+00:00
active: 2026-12-27T06:27+00:00
finished: null
created_entities: [EXP-20261227-47majk, RUN-20261227-4c65jv, RUN-20261227-4c59j2, RUN-20261227-50raf3, RUN-20261227-6a2cyk, RUN-20261227-6a54zn]
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-27
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]]). The owner's answer on ACP agents: "Leave gemini, but we do need codex support." In 0.31, only in a sandbox of ours, with a clear note that it asks by its own rules. First whether Codex's own `codex app-server` does better than
the ACP adapter, as an experiment with its predictions first; then a draft of ADR-0116; and, if what the plan rests on holds, the harness.

## What happened
- The experiment came first, its predictions before the first start. Codex's own app-server does each of the five that ACP did not: [[EXP-20261227-47majk]], ADR-0116 (proposed).
- Built: `harness/codex`, in a sandbox alone, with an API key alone. `crates/hub/tests/codex.rs` runs the real 0.180.0 through a client, a hub and a node, in seatbelt here and in bubblewrap in the machine of `nix/boxes.nix`.
- The owner has a ChatGPT login and would wait until the hub can hold one. So nothing is built for it, a start with one is refused with that reason, and what it takes is asked in ADR-0116.
- **Found by the tests**: a profile that names `auth.json` had the key in the sandbox, where the login's directory was not the one that the node's own environment names. The node now shuts out the file that it reads itself, for every harness that is told its login.
- **Surprises.** With nothing said Codex takes a directory for trusted by itself when its sandbox is off. In a file that we begin it writes its records in another shape than in one of its own, without a number for each line, so a line is known by its hash.
- Decided without asking: no `acceptEdits`; its web search off; an older version is refused, and a later one is started with a word that nobody tried it; `AGENTS.md` of the directory alone, up to 32 KiB, as it was at the start.
- The coordinator asked which directory Codex takes a trust for. It had been said for the session's own alone: in a folder within a repository that its person trusts in Codex, that repository's server ran and its rule let a command go unasked. Mended by one line, that no project's top is looked for; the test was red in every such place.
- The machine started anew at 05:18 and the clone was gone with `/private/tmp`. Its eight commits came back with their hashes, from the saved commands and a copy in the Nix store; every recorded output of the runs matches its hash.
- D8: the guide read whole as somebody new. It began with token files that nobody needs; now with an invite, tried on a hub of its own.
