# ADR-0083: A terminal app with conversations, sharing the app's logic through the core

Status: accepted (ank, 2026-12-24)
Date: 2026-12-09
Supersedes: ADR-0047

## Context
ADR-0047 made `saarthi tui` a dashboard: sessions by node, what waits, the accounts, and keys
to answer, prompt, interrupt, end and start. The conversation was left to Claude Code, "since
the terminal already has it". That holds only for a session on the machine one sits at. The
owner now runs sessions on many machines and wants to follow and steer all of them from a
terminal on rogue, as the Android app does, without writing the app's logic a second time
(phase PHS-20261209-gmam6v, 2026-12-09).

The app's conversation items already come from `saarthi_core` (Rust, through uniffi), but
what it does with them is Kotlin: pairing a tool call with its result, turns and their
folding, the row keys and the prompt map (`Session.kt`); the open session's stream, paging,
prompts sent and delivered, usage, queue and model, and its cache on disk
(`AgentsModel.kt`); Markdown into blocks (`Markdown.kt`); the sessions filter, history by
day and pending summaries (`Filter.kt`, `History.kt`, `Pending.kt`).

The owner's choices of 2026-12-09:
- a conversation view in the terminal, over attaching to the session's own terminal (which
  would need a new node and hub API to stream a session's PTY);
- the dashboard stays home and a session opens full screen from it, over split panes or
  the app's navigation;
- the Kotlin logic moves into the core and both clients use it, over porting it to the
  terminal alone;
- history, search and resume, and machines and accounts, in scope; terminals on machines,
  notebooks and workspaces, voice and photos, attaching to a session and more than one hub
  out.

Moving the folding into the core puts it behind uniffi on every change.
EXP-20261209-gmkec8 measured it on the emulator: a view kept in the core costs about 1 ms
per change at 5 000 items against the Kotlin's 3 to 8 ms; a function given the whole list
costs about 150 ms, ruled out. The rows agreed with the Kotlin's row for row.

## Decision
- `saarthi tui` becomes a terminal app (superseding ADR-0047). The dashboard is its home;
  Enter on a session opens it full screen (its conversation, a prompt box and its actions),
  Esc goes back; history, machines and accounts are places on tabs. Same `ctl.toml`,
  `--hub` and `--token-file`. It uses only the control service's existing calls.
- The binaries follow who uses them (the owner, 2026-12-09, over keeping one binary or
  giving the client a new name): `saarthi` is what a person types, `saarthi tui`, `saarthi
  ctl` and `saarthi run`; `saarthi-node` is what a service manager runs, `saarthi-node
  serve`, `saarthi-node hooks` and `saarthi-node shells serve`. `saarthi run` stays with the
  person's commands though it speaks to the local node: it links the node's library for the
  wrapper protocol, and one package ships both binaries in step. The old `saarthi node` and
  `saarthi shells` go at once, with neusis changed in the same release.
- What both clients do that is not drawing lives in `saarthi_core`, which the node binary
  links as a Rust library and the app through uniffi. The app keeps drawing and its own
  lifecycle (when a session streams, how long it lingers, how many stay open); the TUI the
  same in ratatui.
- A session's conversation is a view kept in the core (from the experiment): it holds the
  items and the turns opened or closed, and answers how many rows there are, a range of
  rows (each with its item, a tool call's result, a header's turn summary and the list
  key), the prompt map and the rows matching a search; a client asks for the rows it
  shows, never for the list.
- The open session is in the core too: its stream from the last seq (a first open with the
  last lines, older pages on request), the prompts sent from this client until the
  transcript echoes them, usage, context, queue and model, and its cache, written to a file
  the client names. Its items go straight into the view and never cross to the client;
  the client hears that the rows changed.
- Markdown is parsed into blocks and inline spans in the core; each client draws them.
- The sessions filter and launcher labels, history grouped by day, and pending requests'
  summaries and typed answers are the core's; the TUI's own `questions` and `summary` go.
- Each piece moves in one change with the app switched to it and checked on the emulator;
  a change to the items or the cache raises `ITEMS_VERSION`, so a cached session is read
  again rather than misread.

## Consequences
- One implementation of what a session looks like: a fix or a new kind of item reaches the
  app and the terminal together, and the terminal's conversation matches the app's.
- The app gets faster per change on long sessions and stops holding a session's items in
  Kotlin; its session screen is rewritten onto rows by range, the riskiest part of the
  phase.
- The `saarthi` binary carries `saarthi_core`, uniffi's runtime and ratatui; the daemon,
  `saarthi-node`, carries none of them, and is the one binary macOS's Local Network grant
  and neusis's signing are about. A client feature now needs a screen in the terminal beside
  the app's (ADR-0047's consequence, larger).
- Every service definition names `saarthi-node serve` instead of `saarthi node serve`.
- Caches written by the app's Kotlin are dropped once, when the core takes them over.
