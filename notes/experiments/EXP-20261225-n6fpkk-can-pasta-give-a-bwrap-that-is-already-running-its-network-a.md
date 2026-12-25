---
id: EXP-20261225-n6fpkk
type: experiment
schema_version: 1
title: Can pasta give a bwrap that is already running its network, and does all of it end with the box
asks: "whether pasta can join the empty network namespace of a bwrap that waits for it, and whether all of it ends with the box and with the node"
found: "yes (draft): held by --block-fd it is joined by pasta in 30 ms and both are gone within 1.1 s of the box or of who started it; it has to be started from a thread that lasts"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey1ps]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
ADR-0105 gives a Linux box with open egress a network namespace of its own by `pasta`. [[EXP-20261225-bey1ps]] found that `pasta` started around `bwrap` lives on when its
parent is killed, and the box with it. Can the box be started first, with an empty namespace, held until `pasta` has joined it from beside, and does everything end
when the box is killed, or the node? And does a box end when the *thread* that started it does, as `--die-with-parent` is told of a thread?

## Hypothesis and predictions
From the manuals and `bubblewrap.c`; nothing tried.
- P1. `bwrap --unshare-net --info-fd --block-fd` holds the program back; `pasta` can join the network namespace named by the pid that `bwrap` tells, when it is given the
  user namespace that owns it, which is not the one the program is in at the end (`bwrap` makes a second one when it has `--dev`).
- P2. The box then reaches a host that is not this machine, by address and by name, and not the machine's loopback nor its abstract sockets.
- P3. `pasta` goes by itself within seconds when the box is killed, or the process that started it is.
- P4. A box started from a thread that ends is killed at that moment, and one started from a thread that lasts is not.
- P5. The environment given by `--args <fd>` is in no process's arguments.
- P6. A machine with `user.max_user_namespaces = 0` makes `bwrap` fail before anything of the box runs, with a word that says so.

## Plan
`spikes/38-containment/pasta.nix`: a NixOS test of two machines, built on an x86_64 builder that runs VMs, which runs `pasta.py` as a plain user. Nothing of it touches
the builder's own network.

## Success criteria
P1 to P3: then `pasta` it is. Otherwise a Linux box has `none` alone until F8 brings its TUN, and `open` is refused there, not started with the machine's network.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-nj7f6g]], with bubblewrap 0.13.1 and passt 2026_07_16.

- **P1 holds**, but for its reason: at the time that `bwrap` tells the pid, the namespace's owner is the program's own. The node asks the kernel for the owner all the same.
- **P2 holds.** Another host answers by its address and by its name, through the machine's own resolver on its loopback; the machine's loopback, by the
  gateway's address too, and its abstract sockets do not. Without a default route no name is found.
- **P3 holds**: 0.7 s after a kill of the box and 1.1 s after one of whoever started it, neither is there.
- **P4 holds, and is a trap**: tokio's threads for blocking work end when idle, and a worker thread becomes one of them after `block_in_place`. A box has to be started from a
  thread kept for that.
- **P5 and P6 hold.** `bwrap` says "Creating new namespace failed" before anything ran.

So Linux has `open` with a namespace of its own, and `none`. Not tried: a machine of the fleet; Ubuntu's AppArmor; a machine that is on a tailnet, whose own
addresses besides the first a box can still dial, as any host of its network can.
