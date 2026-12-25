# ADR-0085: The CLI reaches the hub through an agent on its tailnet

Status: accepted (ank, 2026-12-24); amended by ADR-0109
Date: 2026-12-11

## Context
`saarthi tui`, `ctl`, `connect` and `cp` reached the hub at `hub` in `ctl.toml` over the
machine's own network: through the Tailscale app where there is one, else not at all. The app
joins the hub's tailnet as a device of its own (ADR-0049) and works on any network. The owner
asked (2026-12-11) that the CLI do the same by default, with a way to use the local network
directly, and that it work on a machine with no node, so it cannot borrow the node's link.

[[EXP-20261211-j444nn]] measured the CLI's own identity on the app's path ([[RUN-20261211-j47j61]]):
a start from saved state reaches the hub in about a second (1.0 to 1.15 s), which every `ctl`
command and every call rsync or git makes to `saarthi connect` would pay; and two processes on
one identity's state knock each other off the tailnet (one stalled 21 s, another never came up,
and a second started mid-run cut the first), so the TUI open in one terminal would break a
`connect` in another.

## Decision
- **One identity per user, held by `saarthi agent`.** A background process, started on demand
  by the first command that needs the tailnet (in a session of its own, so it outlives the
  terminal), joins the hub's tailnet as `saarthi-cli-<machine>` with
  `tailnet_authkey_file` the first time and from saved state after. It holds an exclusive
  lock, so two agents started at once do not bring the identity up twice, and leaves after
  ten idle minutes. `saarthi agent --stop` stops it. Its state, socket and log are in
  `~/.local/state/saarthi/cli`, private to the user.
- **Connections carried byte for byte.** A command opens the agent's unix socket, writes
  `dial <host:port>`, and once answered `ok` speaks to the hub over it as over TCP: gRPC, the
  client token and everything else unchanged. The agent dials the host through the tailnet,
  retrying while a fresh start's netmap does not yet name it.
- **The default, and `--direct`.** Every command (`tui`, `ctl`, `connect`, `cp`) goes through
  the agent to `tailnet_hub` (`http://saarthi-hub:7700` unless set, the hub's own default),
  the key from `tailnet_authkey_file` (the node's file on this machine unless set). `--direct`,
  `SAARTHI_DIRECT=1` or `direct = true` in `ctl.toml` use `hub` over this machine's network
  instead, as before. `--hub` names the address either way.

## Alternatives
- **Through the node on this machine**, which already holds a tailnet identity and a link to
  the hub: no key and no start-up, but the CLI is separate from the node and must work where
  none runs (the owner's choice).
- **Each process starts the identity itself**: a second per command, and concurrent commands
  displace each other.
- **A device per process (ephemeral identities)**: a full join each time, and a churn of
  devices in the tailnet.
- **A lock, with processes taking turns**: a long-lived TUI would hold out every other command.

## Consequences
- After the first command (about 2.5 s with the agent's start), each takes about as long as
  a direct one (0.2 s for `ctl nodes` from rogue, against 0.28 s directly).
- A machine shows one more device on the tailnet beside its node's, which the tailnet's
  rules must let reach the hub; if its key expires there, it needs an auth key again.
- A hub with no tailnet needs `direct = true` (the quickstart's local hub has it).
