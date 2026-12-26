---
id: EXP-20261225-rwyvtp
type: experiment
schema_version: 1
title: Does a file that is hidden in a bwrap stay hidden when it is replaced outside, and which addresses does seatbelt's localhost mean
asks: "whether a file hidden in a bwrap stays so when it is replaced outside, and which of the machine's addresses seatbelt's localhost refuses"
found: "no (draft): what is hidden file by file is seen as soon as it is replaced outside; and seatbelt let a session reach 127.0.0.1 by its IPv6 spelling, which other rules close"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-n6ffnc, EXP-20261225-bey1ps]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
A single file is kept from a Linux box by a mount over it. Claude Code writes its credentials and `~/.claude.json` anew by a rename over them, and a program that listens on a
socket removes it and makes another. Does the box see the new one? And of the addresses of this machine, which does seatbelt's
`(remote ip "localhost:*")` refuse: all of 127.0.0.0/8, or 127.0.0.1 alone?

## Hypothesis and predictions
Written before any probe, from the kernel's `vfs_rename` and `detach_mounts` and mxc's comment that `localhost` is this machine by any address.
- P1. After a rename over the hidden file from outside, the box reads the new file: the mount was on what is gone. After a removal and a new file the same.
- P2. What is hidden by its directory stays hidden through both, and so does a file that is made in it later.
- P3. A connection from a seatbelt box to 127.0.0.2 and 127.1.2.3 is refused by the box (`EPERM`), where outside it fails for want of an address; to `::1`, to IPv4 written as IPv6, to
  `0.0.0.0`, and to every address of the machine's interfaces too. One to another host is not.

## Plan
`spikes/38-containment/replaced.nix`, a build on an x86_64 builder, which may make a box: no port, no network. `spikes/38-containment/addresses.py` on the Mac: the error that `connect`
gives, inside and outside, under the node's own rules for the network. No alias is made, as that takes root.

## Success criteria
P1: then on Linux a session is refused whose grants show the directory of a file that is to be kept, as such a file cannot be. P3 decides what the guide says.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-rzv5kb]] and [[RUN-20261225-rzvdyn]].

- **P1 and P2 hold.** The box reads the new file at once, by a rename as by a removal. What lies in a hidden directory stays hidden, also what comes later.
- **P3 fails, and it was a hole**: `::ffff:127.0.0.1` is 127.0.0.1 to the kernel and no `localhost` to seatbelt, so a session with an open network reached whatever listens on this machine, the node's hook
  port too. It is so in mxc's own rules and in 0.29. The rest is refused as predicted: `::1`, `0.0.0.0` and each address that an interface has, link-local ones too.
- 127.0.0.2 and its like are let through by the rule and lead nowhere, as no interface has them. That one that is given to an interface is refused as the others are is
  concluded from those and not shown.
- Not asked for, and found by a test that failed: **which rules hold depends on their order and on the word for the protocol**. Among 19 ways to write the same, 7 let 127.0.0.1 answer. A filter for `tcp4`
  and `udp4` in all four, the refusals after all that is allowed, holds; IPv6 is then refused whole.

What it means: on Linux a session is refused whose grants show the directory of a file that is to be kept. On macOS a box has IPv4 alone.

Not tried: a network that has IPv6 alone; an alias on the loopback, as it takes root; other versions of macOS than 25.5.
