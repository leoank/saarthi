---
id: EXP-20261225-bey1k7
type: experiment
schema_version: 1
title: Can a process in a seatbelt session reach the shell holder's socket and another session's API socket, and does a hook's shell see the session's environment
asks: "whether a seatbelt session under today's profile can use the shell holder's and another session's API socket, and whether a hook's shell has the session's environment"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261107-413q82, EXP-20261110-g5mh89, EXP-20261016-rq1407]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [confinement]
---

## Question
EXP-F1 of `docs/cleanup-plan.md`. The list of paths a sandbox is denied (`node.rs`, `Contained.deny`) has the
wrappers' socket, the host sessions' API sockets and the services', and not the shell holder's. Under open egress a
seatbelt profile lets a process connect to any unix socket that is not denied. Can a process inside connect to the
holder and get a shell that is not in the sandbox? To the API socket of another session? And does the shell of a
command hook see the environment the session was started with, so that a settings file shared by a profile's
sessions can name a socket for each (`$SAARTHI_HOOK_SOCK`)?

## Hypothesis and predictions
Written before any probe, from the code of `containment.rs` and of mxc-sdk 1.0.1's `profile_builder.rs`.
- P1. A process inside connects to the holder's socket, lists its shells and starts a program through it, and that
  program reads a file which the sandbox itself is refused.
- P2. It connects to the API socket of another session of its profile, whose name it finds by listing `tmp/`.
- P3. It connects to the API socket of a session of *another* profile when it is told the path, and cannot find the
  path by itself, as it cannot list that profile's directory.
- P4. With the holder's socket on the deny list the connection of P1 is refused (`Operation not permitted`), by the
  socket's own path and through a symlink to it.
- P5. A command hook's shell sees a variable that the session was started with, for SessionStart too: two sessions with
  one settings file send their hooks to two sockets.
- P6. The session's own tools see the variable as well, so it is a name and not a secret: what holds a session to its
  own id has to be the socket's place, not that it is unknown.

## Plan
macOS, claude 2.1.354. Everything in a scratch folder: a holder of our own (`saarthi-node shells serve --socket`), stand-in
API sockets, and `spikes/33-confinement/box`, which runs a command under mxc's seatbelt backend with the same request as
`containment::spawn_seatbelt`. **The live holder is not touched.**
1. `f1.py`: P1 to P4 with `grpcurl` over the holder's socket and `curl` over the API sockets.
2. `f1-hooks.sh`: P5 and P6 with real claude inside the box, through the deployed `saarthi run`, two sessions with one
   config directory, one haiku turn each.

## Success criteria
Every prediction has an answer. Whatever P1 to P3 say, both kinds of socket go on the deny list (phase F); they decide how
the guide words the risk until then. If P5 fails, the hook socket stays one a profile (plan, 6.4).

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
