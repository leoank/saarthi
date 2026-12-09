---
id: PHS-20261209-gmam6v
type: phase
schema_version: 1
title: "The terminal at parity: saarthi tui with every machine's sessions, history, machines and accounts, sharing the app's logic through the core"
project: PRJ-0001
status: planned
since: null               # the commit it started at: yajna phase start
until: null               # the commit it finished at: yajna phase done
created: 2026-12-09
author: agent:claude
tags: [tui, core, android]
---

## Goal
From a terminal on any machine (rogue first), the owner does what the app does with
sessions: reads a session running on another machine as a conversation, folded as the app
folds it, prompts and steers it, answers what it asks, finds an ended one by machine, day or
search and resumes it, and looks after the machines and the Claude accounts. `saarthi tui`
grows from the dashboard of ADR-0047 into that, the dashboard staying its home and a
session opening full screen from it. It uses only the control service's existing calls.

The app's logic is not written twice: what the app does in Kotlin that is not drawing (a
tool call paired with its result, turns and their folding, the open session's stream and
sent prompts, Markdown into blocks, the sessions filter, history by day, pending summaries)
moves into `saarthi_core`, which the app already calls through uniffi; the app switches to
it and the TUI calls it directly. Each piece moves in one item with the app switched over
and checked on the emulator, then the TUI uses it.

Done when, from rogue, `saarthi tui` opens a session running on ghost001, reads it folded as
the app shows it, prompts it, answers its permission request, finds yesterday's session on
curiosity by search and resumes it, switches keep-awake on a machine and sets an account's
default model; and the app, taking those pieces from the core, works as before.

