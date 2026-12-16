---
id: PHS-20261214-rk9bm8
type: phase
schema_version: 1
title: "Morphing sessions: switching accounts on the fly, forking onto another machine, and tags with per-project statistics"
project: PRJ-0001
status: active           # planned | active | done | abandoned
since: 76f27e253676fe3d8fa8407a5d069a5c103dc907
until: null
commits: [9f4335efba2677b8d45af235e45344c25338496e, 7807c51428d350b5f98d327c257f433de291366d, 28ccbab8222accdd69f7134f4421dc134d637312, 9fad5fe3e3e0ea3e77b108097286f45f7f2a013e, c6a57337bca6dabbf9a1c1b4c68a6602d883c23f]
created: 2026-12-14
author: agent:claude
tags: []
---

## Goal
A session stops being bound to the account, the machine and the bookkeeping it started
with. The owner's three loose todos of 2026-12-14, moved here from `notes/tasks.md`: move a
running session to another Claude account, fork a session onto another machine with its
paths and memory carried over, and tag sessions so the hub can say what a project cost and
how its agents worked. Each item rests on an experiment run first, with its pros and cons
weighed before the design is fixed.

## Progress
One item per piece of work, ticked when it lands; add items as the plan grows and keep the
done ones. The project page's *Progress* lists this phase on one line.
- [x] 1. Switch a session's Claude account on the fly: its API requests already go through
  the hub's relay under a token name (ADR-0051), so the name can change between requests
  without restarting claude; the experiment first, with the pros and cons (the prompt cache
  per account, what Claude Code itself holds of the account, usage attribution). Built in
  7807c51 on [[EXP-20261214-rkr4j5]]: ADR-0086, `SwitchAccount` with the hub's
  `session_accounts`, from `ctl switch-account`, the TUI's Ctrl-T and the app's *About this
  session*
- [x] 2. Fork a session onto another machine: a new session on the target node, in a
  directory there, from the hub's copy of the transcript (ADR-0066), with the paths in it
  and the project's Claude memory carried across; the owner then tells the model what
  changed. The experiments first, to settle which paths must change and what Claude Code
  replays on a resume (its recorded system prompt). Built in 28ccbab on
  [[EXP-20261214-rkr5d2]]: ADR-0087, `Fork` with `ReadMemory`, from `ctl fork`, the TUI's `F`
  and Ctrl-F and the app's *Fork to…*; checked end to end between two nodes on loopback, not
  yet between rogue and a Linux machine, which needs the fleet on this version
- [x] 3. Tags on sessions, a general infrastructure, and per-project statistics from them:
  tokens by project, split by Claude account and model; time spent in sessions; turn
  lengths (how long the agent worked on its own, with how many tokens, which agent, at what
  settings), and other statistics worth having. The experiments first, on what the hub's
  record holds and what it needs. Built in 9fad5fe on [[EXP-20261214-rkr6pb]]: ADR-0088,
  labels as the tags (`SetLabels`, directory rules), `usage_messages` and `session_prompts`
  kept by triggers and backfilled, `Stats` by project, account, model, machine, folder or
  launcher, from `ctl label`/`label-rule`/`stats`, the TUI's Stats tab and the app's
  *Statistics*
- [ ] 4. Verified by the owner, once the fleet runs this version: an account switch in a
  running session; a fork from rogue to a Linux machine; the app's Statistics, Fork to…
  and account and label rows on the phone; `ctl stats` on the real hub after its migration
- [ ] 5. A preview pane on the TUI's Agents tab: what is known of the session under the
  cursor (the owner's notes of 2026-12-16)
- [ ] 6. The TUI's shortcuts list complete for every screen, scrolling, and hiding nothing;
  no F1 or similar keys: `?` everywhere, in an open session when its box is empty (the
  owner's choice, 2026-12-16)
- [ ] 7. A session's draft prompt kept on the hub, one per session, shared live by the app
  and every TUI, last write winning (the owner's choice, 2026-12-16); in the TUI, the
  prompt edited in `$EDITOR`
- [ ] 8. Background shells shown whole and usefully, in the app and the TUI: their
  commands no longer cut off, and the view rethought to say more
- [ ] 9. The TUI's History tab quick when filtered by machine, and filtered as the Agents
  tab is
## Notes
- 2026-12-14: closed with only build items ticked, then opened again on the pre-review
  (REV-20261214-rkgzms T6): what only the owner can check is item 4. The migration was
  checked on rogue's own transcripts ([[RUN-20261214-tb96qm]]); the fork between two nodes on
  loopback only. The pre-review's fixes are c6a5733.
