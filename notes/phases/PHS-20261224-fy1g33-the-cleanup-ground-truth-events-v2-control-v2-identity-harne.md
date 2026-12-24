---
id: PHS-20261224-fy1g33
type: phase
schema_version: 1
title: "The cleanup: ground truth, events v2, control v2, identity, harnesses, confinement, the design system and releases"
project: PRJ-0001
status: active
since: ee5c77c04973fdc823a27b0510dc87467f52011a
until: null               # the commit it finished at: yajna phase done
commits: [1d8a27ec8fc6267a19f662da455984d8ca849643, ded0abcf22752811376f0f837bc15f57658909ff, 7faa5b0cfc8d6776a8a7e7e7d5ca4e29ae86c25e, 8b3eada68024cf9b68beab060df9c73a4fdb290f, 5b064f4bfb9b422659a7ad1664d173b584d32d47, cc6634faa2cb8ed4d5106bd7b0e37fcdad686f9d, dd8c582ef2ec4c612740575030c81e3e99b2b9e4, fb5017f60d5422790802725130e1c6b931d238e7, ba4b11a2e911abbc8965302f4367fb98f2db28cc, d5d485e504059d8c7ae0deed60fc7d1b5af265c8, 9e1ab73c3bcb590352bde90495d143f07592cdb5, 2deff944006e6ae340f45c1f390cc020fa0bcd8e, e9116d236109eaf8f146bce6eeb56256e77cb1d3, 8a7d8d448018ede3459c770c16d757484b1dec96, e4c71834b52d61bd67bdbbdf011b07f0700d496f, a0108652b51405d8cd29ebdaceddf849d7dc234c]
created: 2026-12-24
author: agent:claude
tags: []
---

## Goal
`docs/cleanup-plan.md` built: one harness seam with neutral events, one control API with an SDK, a
CLI and MCP over it, one identity model, confinement on macOS and Linux with closed egress, one
design system, and releases from a tag. The owner asked for one phase page over the whole plan
(2026-12-24) in place of the page per phase its section 0.1 proposed; each section below is one
phase of the plan, its items numbered as there (A1 is phase A item 1), and its *done when* is the
plan's.

## Progress

### A: ground truth
- [x] A1. Defects 1, 2, 7, 8, 10, 11 and 14 of the plan's 1.4, each with its test
  Built in 1d8a27e, ded0abc, 7faa5b0, 8b3eada, 5b064f4 and cc6634f, each but 11 with a test seen
  to fail first. The hub counts as away after 10 s without a link, so a request held through a
  short drop stays answerable on the phone. The owner still looks at a quote on the phone (11).
- [x] A2. The deletions of 1.5 that need no decision
  Built in d5d485e, 9e1ab73 and 2deff94. The app policies wait for D4, the unused proto fields
  and UniFFI exports for B and C.
- [x] A3. `changes` leaves saarthi, with its ADR (supersedes 0067) and the note to yajna
  Built in dd8c582 with ADR-0095: the app shows Changes where a node lists a service of that
  name; the note to yajna is docs/handoffs/yajna-changes.md.
- [x] A4. The version from one place: `xtask bump`, with a flake check
  Built in e9116d2.
- [ ] A5. CI on every push, `fmt` and `clippy` in the check, waits on events in place of fixed sleeps
- [x] A6. `.envrc`, `.gitignore`, the generated proto code committed, every crate `publish = false`
  Built in 8a7d8d4: a test writes the generated code again and fails where it differs.
  saarthi-client builds with no protoc.
- [ ] A7. EXP-A1, the shared tailnet crate; defect 12; its ADR and the note to sandhi
- [ ] A8. The record: `docs/architecture.md` rewritten, the guide, the ADR index, the experiment ids in comments, the list for the owner
- [x] A9. EXP-A2, the fork on real machines; defects 15, 16 and 17; its ADR
  [[EXP-20261224-g67txn]] and ADR-0096, built in e4c7183; its output resumed with the real
  claude on ghost001 and back ([[RUN-20261224-gqg1ce]]). Beyond the three defects, claude's
  recorded system prompt is left out when the place changes.

