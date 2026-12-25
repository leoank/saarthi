---
id: EXP-20261225-fwr5m5
type: experiment
schema_version: 1
title: What a peer credential on a unix socket proves on macOS and Linux, of a process on the host, in seatbelt, in a user namespace
asks: "whether the uid and pid of a unix socket's peer tell the machine's owner from others, a session from a person, and a process in a box from one outside"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey1k7, EXP-20261225-bey1ps]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [identity]
---

## Question
Section 5.3 of `docs/cleanup-plan.md` lets whoever is the node's user act as the machine's owner over the node's socket, "the peer's uid
checked", and leaves for later whether a caller can be told apart by its process. What do the kernels say of a peer, on macOS and on Linux: for a
process of the same user, of another, in a seatbelt box, in a user namespace with a uid of its own choosing, behind a descriptor that was handed on? Can a
session's process be told from a person's by it?

## Hypothesis and predictions
Written before any probe.
- P1. On both, the uid is the kernel's word and that of the one who called `connect`. Another user's is told as theirs, root's as 0.
- P2. In a user namespace a process that says uid 0 inside is told to a listener outside as the user it is there, 1000. The pid is the one outside.
- P3. Nothing of the credential says that the peer is in seatbelt or in a namespace. A box is kept from the socket by the path alone.
- P4. A descriptor that is handed on goes on naming the one who connected, also once that process is gone: its pid is then nobody's, or another's.
- P5. A session's process is found by walking up the parents from the peer's pid, until it forks twice and leaves its session (`setsid`): then its parent
  is 1 and it cannot be told from any other. So ancestry marks what is honest and holds nothing.
- P6. On Linux a cgroup of the session's own outlives the double fork, and is left by `systemd-run --user`, which any host process may call.
- P7. Under a seatbelt profile that denies the socket's path, a hard link to it made inside the box is refused too.

## Plan
`spikes/37-identity/peer.py`: a listener that prints what it is told of each peer, and the cases above.
1. macOS: `sandbox-exec` with a profile that is open but for the one path. No other user can be had there without root, so P1 for another user is Linux's.
2. Linux: the NixOS machine of `spikes/33-confinement/vm.sh`, on a port and in a folder of this run's; `sudo` there gives other users.

## Success criteria
Every prediction has an answer. The machine's socket rests on P1 and P2; if either fails the socket needs a secret. If P5 or P6 fails, a caller can be told
apart by its process, and the ADR has to say why it is or is not done.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
