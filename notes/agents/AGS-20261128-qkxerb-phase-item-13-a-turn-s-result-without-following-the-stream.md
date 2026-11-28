---
id: AGS-20261128-qkxerb
type: agent_session
schema_version: 1
title: "Phase item 13: a turn's result without following the stream"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-28T21:30+00:00
finished: 2026-11-28T21:47+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-28
author: agent:claude
---

## Task
The owner asked to push item 11 and build items 13 and 14 of [[PHS-20261126-f3e51h]]
before 12. This page is item 13: a turn's result without following the stream.

## What happened
- Checked first what the hub already has from Claude Code: the Stop hook's input, stored
  as an event, carries `last_assistant_message` (the changelog says so; all three Stop
  events in the scratch hub's database, from Claude Code 2.1.330, have it). So the reply
  comes whole with the turn's end, with no race against the transcript's tailing; the
  transcript's latest assistant line is the fallback. A lookup in existing data, not an
  experiment.
- `AwaitTurn` (unary, long-polled): the first turn end after `after_seq`: Stop
  (`stopped`), the daemon's `interrupted` or `killed` (no Stop fires then, EXP-0003),
  SessionEnd or a session update with `ended_ms` (`ended`). `after_seq` 0 is the turn
  after the latest `UserPromptSubmit`, so a new spawn's first turn and an idle session's
  last; the answer's seq chains the next. Timeout 300 s by default, 3600 at most; not done
  answers with the seq to ask again with. Live events are subscribed before the record is
  read. A new `AwaitTurn` action in the `read` group.
- Decided without asking: unary long-poll rather than a stream, so any gRPC client can
  use it with a deadline; the end is a string (`stopped`, ...) rather than an enum, like
  notification kinds.
- `saarthi ctl wait <node> <session> [--after SEQ] [--timeout S]`: the reply on stdout,
  `<end> <seq>` on stderr, exit 2 on timeout.
- Test: `crates/hub/tests/await_turn.rs`, hooks posted as Claude Code posts them. Not
  checked live against a real Claude: a second scratch node would touch the hooks in
  `~/.claude/settings.json` that the owner's node uses.
