---
id: PRJ-0001
origin: manthan/PRJ-0002
type: project
schema_version: 1
title: saarthi - Guiding agents to victory
status: active            # active | paused | concluded | archived
code: .
created: 2026-10-16
author: ank
tags: []
review: approved
approval: {by: ank, on: 2026-12-24, in: REV-20261214-rkgzms}
---

## Introduction
There are a lot of existing ways to drive agents remotely.
We do not want to reinvent that, what we are looking for is a highly custom and integrated command and control center.
This should involve writing a server that is aware of all the running agentic session. It should be able to intercept and intervene.
The server should maintain records of all the runs and node health metrics.
We also need small wrappers for claude, antigravity cli, pi and other agent harness to implement the server features.
There should be multiple clients like: android, iOS, web and custom integrations into another app.

## Progress
The phases of the project's `docs/architecture.md`, one `PHS` page each with its own
checklist; phase 1's steps follow `docs/HANDOFF.md` section 4. Each ticked item says what
landed and links the pages with the detail.
- [x] [[PHS-20261106-3701mw]] Phase 0: spikes
- [x] [[PHS-20261106-3701r1]] Phase 1: watch and intervene
- [x] [[PHS-20261106-3701nh]] Phase 1.5: fit for daily use
- [x] [[PHS-20261106-3702ke]] Phase 2: launch and own sessions
- [x] [[PHS-20261106-3702q3]] Phase 3: confinement and many networks
- [ ] [[PHS-20261106-37024q]] Phase 4: autonomous starts and more clients
- [ ] [[PHS-20261114-rbv2fs]] Notebooks, a terminal and voice: yajna through a service relay, a node terminal, push to talk
- [x] [[PHS-20261117-f22kxe]] The app at a glance: lessons from ovis's design and UX
- [x] [[PHS-20261118-kbka9b]] Workspaces and the blue flame: the app as a home for agents, notebooks, terminals and nitya
- [ ] [[PHS-20261126-f3e51h]] Apps on the hub: Cedar RBAC, who launched a session, the node as a library and an admin UI
- [x] [[PHS-20261209-gmam6v]] The terminal at parity: saarthi tui with every machine's sessions, history, machines and accounts, sharing the app's logic through the core
- [ ] [[PHS-20261211-h3gamq]] Confinement on Linux, tool policy rules, a second adapter and Postgres: phase 3's unbuilt scope
- [ ] [[PHS-20261214-rk9bm8]] Morphing sessions: switching accounts on the fly, forking onto another machine, and tags with per-project statistics
- [ ] [[PHS-20261224-fy1g33]] The cleanup: ground truth, events v2, control v2, identity, harnesses, confinement, the design system and releases

## Open questions
- Idle sessions were reported as missing from the app until the owner typed in them
  (2026-10-25). By the time it was looked at they were listed; the daemon scans the
  registry every 2 s, so the cause is unknown. Noted only; reopen if it comes back, with
  the exact observation (session start time against the node's, the hub's session row).
- Should a finished turn push only for sessions touched from the phone (prompted,
  interrupted, or under the wrapper)? Decided after a while of use (ADR-0029).
- Claude Code 2.1.302 skips HTTP hooks for SessionStart ("HTTP hooks are not supported for
  SessionStart" in its debug log), so the daemon first hears of a session from its registry
  entry or its first other hook. Does anything in the daemon depend on SessionStart arriving?
- Remaining after phase 0: see the end of `docs/architecture.md`.
- The machine's socket of the cleanup plan (`docs/cleanup-plan.md`, 5.3) lets any process of
  the node's user act as the owner at the hub, admin calls included, and an unconfined
  session allow its own held request. Accepted for now (the owner, 2026-12-24); to be thought
  through properly: whether admin calls belong on the socket, whether a caller can be told
  apart by its process, and what the machine's client may do by default.
- Rebrand to **saarthi**, "Guiding agents to victory" (the owner, 2026-11-06): done in
  this repo on 2026-11-11 (ADR-0040, [[AGS-20261111-ffkhjn]]): binaries, crates, protocol,
  app id and label, default paths, living docs, the notebook's namespace, and the code moved
  to `github:leoank/saarthi`. Left to the owner: the neusis modules and their option names,
  the flake input there, and the links to this project in `manthan`. Since then the modules
  live here (ADR-0041, [[AGS-20261111-htctc0]]) and manthan links by `saarthi`; neusis is
  to be rewritten on them.

## Design
The architecture is `docs/architecture.md`
and its decision records are in `docs/decisions/` beside it. What a reader must know before
touching the code:
- A daemon per machine observes every Claude Code session through hooks, the transcript
  and Claude Code's session registry, and holds one gRPC stream to the hub; clients talk
  only to the hub, through a separate control service.
- Permission dialogs are held in the PermissionRequest hook and released by a client's
  decision, a keystroke at a wrapped terminal, or a timeout; prompts go over Claude Code's
  messaging socket; interrupt and kill need the `saarthi run` wrapper.
- The hub's SQLite record stores each event once, by node and seq and by transcript line
  id, so restarts on either side neither lose nor duplicate anything.

## Lessons
- The published `libtailscale-sys` crate runs `go build` and downloads modules, which the
  Nix sandbox forbids; a hand-written sys crate replaces it ([[EXP-20261016-rq1406]]).
- An idle timer to decide when a held dialog goes back to the terminal is not needed: a
  keystroke there is queued until the hook returns, so the wrapper releases on the
  keystroke itself ([[EXP-20261016-rq1401]], [[EXP-20261016-rq1403]]).
- An MCP `--permission-prompt-tool` for headless sessions is not needed: PermissionRequest
  fires in `-p` mode ([[EXP-20261016-rq1405]]).
- Terminal output cannot be parsed for state: the TUI positions text with cursor moves
  ([[EXP-20261016-rq1403]]). Nor can the workspace trust dialog be driven through the PTY; sessions
  start in trusted directories ([[EXP-20261016-rq1401]]).
- Hooks passed with `--settings` never see SessionStart; the daemon's hooks belong in the
  settings file ([[EXP-20261016-rq1401]]).
- A Claude credential must never be copied into a second store: the first refresh revokes
  the other copy, the owner's own login included ([[EXP-20261016-rq1408]]). A
  `claude setup-token` token does not refresh, so it can be shared; sessions run under
  named ones the hub holds instead of leased slots (ADR-0039).
- `touch` inside Claude Code's working directory needs no approval, so it cannot test
  permission handling; use a path outside it ([[EXP-20261019-cqpw0d]]).
- The node's hook block went into the owner's `~/.claude/settings.json` on 2026-10-25
  (`rc2s2 node hooks` merged over the existing keys); it is the manual step the node module
  leaves out, and the hub on ghost001 holds no requests without it ([[AGS-20261025-0t3kjw]]).
- The usage endpoint (`api/oauth/usage`) rate-limits its callers: after about 30 calls in
  30 minutes it answered 429 to every call for half an hour; poll it every few minutes at
  most and back off on a 429 ([[RUN-20261025-c5xjbh]]).

## Experiments
