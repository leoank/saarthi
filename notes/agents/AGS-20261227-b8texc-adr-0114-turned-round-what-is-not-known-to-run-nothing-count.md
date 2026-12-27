---
id: AGS-20261227-b8texc
type: agent_session
schema_version: 1
title: "ADR-0114 turned round: what is not known to run nothing counts"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-27T10:15+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-27T10:58+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-27
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]]): the review's fifth pass got past the trust of ADR-0114 in five ways ([[REV-20261224-fyf1kz]], T48 to T52). Not to patch the five, but to turn the rule round: what is not known to run nothing counts. Every probe of the reviewer's as a standing test, the time that it takes in a big repository, and how often a pull would now ask.

## What happened
- [[EXP-20261227-b85b7e]] first, with the installed Claude Code: which keys and texts run nothing, and from where skills are taken.
- **The rule**: every file of every `.claude` in the folder and every `.mcp.json`, by its content; exempt is a `.md` that is plainly a text. A kind `file` in what is shown, for what nobody knows, with its text.
- **Red first**: 17 of 19 cases of the new test said *Given* on dee5cbf3. The other two, arguments that change in the settings themselves and a plugin without a manifest, were asked about before and only not shown well.
- **Surprises**: a skill is taken from `node_modules`, from `.git` and through a link out of the repository; a lone carriage return ends a line of front matter; outside of a repository all directories up to the home count.
- **Found on the way**: hashing whatever lies in `.claude` went through the build output of a worktree that Claude Code had made there. Such a checkout is a folder of its own now, and there is an end to what is read.
- Asked by 3 of 840 commits in six repositories here, of which 19 touched a `.claude`.
- Decided without asking: a folder with the home in it can be trusted by nobody; what a machine writes for itself (`.log`, `.lock` and the like, not kept by git) is no news; of a folder below a link that leads out only the first level is looked at.
