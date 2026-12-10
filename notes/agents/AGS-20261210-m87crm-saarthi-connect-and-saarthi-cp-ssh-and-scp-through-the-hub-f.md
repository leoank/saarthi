---
id: AGS-20261210-m87crm
type: agent_session
schema_version: 1
title: "saarthi connect and saarthi cp: ssh and scp through the hub for machines ssh cannot reach"
model: claude-opus-5-5
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-10T18:26+00:00
finished: 2026-12-10T18:47+00:00
created_entities: []
edited_entities: []
outcome: done          # done | failed | aborted | pending
created: 2026-12-10
author: agent:claude
---

## Task
The owner asked for `saarthi connect lgspark1` to behave as an ssh session, then made it a
replacement for ssh and scp where direct ssh is broken but the machines' nodes are linked
(2026-12-10).

## What happened
- Read the Terminal relay: raw bytes each way, a resize message, the holder's redraw on
  attach; enough for the interactive half. ssh's other half (a command with stdin, stdout and
  stderr apart and an exit status) needed a new relay, `Exec`, built as `Terminal` is; `cp`
  runs `cat` and `tar` over it as scp runs over ssh. Recorded as ADR-0084 (proposed).
- Decided without asking (the owner declined a question on it): `connect host` starts a new
  shell; one left by `~.` or a broken link stays in the holder (`--list`, `--attach`), as the
  app's shells do; a command runs with `$SHELL -c` in the home, in its own process group,
  hung up and killed when its client leaves; `Exec` sits in Cedar's `shell` group.
- Surprise: rsync (macOS's openrsync) hands its remote shell non-blocking descriptors, so a
  blocking read took "would block" for the end of stdin; `connect` now sets its standard
  descriptors back to blocking. git's `-G` probe of an unknown ssh fails and it falls back to
  plain `host command`.
- Checked: the relay end to end (stdout and stderr apart, exit status, 8 MiB through `cat` and
  back in about 24 ms on loopback, the client leaving kills the group); with the real binary
  against a local hub and node, commands, pipes, `cp` of a file and a folder both ways, rsync
  both ways, a git clone, and in tmux a shell, a resize, `~.`, `--list`, `--attach` and
  `exit 4`.
