---
id: EXP-20261225-bey1k7
type: experiment
schema_version: 1
title: Can a process in a seatbelt session reach the shell holder's socket and another session's API socket, and does a hook's shell see the session's environment
asks: "whether a seatbelt session under today's profile can use the shell holder's and another session's API socket, and whether a hook's shell has the session's environment"
found: "yes to both (draft): a sandboxed session has a way out through the shell holder today, and uses its siblings' API sockets; paths on the deny list close both; a hook's shell sees the session's environment"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive            # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261107-413q82, EXP-20261110-g5mh89, EXP-20261016-rq1407]
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261225-bm6qw0]] and [[RUN-20261225-bm7985]].

- **P1 holds, and it is a way out of the sandbox today.** A process inside connects to the shell holder's socket, whose path is
  the same on every machine, and has it start any program as the user: the program read a file that the box was refused.
  A seatbelt session is confined only as long as nothing in it tries this.
- **P2 and P3 hold.** A sibling's API socket is found by listing `tmp/` and answers. Another profile's answers when its path is
  known; its name is random and its directory cannot be listed.
- **P4 holds.** With the paths on the deny list the connections are refused, through a symlink too.
- **P5 and P6 hold.** Hooks from one settings file go to the socket that each session's environment names, SessionStart too. The
  session's own tools read that variable.

What it means:
- The holder's socket goes on the deny list with phase F at the latest. **It need not wait for a release**: a profile's own
  `denied` takes it today (`denied = ["~/.local/state/saarthi/shells.sock"]`).
- Siblings cannot be closed off by a deny list, as they share the profile's state directory: that takes a directory a session,
  granted by itself ([[EXP-20261225-bey3n3]]).
- One hook socket a session, named by `$SAARTHI_HOOK_SOCK`, works with a shared settings file. What makes it hold is that the
  other sessions' sockets are not granted, as the name is no secret.
- A list of what is denied fails open: what is forgotten is in reach. Under closed egress seatbelt lets a process connect only
  to sockets under a path it may write, so there the list fails closed.

Not tried: the live holder, on purpose; the node's own code rather than its request to mxc.
