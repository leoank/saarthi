---
id: EXP-20261225-bey2j1
type: experiment
schema_version: 1
title: Can a session's egress on Linux be closed to a list of hosts, by a TUN that sandhi serves or by a forwarder to the node's proxy
asks: "whether a Linux session's egress can be closed to a list of hosts, by a TUN that sandhi serves or by a forwarder to a proxy, and what breaks"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-bey1ps, EXP-20261110-g5mh89]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [confinement]
---

## Question
EXP-F3 of `docs/cleanup-plan.md`. Can a session on Linux be left with no way out but to the hosts of a list? *TUN*: a network
namespace whose only device is a TUN that sandhi's `tun` and `dns` serve, with the internet as a `Backend` of ours.
*Forwarder*: the same namespace with its loopback alone, the proxy's unix socket bound in and a forwarder inside from a
loopback port to it. Which programs work through each?

## Hypothesis and predictions
Written before any probe, from the source of sandhi at `b307505`.
- P1. **The TUN arm runs on sandhi unchanged**, against the plan's Appendix F, which has it wait for two asks: `serve_tun`
  takes a descriptor from a helper's socket (made for macOS, compiled everywhere), and DNS can be a peer of our
  backend whose UDP goes to `serve_dns`. Only host *patterns* are missing: `Backend::peers` is a list of names.
- P2. TUN: `curl` to a listed host works and checks its real certificate; an unlisted host does not resolve; a
  connection to a raw address is reset; UDP to an unlisted place gets no answer.
- P3. TUN: programs need no settings: git over https and over ssh, cargo, npm, uv and `nix` as a client work when their
  hosts are listed.
- P4. Forwarder: `curl`, `git` over https, `cargo`, `npm` and `uv` work through `HTTPS_PROXY`; git over ssh works only with a
  `ProxyCommand`; what ignores the variables fails, and nothing gets out by another way.
- P5. In both a turn of claude completes with the network closed altogether, as its API goes by its own unix socket; so the
  provider need not be on the list. What else claude asks for (telemetry, updates, WebFetch) is refused and it runs on.
- P6. **The Nix daemon is a way out of both.** With its socket in reach, a fixed-output derivation fetches any URL from
  outside the namespace, and with it what the session wants to send. `allowlist` with the daemon's socket is no
  allowlist.
- P7. Neither arm costs more than 50 ms a connection over the host's own, and both carry at least 200 Mbit/s.

## Plan
In the VM of [[EXP-20261225-bey1ps]], under its direct `bwrap`. The list: `example.com:443`, `github.com:443`, `github.com:22`,
and what each tool's test needs, said in the table.
1. `spikes/33-confinement/tun/`: sandhi at `b307505` with a backend that dials the listed hosts; `netns.py`, which makes the
   namespace and the TUN and hands its descriptor over.
2. `proxy.py`: CONNECT and plain HTTP by the same list; `socat` as the forwarder.
3. `f3.py`: the same tools and the same attempts to get out in both arms, and with the daemon's socket in and out.
4. One turn of real claude in each arm, as in [[EXP-20261225-bey1ps]].

## Success criteria
The TUN arm decides if P2 holds. If it cannot run, P4 decides whether Linux has `allowlist` or only `open` and `none`. A way
out that the list does not name, other than P6's, fails the arm.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
