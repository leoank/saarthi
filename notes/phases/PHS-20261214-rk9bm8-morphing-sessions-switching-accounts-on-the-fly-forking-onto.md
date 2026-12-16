---
id: PHS-20261214-rk9bm8
type: phase
schema_version: 1
title: "Morphing sessions: switching accounts on the fly, forking onto another machine, and tags with per-project statistics"
project: PRJ-0001
status: active           # planned | active | done | abandoned
since: 76f27e253676fe3d8fa8407a5d069a5c103dc907
until: null
commits: [9f4335efba2677b8d45af235e45344c25338496e, 7807c51428d350b5f98d327c257f433de291366d, 28ccbab8222accdd69f7134f4421dc134d637312, 9fad5fe3e3e0ea3e77b108097286f45f7f2a013e, c6a57337bca6dabbf9a1c1b4c68a6602d883c23f, 48dc5c8e124a65e431061f6d4dd95feba0733f83, 9d6496ad3b81f230f83b1ed0bc779be4f5333965, 3565b3449b68812990cf3371713d414d57a3f653, cf3e15c185e8d03bfc8c61273452b63d77002069, 4c46d21040e5b7911e0ad460e05ff3a2ee332da0, 2016a9e7b7605ff3c1b4b1c79f334d62ebb4f669, 15a76f1ceb6d229ea49b850317f483ba8a7485f5, 8d2a828d4c7ac149389682b03af661a747434b96]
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
  and account and label rows on the phone; `ctl stats` on the real hub after its migration;
  the app's background-shells sheet and a draft handed between the phone and the TUI
- [x] 5. A preview pane on the TUI's Agents tab: what is known of the session under the
  cursor (the owner's notes of 2026-12-16)
  Built in 3565b34 and cf3e15c: beside the list or under it, `v` hides it.
- [x] 6. The TUI's shortcuts list complete for every screen, scrolling, and hiding nothing;
  no F1 or similar keys: `?` everywhere, in an open session when its box is empty (the
  owner's choice, 2026-12-16)
  Built in 4c46d21: one scrolling list, the screen's section first; F1 gone.
- [x] 7. A session's draft prompt kept on the hub, one per session, shared live by the app
  and every TUI, last write winning (the owner's choice, 2026-12-16); in the TUI, the
  prompt edited in `$EDITOR`
  Built in 15a76f1 (ADR-0089): `drafts` on the hub, `Update.draft`, Ctrl-E.
- [x] 8. Background shells shown whole and usefully, in the app and the TUI: their
  commands no longer cut off, and the view rethought to say more
  Built in 2016a9e: running first, whole commands, status and duration, output
  followed every three seconds.
- [x] 9. The TUI's History tab quick when filtered by machine, and filtered as the Agents
  tab is
  Built in 48dc5c8 and 9d6496a: the History filter, and loads in the background (the
  jank was each load awaited in the event loop).
## Notes
- 2026-12-14: closed with only build items ticked, then opened again on the pre-review
  (REV-20261214-rkgzms T6): what only the owner can check is item 4. The migration was
  checked on rogue's own transcripts ([[RUN-20261214-tb96qm]]); the fork between two nodes on
  loopback only. The pre-review's fixes are c6a5733.
