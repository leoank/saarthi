---
id: AGS-20261229-3jzayd
type: agent_session
schema_version: 1
title: The commands of a session for the menu at a slash
model: ""
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-29T03:16+00:00
active: null              # last activity; `yajna log` moves it
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-29
author: agent:claude
---

## Task
"Build the menu for the next version" (the owner): who types `/` in the box of the terminal or the app sees the commands that this session's agent takes. This is all of it below the screens; those come once the owner has picked how they look.

## What happened
- [[EXP-20261229-3jbtdk]], three parts for Claude Code and one for Pi. The list is there for the asking at any time. H4, on which the building was to rest most, was wrong for the better.
- Surprise: one session never had what was added, and I took the question for its cause. Two more tries say it was not that; why is not known.
- Surprise: Claude Code lists a server's prompt by a name that does not work when it is typed.
- ADR-0119, then `Sessions.Commands` from the driver to the client, then the menu's rules in the core.
- A mistake, mended before it was committed: my test took the name of `crates/hub/tests/commands.rs`, which was there. It is `slash.rs`.
- Tried through a hub and a node of my own with the real Claude Code, before a turn and in one, and the picked skill was run; with the real Pi in `pi.rs`.
- Not tried: Linux, the app's build with the new calls, a plugin's commands of Claude Code (their `source` is a guess), a session in a sandbox.
- **The terminal's menu**, the owner's answer A ("for menu design, go with your picks"): `tui/commands.rs`, `tui/state/commands.rs`. Tried in a tmux of its own at 120x36 and 80x24 over a hub and a node of my own, with the real Claude Code and Pi and some hundred commands,
  among them names with odd signs; while a turn wrote, with a hub that did not answer and one that was gone. Row by row as the picture, but for what `docs/design/history.md` says.
- Surprises: *sent* hid the menu's keys for six seconds; a list that came late opened over a session that one had left and come back to; and after a request was answered the menu came back under the person's keys. Mended, each with a test.
- Found: a template or a skill of Pi's that is sent (`/second-look`) stood under the talk as *sent, not yet in the transcript* for good, since Pi's record has the text that it stands for. Mended where it begins and not in the core: our extension writes down what was typed ([[RUN-20261229-4zk24j]]).
- **The menu for sessions under `saarthi run`** (the owner: "go ahead"). First [[EXP-20261229-7p3mmd]], then the amendment of ADR-0119 (8 to 12), then `node/beside.rs` and `claude/commands.rs`. The wrapper starts the second Claude Code, and not the node as it was proposed: it has the first one's environment and arguments.
- Surprises: `apiKeyHelper` of a project ran with hooks and servers off; one setting that is not taken drops them all; 1.2 of the 1.3 s that I measured first were Apple's git in our confinement, which I saw only as the menu in our own terminal came in 0.13 s.
- Not tried: Linux, a session under one of the hub's accounts, the app on a phone or an emulator (its code asks for every session that has not ended), a start with nothing in the disk's cache.
- Found and left: the prompt of a server that a plugin brings is listed as `plugin:inst:srv-inst:recall (MCP)`, of which `commands.rs` makes `mcp__plugin__inst:srv-inst:recall`. That is in the menu of sessions without a terminal, and is no name that works.
- **After the review**: settings alone were too weak a ground. The second Claude Code can now start no process ([[EXP-20261229-92dmrt]], `node/alone.rs`), on macOS by a limit and on Linux by a seccomp filter, which was tried with the real one on x86_64 and aarch64. Who asks for a list is outside of the session's line. The name of a prompt of a plugin's server is mended; the mends' tests fail without the limit and with the list in the line.
