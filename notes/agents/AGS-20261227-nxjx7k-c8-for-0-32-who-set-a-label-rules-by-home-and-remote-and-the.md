---
id: AGS-20261227-nxjx7k
type: agent_session
schema_version: 1
title: "C8 for 0.32: who set a label, rules by home and remote, and the projects view drawn"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T19:57+00:00
active: 2026-12-27T21:06+00:00
finished: 2026-12-27T21:06+00:00
created_entities: [EXP-20261227-nxk3yk, RUN-20261227-nyng7s]
edited_entities: [PHS-20261224-fy1g33]
outcome: done          # done | failed | aborted | pending
created: 2026-12-27
author: agent:claude
---

## Task

C8 for 0.32: an ADR first, then the hub (migration 0009, protos by adding, tests with an older client and node), the CLI, and the page's
*Projects* drawn in two answers and not built.

## What happened

- [[EXP-20261227-nxk3yk]] before the ADR: git's own files say which repository a directory is of, and an address may have a
  credential in it. So the node makes the name and sends that alone.
- ADR-0117, and two questions to the owner: does a member's own label ever leave a quota (no), may a member make rules (their own).
  "Go with your picks", on 2026-12-27.
- The node says the repository and the home; the hub keeps who set each label in two layers, as those who decide have it and what the
  session's person changed over it; a quota counts by both.
- `saarthi rule`, and who set each label in `about`, `label` and the JSON.
- Surprise: the test of a way back to 0.30 and forward found that 0009 could not be run a second time. It can now, and what 0.31
  changed in between is taken over.
- Surprise: the node, asked while the hub is away, said no repository where the hub had said one. A test holds the two against each other.
- Surprise: with the tests' temporary folder inside this checkout nine of them fail, as their sessions are then in a repository that
  nobody trusts. They pass in nix's own build, outside of it.
- The drawing is one file outside git, for the owner to look at; it is no round of `docs/design/history.md` until they have.
