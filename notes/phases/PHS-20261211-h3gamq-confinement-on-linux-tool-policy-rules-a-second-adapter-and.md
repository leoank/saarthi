---
id: PHS-20261211-h3gamq
type: phase
schema_version: 1
title: "Confinement on Linux, tool policy rules, a second adapter and Postgres: phase 3's unbuilt scope"
project: PRJ-0001
status: planned           # planned | active | done | abandoned
since: null               # the commit it started at: yajna phase start
until: null               # the commit it finished at: yajna phase done
created: 2026-12-11
author: agent:claude
tags: []
---

## Goal
What phase [[PHS-20261106-3702q3]] planned (`docs/architecture.md`, Phase 3) and did not build,
moved here when it closed with confinement on macOS and the tailnets (the owner, 2026-12-11).
None is started; each item is to be planned, with the experiments it rests on, when it is
taken up.

## Progress
One item per piece of work, ticked when it lands; add items as the plan grows and keep the
done ones. The project page's *Progress* lists this phase on one line.
- [ ] 1. Confinement on Linux: bubblewrap launch profiles through mxc, as seatbelt's on macOS
  (phase 3 item 1), so the Linux nodes (ghost001, curiosity, the lgsparks) run sandboxed
  sessions
- [ ] 2. Policy rules on PreToolUse: allow a tool call unasked by tool, machine and path,
  before it reaches a person (ADR-0011 left this for later; Cedar, ADR-0081, decides what
  clients may do, not which tool calls Claude may make)
- [ ] 3. A second adapter, terminal-level, for an agent without hooks: ADR-0010's trait
  extracted, with Claude Code as its structured implementation and the PTY wrapper as the
  terminal one, tracking such an agent's session from its terminal alone
- [ ] 4. Postgres for the hub: the sqlx driver and the migrations (`docs/architecture.md`,
  Storage)

## Notes
