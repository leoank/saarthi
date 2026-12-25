---
id: EXP-20261225-bey2yb
type: experiment
schema_version: 1
title: Which tools work under seatbelt with egress denied but for the node's proxy
asks: "which of claude, git, nix, cargo, npm, uv and others work under seatbelt with egress denied but for a proxy on loopback, and what still gets out"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261110-g5mh89, EXP-20261016-rq1407, EXP-20261225-bey2j1]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [confinement]
---

## Question
EXP-F4 of `docs/cleanup-plan.md`. macOS has no network namespaces: a profile can only deny egress and allow one loopback port,
the node's proxy. Which programs then work, by the proxy variables or a `ProxyCommand`, and does anything get out
that the list does not name?

## Hypothesis and predictions
Written before any probe, from the source of mxc-sdk 1.0.1: with egress denied and a proxy named it allows
`localhost:<port>` and nothing else.
- P1. claude completes a turn: its API goes by its unix socket, whose directory the profile may write. Its WebFetch and its
  other calls go by the proxy.
- P2. `curl`, git over https, `cargo`, `npm`, `uv` and `nix`'s own fetches (a flake's input) honour the variables and work for
  listed hosts; an unlisted one gets the proxy's 403.
- P3. git over ssh fails without a `ProxyCommand` and works with one.
- P4. What ignores the variables fails: a raw TCP connection, UDP, and a name's lookup (mDNSResponder's socket is
  denied, so no data leaves in a query's name). node's `fetch` and Python's `urllib` differ: urllib honours them, node
  only with `NODE_USE_ENV_PROXY=1`.
- P5. **The Nix daemon is a way out here too**: with its socket on the profile's paths, a fixed-output derivation fetches an
  unlisted URL.
- P6. The proxy's port is open to every process on the Mac, other sandboxes that know the port not included; a password in
  the proxy's URL (`http://<session>:<secret>@127.0.0.1:<port>`) tells the sessions apart, and all of P2's programs send it.
- P7. No loopback port but the proxy's is in reach, nor does a process inside listen for others.

## Plan
macOS, on this Mac, with no change to its firewall or its settings: seatbelt alone. `box` with egress denied and the proxy's
port; `proxy.py` with the list and a password; a scratch home. `f4.py` runs each program three ways: a listed host, an
unlisted one, and with the proxy variables taken away. claude: a turn with a tool, and one with WebFetch, through the
deployed `saarthi run` in a scratch config directory.

## Success criteria
The table. If claude does not honour the proxy, the allowlist still holds for the rest (plan). A way out that the list does
not name, other than P5's, means that `allowlist` is not offered on macOS under that name.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
