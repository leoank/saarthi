---
id: AGS-20261214-rj9ks7
type: agent_session
schema_version: 1
title: Update yajna to 0.53.2 and its skill; move the three loose todos into a new phase, Morphing sessions, and build them
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-14T22:21+00:00
finished: 2026-12-14T23:59+00:00
created_entities: [PHS-20261214-rk9bm8, EXP-20261214-rkr4j5, EXP-20261214-rkr5d2, EXP-20261214-rkr6pb, RUN-20261214-rm1th3, RUN-20261214-rm2jf8, RUN-20261214-rm2tp5, REV-20261214-rk05ah, REV-20261214-rkgzms]
edited_entities: [PRJ-0001]
outcome: done             # done | failed | aborted | pending
created: 2026-12-14
author: agent:claude
---

## Task
The owner asked (2026-12-14): update yajna to the latest and rewrite the repo's yajna skill
with it, and note it; then move the three open loose todos in `notes/tasks.md` (switching
Claude accounts on the fly, forking a session onto another machine, tagging sessions for
per-project statistics) into a new phase, *Morphing sessions*, and build all three, each
after the experiments that settle its design.

## What happened
- yajna from b37b3c9 (0.4x, 2026-11-24) to 48d053c (0.53.2, 2026-12-14): the flake input,
  the node's `yajna-serve` pin in `crates/node/Cargo.toml` with its Cargo.lock entry and
  the vendor hash in `flake.nix`, kept in step as ADR-0067 asks. The node builds and its
  changes-view test passes against the new `yajna-serve`; `yajna skill` rewrote
  `.claude/skills/yajna/SKILL.md`, which now says phases are sets of commits (ADR-0047 in
  yajna), started before their work, claimed commit by commit, closed when ticked, and
  pre-reviewed by another agent.
- The three loose todos became phase [[PHS-20261214-rk9bm8]], *Morphing sessions*, started
  at 76f27e2, and `notes/tasks.md` points to it.
- Experiments first, each with a RUN and a script, concluded as drafts:
  [[EXP-20261214-rkr4j5]] (an account switch: the conversation goes on, one cache write,
  the transcript names no account), [[EXP-20261214-rkr5d2]] (a moved session needs its
  directory rewritten and its memory copied; the system prompt is rendered afresh), and
  [[EXP-20261214-rkr6pb]] (count usage per message id; time is the sum of turns; the
  account from the hub). Two false starts on the fork run: rogue's own Claude login had
  expired, and `SAARTHI_RUN` set in this wrapped session made `saarthi run` exec claude
  bare; the run went through `saarthi run` under `mrclmb` with the variable cleared.
- Item 1, 7807c51 (ADR-0086): `SwitchAccount`; the node's relay reads the token's name per
  request; `session_accounts` on the hub.
- Item 2, 28ccbab (ADR-0087): `Fork` with `ReadMemory` and a five-minute transcript grant for
  the target node; paths rewritten as whole paths.
- Item 3, 9fad5fe (ADR-0088): `SetLabels`, label rules, `usage_messages` and
  `session_prompts` by triggers with a backfill, `Stats`. Decided without asking: labels are
  the tags rather than a second system; rules are an admin's; `project` is the default
  grouping; an answer copied into a fork counts once, under the session stored first.
- Not checked here, for the owner: a fork from rogue to a Linux machine on the real fleet,
  the app's new screens on the phone, and the migration on the real hub's database (which
  this user cannot read on ghost001).