Not in this phase (the owner's choice of 2026-12-09): terminals on machines, notebooks and
workspaces, voice and photos, attaching to a session's live terminal, more than one hub.

## Progress
One item per piece of work, ticked when it lands; add items as the plan grows and keep the
done ones. The project page's *Progress* lists this phase on one line.

### Design and experiments
- [x] 1. The cost of folding in the core: [[EXP-20261209-gmkec8]], the app's turns and folded rows from `saarthi_core` over uniffi against its Kotlin today, a pure function over the list and a stateful view asked for a range of rows, on 500 and 5 000 items, on the emulator. It decides whether the folding moves into the core and the shape of its API. Done: concluded positive (draft) on [[RUN-20261209-gqgmw3]], a view kept in the core costs about 1 ms per change at 5 000 items against the Kotlin's 3 to 8 ms, a function of the whole list about 150 ms; the folding moves into the core as a view asked for rows by range, and items 3 and 4 go together.
- [x] 2. An ADR: a terminal app with conversations, sharing the app's logic through the core, superseding ADR-0047 (a dashboard, not a terminal app): the owner's choices of 2026-12-09 (a conversation view rather than attaching to the session's terminal, the dashboard as home with a session screen, the Kotlin logic moved into the core), the core API from item 1, and what stays out. Done: ADR-0083 (proposed), ADR-0047 marked superseded.

### The app's logic in the core
Each item moves a piece into `saarthi_core` with its tests, switches the app to it (APK
built, checked on emulator-5590, `ITEMS_VERSION` raised if cached items change), and keeps
the app's behaviour.
- [x] 3. The conversation's shape: a tool call with its result, turns, a turn's folding (its last reply, turn line, notices and a compaction's summary kept in view), the prompt map, tool verbs and labels, plain text of a reply; in the shape item 1 chose. The app's `Session.kt` draws from it. Done: `crates/core/src/rows.rs`, a `ConversationView` with rows by range (key, item and result, a header's summary, a caption after a pause), the prompt map, search within the session and the row of an item, and the tools' verbs; the app's open session keeps its items in the view and the session screen fetches rows a page at a time; the Kotlin folding and the spike gone. Checked by unit tests and on the emulator's demo (folding, the header, captions, search opening a folded turn). The stream and the cache still pass the items through Kotlin until item 4.
- [x] 4. The open session: streaming from the last seq and reconnecting, the cached items and their stamp, prompts sent and their delivery, queued prompts and unqueue (`OpenSession`, `SessionCache` and `Sent` in `AgentsModel.kt`). The app keeps the cache's file; the core says what goes in it. Done: `crates/core/src/opened.rs`, an `OpenedSession` that streams into its view, gathers a first open until quiet, pages older lines, delivers sent prompts by their echo, keeps the usage and reads and writes the cache in the app's own format (so phones keep theirs); arrivals wait for `apply` on the drawing thread. The app's `OpenSession` wraps it, its Kotlin cache and stream bookkeeping gone. Checked by unit tests, an end-to-end case in `crates/core/tests/hub.rs` against a real hub and node (first open, echo, save, reopen streaming only what is new) and the emulator's demo; a live stream in the app on a device is left for the owner's next install.
- [x] 5. Markdown into blocks and inline spans (`blocks` and `inline` in `Markdown.kt`), drawn by Compose and by ratatui. Done: `crates/core/src/markdown.rs` (`markdown_blocks`, `markdown_spans`, the same rules, with `regex` from the lock), the app's `Markdown.kt` drawing from it; checked by unit tests and on the emulator's demo.
- [x] 6. The sessions filter and launcher labels (`SessionsFilter`, `launchedBy`, `launcherLabel` in `Filter.kt`), history grouped by day with its paging (`History.kt`), and pending requests' summaries and typed answers (`Pending.kt`, and the TUI's own `questions` and `summary`, which go). Done: `crates/core/src/lists.rs`, the filter as a uniffi record with its count, match, saved form and phrases, `launched_by`, `launcher_label`, `session_repo`, `history_days` (by the client's UTC offset, copies under what they continue), the history's paging, `questions_of`, `pending_line` and `typed_answer`; the app's `Filter.kt`, `History.kt`, `Pending.kt`, `Ui.kt` and `AgentsModel.kt` call them, the TUI's questions and request line are the core's. Checked by the core's tests, the TUI's, and the app on the emulator (no hub there: the filter bar and an empty history).

### The terminal
- [x] 7. The session screen: Enter on a session opens it full screen, Esc returns to the dashboard; the conversation from items 3 and 5 (turns folded and opened, a tool call with its result, diffs, a compaction folded, Markdown), live as events arrive; scrolling, jumping between prompts, opening a long result or diff whole. Done: `crates/node/src/tui/session.rs` draws the open session from the core's `OpenedSession` and its view (the node binary now links `saarthi_core`), wrapping text itself so the cursor's row stays in sight; Enter opens a session from the dashboard (`p` prompts there now), the screen follows the end until the person scrolls, pages older lines above the first row, folds and opens turns, shows a tool call, thinking or compaction whole, jumps between prompts, and shows prompts sent from here until echoed; cached in `~/.cache/saarthi/tui`. Checked by state and drawing tests, and against a real hub and node with the demo's transcript in tmux. The guide's TUI page rewritten.
- [x] 8. Acting in a session: a prompt box (several lines), queued prompts and unqueue, interrupt, end, the model, the session's pending request answered in place, and what the app shows about it (`SessionAbout`: directory, account, context and cost). Done: in the open session, `p` prompts (ctrl-j for a new line, shown as sent until echoed), `a`/`d` answer, allow or deny what of the session waits (shown in a bar under the conversation), `u`/`U` send the first queued prompt now or drop it, `m` switches the model, `i` and `x` as on the dashboard; the title line has the directory, account, model and effort, context and cost from the session's stream (no `SessionAbout` call needed). Checked by state and drawing tests.
- [x] 13. The session screen as Claude Code's terminal shows a conversation (the owner, 2026-12-09: messages were cut off in a small window): scrolling by lines, through a row taller than the window too; `❯` prompts on a band, `⏺` replies and tool calls with `⎿` and the first lines of the output, an edit's diff at once, `✻` thinking and turns; the prompt box always at the bottom, typed into directly, control keys for the rest; a request's *Do you want to proceed?* in the box. Checked by state and drawing tests and in tmux at 80×20 against a real hub and node.
- [x] 14. The TUI as an app (the owner, 2026-12-09): tabs along the top (Agents, History, Machines, Accounts), the agents home as the app's (what waits first, then working and ready sessions as cards with title, place, machine and last reply), Machines and Accounts from what the hub already says, placeholders for what is coming (history, the filter, health and keep-awake, account settings); Claude's questions shown whole (every option with its description, and the person's own answer, as Claude Code asks), in an open session's box and in the dashboard's box; the popup had cut off every option after the first. Checked by tests and in tmux, a question answered from the session's box reaching the held hook.
- [x] 15. The binaries by who uses them (the owner, 2026-12-09): `saarthi` (new `crates/cli`) for what a person types, `saarthi tui`, `saarthi ctl` and `saarthi run`; `saarthi-node` (`crates/node`) for the daemon, `saarthi-node serve`, `saarthi-node hooks` and `saarthi-node shells serve`, without the core or ratatui. One package `saarthi` ships both; the node module and its tests, the guide, the README, the architecture and ADR-0083 (still proposed, amended) say so; the old subcommands gone at once, neusis changed beside it for the owner to commit. Checked by the workspace's tests, the module checks, the package build and the docs build.
- [x] 16. The next prompt suggested, as Claude Code's own terminal suggests it after a turn (the owner, 2026-12-09): [[EXP-20261209-krtvaq]] first, where the suggestion is made and whether a node can read it or relay it; then the app and `saarthi tui` offer it in the prompt box, accepted with a key or a tap. The experiment ran (draft, positive): a spawned session gives it as a `prompt_suggestion` message with `--prompt-suggestions`, a terminal one in an empty-`agent_type` `SubagentStop` hook; it comes only with `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1` here. Done: `Session.prompt_suggestion` (migration 0023); spawned sessions started with the flag and the variable (the node's `--no-prompt-suggestions`, the module's `promptSuggestions`), their `prompt_suggestion` read from the stream; a terminal session's from a typeless subagent's `SubagentStop` whose transcript carries the suggestion's instruction; cleared at the next prompt; the TUI's dim suggestion in the empty box with Tab, the app's with *take*. `saarthi run` does not set the variable: the owner's call. Checked by a spawner test and a sessions test.
- [x] 17. A session's background shells in the clients, as Claude Code lists them (the owner, 2026-12-09): [[EXP-20261209-m72qv9]] first, what they are in the record and the protocol and what a node can list, read and stop; then the app and `saarthi tui` show them and manage what can be managed. The experiment ran (draft, positive): listed by the stream and the `Stop` hook, output in a file and by `get_task_output`, stopped by `stop_task` for a spawned session. Done: `Session.background_tasks` (migration 0024), kept by the node's `tasks` module from a spawned session's stream and every session's `Stop` hooks, the running ones and the latest ten ended; `TaskOutput` (the last 64 KB, by `get_task_output` or the output file the stream or transcript names) and `StopTask` (`stop_task`, or a prompt asking Claude to for a session not spawned), Cedar read and operate; `saarthi ctl bg`; the TUI's count under the box and Ctrl-B list, output and stop; the app's strip above the prompt bar and its sheet. Checked by the `tasks` tests, a spawner test and the TUI's state test; not yet run against a live terminal session.
- [x] 18. A session's permission mode in the clients, seen and switched as Shift+Tab does in Claude Code (the owner, 2026-12-09): [[EXP-20261209-m72qhj]] first, where the mode in force is known and how it changes for a headless and a terminal session; then the app and `saarthi tui` show it and switch it. The experiment ran (draft, positive): every hook names it, `set_permission_mode` switches a spawned session, Shift+Tab a terminal one; `auto` is a mode the spawn form lacks. Done: `Session.permission_mode` from hooks and a spawned session's `system` messages (migration 0022), `SetPermissionMode` from the clients through the hub (Cedar `SetPermissionMode`, an `operate` action) to the node: the SDK's `set_permission_mode` for a spawned session through a new `Spawner::ask` that waits for the answer, Shift+Tab typed by `saarthi run` (`ToWrapper::Keys`) for a wrapped one; `saarthi ctl mode`; the TUI's mode line under the box and Shift+Tab in an open session; the app's mode chip beside the model's with a menu. Checked by a spawner test (a switch, and bypass refused) and the cycle's unit test; the terminal path not run end to end.
- [x] 9. History, search and resume: ended sessions by machine and day, search across them, an ended session read in the session screen, resumed (under a chosen account) or deleted. Done: the TUI's History tab, pages of sessions from the core's `Hub` grouped by the core's `history_days` (the person's offset from jiff's system zone), `m` for a machine, `/` the hub's search, Enter reads one in the session screen, `R` resumes an ended one under an account with a prompt or idle (a fork opens as the fork), `D` deletes one; a prompt typed in an open ended session resumes it. Checked by a state test and in tmux at 100×30 against a local hub and node with seeded sessions (a real resume needs a node that runs headless sessions; the refusal came back as the node gave it).
- [x] 10. Machines and accounts: a machine's health and keep-awake; the Claude accounts' usage, token expiry, default account per machine and default model per account. Done: the Machines tab has a cursor; the machine under it shows its last hour's health (CPU, memory, disk, GPU, battery, load as a value and a spark line, keep-awake and whether it holds), `w` switches keep-awake, `a` picks its default account; the Accounts tab has one too, `e` a token's expiry (as `saarthi ctl token-expiry` takes it), `m` its default model; all through the core's `Hub`. Checked by a state test and in tmux against a local hub and node (keep-awake switched back off).
- [ ] 11. The dashboard filtered as the app filters (item 6): by machine, launcher and app, repository.
- [ ] 12. The guide (a page for `saarthi tui`: its screens and keys), the architecture, and a release with the hub, node and app versions together.

## Notes
Planned on 2026-12-09 with the owner ([[AGS-20261209-ghvxnr]]): the TUI at parity with the
app for sessions on every machine, reusing the app's code. The owner chose moving the
Kotlin logic into the core (over porting it to the TUI alone), a conversation view (over
attaching to a session's terminal, which would need a new node and hub API), the dashboard
as home with a session screen (over split panes or the app's navigation), and history,
search and resume plus machines and accounts in scope. Created from PRJ-0001's Progress by
`yajna phase migrate`.

The TUI calls 10 of the control service's 35 calls today (`ListNodes`, `ListSessions`,
`ListPending`, `ListClaudeTokens`, `Watch`, `Resolve`, `Prompt`, `Interrupt`, `Kill`,
`Spawn`); this phase adds `StreamSession`, `SessionAbout`, `SetModel`, `Unqueue`, `History`,
`Search`, `Resume`, `DeleteSession`, `GetHealth`, `SetKeepAwake` and the calls that set a
Claude token's expiry, default and model.
