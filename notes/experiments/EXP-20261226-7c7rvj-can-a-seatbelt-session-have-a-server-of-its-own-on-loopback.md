---
id: EXP-20261226-7c7rvj
type: experiment
schema_version: 1
title: Can a seatbelt session have a server of its own on loopback while loopback is closed to it but for the node's proxy
asks: "whether seatbelt lets a session run a server on loopback and reach it, while the machine's other ports there stay closed"
found: "no (draft): no rule tells its own server from another's, so it could start one and not reach it; ports named one by one work, and are open to the machine's network too"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: negative             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey2yb, EXP-20261225-rwyvtp]
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
Under a closed network a seatbelt session cannot listen on loopback ([[EXP-20261225-bey2yb]]), so tests and dev servers do not start. Can a profile allow it to bind and accept on localhost, while what it connects to there is
the node's proxy and its own servers alone, and nothing of the machine's others?

## Hypothesis and predictions
Written before any probe, from the filters that Apple's own profiles use.
- P1. `(allow network-bind (local tcp4 "localhost:*"))` with `(allow network-inbound (local tcp4 "localhost:*"))` lets a server start on any port, on 127.0.0.1 alone or on 0.0.0.0 too.
- P2. Such a server is reached from outside the box by any process of the machine, which is no harm; whether one on 0.0.0.0 is reached from another machine is to be seen by the machine's own other address.
- P3. **No filter tells a session's own server from another's**: an outbound rule names a port or all of them. So with all ports closed but the proxy's, its own server starts and it cannot connect to it.
- P4. Ports named one by one work: with 20 ports allowed for bind, inbound and outbound, a server and its client on one of them work, and a server on port 0, as most test suites use, does not get one of them.
- P5. A port that is allowed so and taken by another program of the machine is open to the session. So the node has to choose them free, and cannot hold them.

## Plan
`spikes/41-egress/loopback.py`: listeners of our own outside, and in the box a server and a client in one process, under each set of rules.

## Success criteria
If P3 is wrong, that filter is built. If it holds: a few ports a session, told by a variable, are built or not by whether P4 and P5 make them worth it; and the guide's first table says what is lost.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261226-7cmzvp]], macOS 25.5.

- **P1 and P3 hold.** The server starts, and the client beside it gets `EPERM`. `(target same-sandbox)`, which holds a signal to one's own processes, is taken by the parser in a network rule and matches nothing there; a condition on one's own
  local port lets everything on loopback through.
- **P2, and worse than thought**: a server that is allowed at all is reached by the machine's other addresses, also when the rule says `localhost`, so by the network it is on. Under a closed network that is a way
  out, for whoever has somebody to connect from there. A rule on the remote end instead lets nothing start.
- **P4 and P5 hold.** A port that is named works for server and client, with both of these at its price.

**And `open` has it no better.** Added after the others, for the guide ([[RUN-20261226-7pk6te]]): with the rules that 0.30 has for `network = "open"` a socket can be bound and `listen` is refused, so no TCP server starts there either, today, on any address. A list takes nothing here that `open` gave.

What it means: under `allowlist` and `none` a session on macOS runs no server that it can reach, and the guide says so in its first table. A profile could name a few ports, for a dev server; that opens what else listens there and lets the network in, so
it is for the owner to say whether it is wanted. On Linux the box has a loopback of its own and none of this.

Not tried: a server on a unix socket, which works by [[EXP-20261225-n6ffnc]]; other versions of macOS.
