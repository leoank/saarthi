---
id: EXP-20261226-7bbc2e
type: experiment
schema_version: 1
title: Can the node's own sockets inside a bwrap's network namespace be its only way out, by a resolver that gives each allowed name an address
asks: "whether the node's sockets inside a box's network namespace, with an address for each allowed name, can be its only way out on Linux, and what is seen of what it refuses"
found: "yes (draft): with sockets of the node's in the namespace every program tried works unset, what is refused is refused at once and seen by name, address and port, and nothing outlives the box or the node"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey2j1, EXP-20261225-n6fpkk]
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
A Linux box has a network namespace with a loopback and nothing else. [[EXP-20261225-bey2j1]] gave it a way out by a TUN that a userspace TCP stack serves. Can the kernel do that part: the node, which
owns the namespace, opens its sockets *in* it, a resolver that gives each allowed name an address of its own and a listener on each of those at the allowed ports, so that a connection comes
to the node with the name known by the address? And can the node see what was refused, by name, by address and by port?

## Hypothesis and predictions
Written before any probe, from `user_namespaces(7)`, `packet(7)` and the kernel's `fib_frontend.c`; nothing tried.
- P1. A child of the node, forked and not yet exec'd, joins the box's user and network namespace without being root, makes sockets there and hands them to the node over a socket pair.
  A socket stays in the namespace it was made in, so the node binds and listens on it afterwards, also below port 1024 at a later time.
- P2. With a route `local 0.0.0.0/0 dev lo` every IPv4 address is the box's own: a listener on 198.18.0.5:443 is connected to at once, and a connection to an address that nobody listens on is
  refused at once (`ECONNREFUSED`) and not after a wait.
- P3. A packet socket on `lo` sees the first packet of each connection, with the address and the port, also of those that are refused, and of UDP.
- P4. curl, git over https and ssh, node's `fetch`, Python, cargo and nix's own fetch, in the box with `resolv.conf` naming 198.18.0.1, work with no setting, and see the server's own certificate.
- P5. The box cannot change it: the program inside has no capability over the namespace, so it takes away neither the route nor the listeners, and binds nothing below 1024. In a user namespace of its own it has
  neither ours. A server of its own on 127.0.0.1 works.
- P6. For the audit: with `pasta` beside it (an open network) and the same resolver giving the real addresses, a packet socket on its device sees every connection that goes out, and the addresses tell the names.
- P7. When the box is killed the node's sockets keep the empty namespace; closed, it is gone.

Added at the orchestrator's asking, before these were probed (the first pass had been started, and its log was not read yet):
- P8. A process with threads cannot join a user namespace (`EINVAL`): the node has to fork first, and the child does all of it in plain system calls. bwrap's own child is no way, as what it starts is the harness, which is not to be trusted with it.
- P9. The box can bind the node's address on a port that the node does not hold (every address is its own), and so pose as an allowed name to itself on a port that is not listed. It gains nothing, as
  nothing leaves by it. It cannot take a listener's own address and port, nor share it by `SO_REUSEPORT`, as the node's sockets do not set that; nor reach the node's sockets by `/proc` or `pidfd_getfd`.
- P10. What it can do is keep the node from a port: with `0.0.0.0:8080` taken first, the node's listener on 198.18.0.9:8080 fails to bind. The node has to answer that name as refused and say why, not end.
- P11. Addresses are bounded by the node: with a table of N names the next one is refused and told, or takes the place of one that no connection uses. 198.18.0.0/15 has 131,070.
- P12. With the node killed, the kernel closes its sockets and `--die-with-parent` ends the box, so nothing of either is left.

## Plan
`spikes/41-egress/ns.py`: Python, in a NixOS test of two machines on an x86_64 builder that runs VMs, `two` standing for the internet. No host of the internet is asked, no port of the builder's is opened.

## Success criteria
P1, P2, P4 and P5 hold: that is the way out on Linux. If P3 fails, refusals by name are told and those by address are not, and the guide says so. If P1 or P2 fails, sandhi's TUN.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261226-7kswyn]], kernel 6.18, bubblewrap 0.13.1.

- **P1 and P8 hold.** A forked child joins the namespaces, sets the route by one netlink message, makes the sockets and hands them over; a process with threads gets `EINVAL`. It takes 7 ms. bwrap's own child has no part in it.
- **P2 holds, and is used otherwise than planned**: with every address the box's own, *one* listener a port on `0.0.0.0` takes the connections to all names, and the address that was dialled says which name is meant. The node binds them while the
  box is still held, so P10 does not arise.
- **P3 holds**: the first packet of a connection is seen with its address and port, refused or not, and UDP. IPv6 is refused at once (`ECONNREFUSED`) and not seen.
- **P4 holds** for curl, git over https and ssh, node's `fetch`, Python and nix's own fetch, with no variable set and the server's own certificate. cargo, npm and uv were not run here; they went the same way in [[EXP-20261225-bey2j1]].
- **P5 holds**: the route, the device and the resolver's place are out of the box's hands, and a namespace that it makes for itself has no way out at all. Its own server works, **but on a port that is on the list and above 1023**: that one is taken.
- **P9 holds**: on a port that is not on the list the box answers itself in an allowed name's place, and nothing of that leaves it.
- **P11 holds**: 1,000 names of 1,500 got an address, the rest were refused and told.
- **P12 and P7 hold**: after a kill of the box, and of the node, no process is in the namespace.
- **P6 holds**: on an open network by `pasta` a packet socket sees each connection that goes out, with address and port. That the resolver's answers tell the names there was not tried.

What it means: Linux needs neither a TUN nor a userspace TCP stack for its list. What it does not have is UDP, so no QUIC, and IPv6 by address.

Not tried: how it stands under many connections; a kernel without `CONFIG_PACKET`; a program inside that floods the resolver.
