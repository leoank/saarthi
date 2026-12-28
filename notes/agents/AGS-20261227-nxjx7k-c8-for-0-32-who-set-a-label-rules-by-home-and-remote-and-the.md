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
created_entities: [EXP-20261227-nxk3yk, RUN-20261227-nyng7s, ART-20261227-r6rfc6]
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
- The owner saw the drawing on 2026-12-27: "go with your picks for the projects page". So a page for each project; what is of none
  always in view; a session that counts for two quotas said at both; परियोजना.
- An independent review of the first ten commits had seven findings and three smaller ones. All were right, and are mended with a
  test each. The worst: a folder on a dead mount froze every report of a node, and three ways out of a quota (a session filled with
  sixteen labels, an admin's rule for a member that counted as the member's own, a word of the node said twice). It also held that a
  `.git/config` written by hand does lead out of a project's quota, against what ADR-0117 said; that cannot be held from the hub,
  and the ADR and the guide say it now: a quota on the person is the wall.
- The page was tried in a real browser at a hub of its own, signed in by passkeys as an admin and as a member, with projects called
  `<img src=x onerror=…>`, `../..`, `__proto__`, three spaces and a name that turns its letters round.
- The way back was tried with the released 0.31.0 on one record: the line of the guide is enough, and forward again nothing is
  taken out.
- The reviewer went round the mendings and found four more, mended in a commit of their own before main: a fork of a session whose
  label is from before 0.32 lost it for the quotas, as its rows alone were copied; a label between a node's two steps; eight folders
  that never answer took every place; and honest names in Devanagari were refused.
- Surprise: a test of the command line read a line of a log that was half written, on a machine under load. It waits for the line's
  end now.
- The reviewer's last look found six more. A fork's child was given the agent's mark `mcp` that the fork had taken off: a test of
  `control_v2` said so, and nobody had run it, as only `--lib` and `--test admin` were run before that commit. The worst: what a
  node calls its session was any text, and the page, the app, `ls` and the TUI give an id to paste in a terminal. An id is one word
  now, at the hub and in what people are shown; the node starts and resumes by UUIDs alone, before this too. The released 0.31.0 was tried and is open to it.
- Surprise: with an id held to one word, an answer of a node that names no session was refused, and every start with it. The whole
  of the hub's suites said so, before the commit this time.
