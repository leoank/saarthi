---
id: PHS-20261214-rk9bm8
type: phase
schema_version: 1
title: "Morphing sessions: switching accounts on the fly, forking onto another machine, and tags with per-project statistics"
project: PRJ-0001
status: active           # planned | active | done | abandoned
since: 76f27e253676fe3d8fa8407a5d069a5c103dc907
until: null
commits: [9f4335efba2677b8d45af235e45344c25338496e, 7807c51428d350b5f98d327c257f433de291366d, 28ccbab8222accdd69f7134f4421dc134d637312, 9fad5fe3e3e0ea3e77b108097286f45f7f2a013e, c6a57337bca6dabbf9a1c1b4c68a6602d883c23f, 48dc5c8e124a65e431061f6d4dd95feba0733f83, 9d6496ad3b81f230f83b1ed0bc779be4f5333965, 3565b3449b68812990cf3371713d414d57a3f653, cf3e15c185e8d03bfc8c61273452b63d77002069, 4c46d21040e5b7911e0ad460e05ff3a2ee332da0, 2016a9e7b7605ff3c1b4b1c79f334d62ebb4f669, 15a76f1ceb6d229ea49b850317f483ba8a7485f5, 8d2a828d4c7ac149389682b03af661a747434b96, 392970ba25a39e2ce8c9b19dfcfb539141bac9b1, 651065adb0c39b0b444545156e5737e941d3aed6, 64d8a62ed5717baf965d20761b3806da42d2ff84, 58f51e333adfcd7d49bfdb5a565a0f38194bdd5e, dd45b29b8b538f66a944c3a064ce8057bb4fef55, 7a3fe6dfbac866db293687ae3a1cb264812da889, d1297eb6828b9be372bb004db3f21a367a44c637, 96b3495af5afe952c452666008e28bf850905297, bb62e424140fcaf7af9a8f9ca8c7289875ce4029, 8245f2a2a52798832d18f31ffcead2de3d088a2b, 4871f5ce56cd398f1cdec42271c2baad15490c16, a4fe09d2816847b154d971a3d48590474df9102a, 8a22cdc40ce4b4f4319331e97eab876d456ca40d, 4da3fd6faa26a96e5388a3f861b093dcb12ffc48, 1ceecce1964fb782e777e71834d12e2cc41781dc, c1165f662a99f2abdb2d2d5543404cd26b02bfe1, 721becce59f10869828ca53c1acb7a5a15e416ab, 329f498784125c5dc8213c682bfe8120ae7f2902, 5c4388019f7029e1ab1087c83556cdeed87b4dce]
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
  the app's background-shells sheet and a draft handed between the phone and the TUI;
  in the TUI, a copy (`y` in the preview) landing in the clipboard through the owner's
  terminal and tmux, and the live preview over a slow link; a question whose hold ended,
  answered from the TUI and from the phone for a session under saarthi run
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
- [x] 10. A background shell's output fetched off the TUI's event loop, the first time and
  each time it is followed, so a slow node never stops keys being read (the owner, 2026-12-16,
  after a hang seen once on a session in the yajna repo and not reproduced)
  Built in 651065a: one fetch at a time in a spawned task, answering through the loop's
  channel; an answer arriving after Esc opens nothing. Not reproduced live: fetches took
  0.4 s from an idle and a busy headless session, and opened at once from terminal ones.
- [x] 11. A long background-shell command folded to a line or two by default in the TUI's
  shells sheet and output view, with a key to show it whole; the command no longer shown
  twice when Claude gave no description
  Built in 64d8a62: two lines in the sheet, one over the output, `e` shows it whole.
- [x] 12. The Agents tab's preview pane shows the end of the session's conversation, live
  as it streams, with what waits on the person on top; Tab moves focus between the list and
  the preview, which then scrolls
  Built in dd45b29: a second core session follows the one under the cursor once it rests
  200 ms, drawn as the open session draws it; Tab focus (1-5 still change tabs).