### B: events v2 and the harness seam
- [ ] B1. EXP-B1, the migration reproduces the record
- [ ] B2. EXP-B2, the trait fits Claude Code
- [ ] B3. EXP-B3, where a turn ends
- [ ] B4. EXP-B4, what a fork costs and what inheriting must survive
- [ ] B5. ADRs: the harness seam, events v2, one restore and a fork that inherits
- [ ] B6. `crates/harness` with `claude/`
- [ ] B7. The node on it: `SessionControl`, typed decisions, the spawner split
- [ ] B8. `saarthi.event.v2` and `saarthi.node.v2`, the session id, caps and the turn invariant (defects 5, 13)
- [ ] B9. The hub's ingest: `events` and `records`, `reindex`, `migrate-v1`, retention, `Hub::build` (defects 9, 18)
- [ ] B10. One restore, lineage, forks that inherit, the guards and the notice
- [ ] B11. The clients on facts

### C: control v2, the SDK, the CLI, MCP
- [ ] C1. ADR: control v2
- [ ] C2. `saarthi.control.v2`, the hub's service by concern, one `accounts` table
- [ ] C3. `saarthi-client`, with tests and examples
- [ ] C4. The core's `HubState`, formatters, vocabulary, `lib.rs` split
- [ ] C5. The CLI's verbs, `--json`, exit codes, `saarthi mcp`
- [ ] C6. File splits with no behaviour change
- [ ] C7. The app on v2 through the core
- [ ] C8. Projects on the admin page, where labels came from, rules; its ADR

### D: identity
- [ ] D1. ADRs: invites and the local socket; apps and sessions as principals
- [ ] D2. Invites, `Redeem`, `saarthi invite` and `join`, the admin page's buttons, the phone's QR
- [ ] D3. The node's local socket, `LocalControl` and the router; the socket denied to sandboxes
- [ ] D4. `App` and `Session` principals, grants, `sa_` credentials, `can`
- [ ] D5. Sessions' own sockets and `SAARTHI_SOCKET`
- [ ] D6. The embedded node on an app credential; `machine.rs`; a cleared environment (defect 6)
- [ ] D7. Multi-person, and the owner's name
- [ ] D8. Modules and guide

### E: Pi, then ACP
- [ ] E1. EXP-E1, Pi end to end
- [ ] E2. EXP-E2, accounts for other providers
- [ ] E3. ADR: accounts by provider
- [ ] E4. Providers on the accounts table, the relay and `ListModels` per provider
- [ ] E5. `harness/pi`
- [ ] E6. EXP-E3, ACP against two real agents
- [ ] E7. `harness/acp`
- [ ] E8. A harness picker on *New session*

### F: confinement
- [ ] F1. EXP-F1, the holder socket and a hook's environment
- [ ] F2. EXP-F2, the Linux backend
- [ ] F3. EXP-F3, closed egress on Linux
- [ ] F4. EXP-F4, closed egress on macOS
- [ ] F5. EXP-F5, a config directory per session
- [ ] F6. ADR: confinement as three properties
- [ ] F7. `containment/`: the trait, `host`, `seatbelt`, `bubblewrap`, the socket registry (defects 3, 4)
- [ ] F8. `egress/`: rules, the proxy, refusals as notices, `saarthi why`
- [ ] F9. Modules, the threat model in the guide, profiles for the Linux nodes in neusis (edits only)

### G: the design system
- [ ] G1. ADR and the token source with its generator
- [ ] G2. The one accent
- [ ] G3. The gallery: three bases on real screens
- [ ] G4. The interview, the owner's
- [ ] G5. Components in `:ui`; `Session.kt` split
- [ ] G6. The Material-generation screens restyled
- [ ] G7. The TUI's theme
- [ ] G8. The admin page and the guide on `tokens.css`
- [ ] G9. Motion and touch
- [ ] G10. Identity: one mark
- [ ] G11. A sweep over what D, E and F added

### H: release
- [ ] H1. EXP-H1, portable Linux binaries
- [ ] H2. `release.yml` on a tag
- [ ] H3. The APK's release build and signing; the key is the owner's to make
- [ ] H4. macOS binaries
- [ ] H5. `THIRD-PARTY-NOTICES`
- [ ] H6. The hub's `admin` behind a feature
- [ ] H7. The guide's *Install* page
- [ ] H8. `buf breaking` in CI
- [ ] H9. ADR: releases (before H2)

### The cut-over (plan section 13)
- [ ] X1. The live hub's database, on a copy, through every migration of B to D
- [ ] X2. A rehearsal with one scratch node
- [ ] X3. Verified by the owner, for phase A: a quote's bar on the phone, and a fork between rogue and ghost001 with the deployed build
- [ ] X4. Verified by the owner: the release deployed, machines joined, the phone paired, a day of use

## Notes
- Built by an orchestrating session ([[AGS-20261224-fy1fj1]]) that hands items to at most two
  agents at a time (the owner, 2026-12-24).