- [x] 13. Copying from the TUI without the mouse: `y` copies what is in view (the previewed
  conversation, a shell's output, the row under the cursor) to the clipboard by OSC 52, and
  `V` starts a line selection that ↑↓ extend and `y` copies
  Built in 7a3fe6d: in an open session Ctrl-Y and Ctrl-V, since letters go into the box;
  the escape's bytes are tested, the clipboard itself not reached from a detached tmux.
- [x] 14. Filters that scale on the Agents and History tabs: a value picked from a list
  narrowed by typing, not stepped through with ←→, for fields whose values are many or
  unknown in number
  Built in 58f51e3: Enter on a field lists its values, typing narrows them; a repository
  or `key=value` label nothing loaded has can be set as typed.
- [x] 15. The Agents tab's session cards visible whole beside the preview, and the
  preview's details as item 5 had them, above the conversation (the owner, 2026-12-16)
  Built in 96b3495: the cards were laid out at the full width before the preview's split.
- [x] 16. Tab changes tabs again; → or `l` moves into the preview and the shells sheet's
  detail pane, ← `h` Esc back (the owner's choice, 2026-12-16); the sheet's detail scrolls,
  copies its command and selects from it; the open session's hint names Ctrl-Y and Ctrl-V
  Built in 96b3495.
- [x] 17. A session moved to another account from the Agents list, not only from inside it
  Built in 96b3495: `t`, the same picker as Ctrl-T.
- [x] 18. A reload shown while it runs (`r`)
  Built in 96b3495: fetched in the background, a spinner on the status line, "reloaded".
- [x] 19. The app's home screen names the account each session runs under
  Built in bb62e42; not yet seen on the phone.
- [x] 20. A node's reconnect resends only what the hub lacks: after a 3 s restart rogue's
  node resent 55,117 messages (130,556 after another), which makes every reconnect slow
  (the owner, 2026-12-16, from another agent's reading of rogue's logs)
  Built in 4871f5c (ADR-0090) after [[EXP-20261216-jbnhg2]]: the node remembers how far the
  hub acked each transcript and resends only past it. The slow path to ghost001 (~120 KB/s)
  is not explained yet.
- [x] 21. A session's usage split by the account that served it, in its details (app and
  TUI) and in `ctl stats` filtered to one session
  Built in 8a22cdc: `StatsRequest.session_id`, `ctl stats --session`, the preview's `used`
  line, the About sheet's rows; still charged by switch times until item 22.
- [x] 22. Usage charged to the account that served each request, from the node's API proxy,
  not by when the switch was recorded: an experiment first, on whether the proxy can read
  each streamed response's message id and usage
  The experiment ran ([[EXP-20261216-jz81e0]], draft positive): it can, from the hub's relay
  rather than the node's proxy, if it decompresses a copy (answers come gzip-compressed).
  Building it waits for the owner.
  A second run ([[RUN-20261216-sc6nqa]]) found the answer's `request-id` header is the
  transcript's `requestId`, so no body is read. Built in 5c43880 (ADR-0092): the
  relay's `answer_accounts`, `usage_messages.request_id`, statistics looking it up.
- [x] 23. An account switch survives a restart of the node: wrappers from before ADR-0086 say
  their first account again (the owner saw sessions go back after the 16:44 update)
  Built in a4fe09d: the node keeps each wrapped session's switch in its state directory.
- [ ] 24. An open session lands on its last row: one opened with a tall row above its end
  showed that row and left the end below the window (the owner's AskUserQuestion, 2026-12-16)
  Not reproduced: two sessions with a question open landed on their last row when opened
  again; no path in the code turns following off without a key. Left open to watch.
- [x] 25. AskUserQuestion, TodoWrite and Agent calls drawn as Claude Code draws them: every
  question with its options and the answer; the task list as checkboxes; a subagent's task
  and its report, folded (the owner's choice, 2026-12-16)
  Built in 4da3fd6 and 1ceecce: the row keeps the questions as JSON (ITEMS_VERSION 4).
- [x] 26. A question still open in the transcript (an AskUserQuestion with no result) shown in
  the box with its options, whether or not the hub holds its hook; answered through the hub
  while held, else the box says it is the terminal's until item 27
  Built in 1ceecce: `ConversationView::open_question`, the TUI's box and the app's card.
- [x] 27. A question whose hold has ended answered from the TUI and the app by typing into
  Claude Code's dialog through the wrapper, for sessions under `saarthi run` only (the
  owner, 2026-12-16): an experiment first on how the dialog takes keys
  Built in 1ceecce (ADR-0091) after [[EXP-20261216-qbhtsh]]: `AnswerQuestion`, the node's
  `dialog` module typing through the wrapper. Not yet tried end to end on the fleet.
- [x] 28. The TUI's shells sheet shows what the shell under the cursor wrote in its detail
  pane, followed while it runs, not only after Enter (the owner, 2026-12-16)
  Built in 721becc: fetched as the cursor reaches a shell, again every 3 s while it runs.
- [x] 29. The TUI's model picker in a session sets the thinking effort too, not only the model
  Built in c1165f6: ←→ for the effort; the node already took one.
- [x] 30. The working line, in the TUI and the app, says how long the turn has run and how many
  tokens it has used since it began; the app's no longer starts over on a scroll
  Built in 329f498: the core's `working()`, from the prompt's time and the output count then.
## Notes
- 2026-12-14: closed with only build items ticked, then opened again on the pre-review
  (REV-20261214-rkgzms T6): what only the owner can check is item 4. The migration was
  checked on rogue's own transcripts ([[RUN-20261214-tb96qm]]); the fork between two nodes on
  loopback only. The pre-review's fixes are c6a5733.
