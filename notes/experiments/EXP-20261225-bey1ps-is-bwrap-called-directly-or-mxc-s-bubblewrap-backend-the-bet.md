---
id: EXP-20261225-bey1ps
type: experiment
schema_version: 1
title: Is bwrap called directly or mxc's bubblewrap backend the better Linux sandbox for a session
asks: "whether a session on Linux is better confined by bwrap called directly or by mxc's bubblewrap backend"
found: "both run a session and hide the home (draft): bwrap called directly is enough and needs only itself, but its open egress must have a network namespace of its own, and with a pid namespace the pid in claude's registry says nothing outside"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive            # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1407, EXP-20261107-413q82, EXP-20261225-bey1k7]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
EXP-F2 of `docs/cleanup-plan.md`. The Linux nodes have no sandbox. Two ways to one: arguments for `bwrap` that saarthi
writes itself, or the bubblewrap backend of mxc-sdk 1.0.1, which the node already uses for seatbelt. Which of them runs a
stream-json session with stdin control, hooks over a unix socket, `nix develop` and git; refuses the user's home, keys and
other sessions' sockets; and leaves no tool running after a kill?

## Hypothesis and predictions
Written before any probe, from the source of mxc-sdk 1.0.1 and bubblewrap's manual.
- P1. Direct `bwrap`: a turn, an interrupt over stdin, the hooks, `nix develop` and git work.
- P2. mxc's backend does the same with egress closed. With egress open it goes through slirp and iptables and needs
  programs a node does not have (`slirp4netns`, `iptables`), so it fails until they are there.
- P3. In both, `~/.ssh`, the rest of the home and the sockets of other sessions do not exist inside (`No such file`),
  where on macOS they are refused.
- P4. With a pid namespace a kill of `bwrap` ends every process inside, also one that left its group and session
  (`setsid`), which `tool_groups` on macOS cannot promise. `--die-with-parent` does the same when the node dies.
- P5. **A pid namespace breaks what the node reads of a session**: claude writes `sessions/<pid>.json` with the pid it has
  inside, a small number, so `registry.rs` takes it for another process, and two sessions of one config directory
  write the same file. A directory a session, or no pid namespace, is needed.
- P6. The direct way takes about 150 lines and no new crate, only `bwrap` on the path.
- P7. A machine that is not NixOS may refuse: Ubuntu 24.04 closes user namespaces to programs without an AppArmor
  profile. The sparks run it (`kernel.apparmor_restrict_unprivileged_userns = 1`), so a `bwrap` from the Nix store fails
  there and one from Ubuntu's own package, with its profile, is needed or a setting of root's.

## Plan
Not on ghost001, as the plan says, but on a machine of our own: a NixOS VM (aarch64, qemu on this Mac), with a user whose
home holds a stand-in key and token. Nix is there as on the fleet: a root daemon and the socket.
1. `spikes/33-confinement/vm.nix` and `vm.sh`: the VM, its ssh port on loopback under a key made for it.
2. `f2.py`, inside: the same list of checks under `bwrap.py` (direct) and under `box` (mxc). A stand-in process for the
   checks of files, sockets and kills.
3. The turn, with real claude: started through the deployed `saarthi run` on the Mac, whose API socket ssh carries into the
   VM, so that no login is in the VM. A stream-json session: a turn with a tool, then an interrupt. Two turns each way.
4. P7 is read, not tried: a derivation built on a spark (they are the Mac's Linux builders) prints the two sysctls.

## Success criteria
A backend that does P1, P3 and P4 is good enough; of two that do, the one with less code of ours and fewer needs at run
time. If neither runs a turn, stop: phase F has no Linux.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-cgwt75]], [[RUN-20261225-cgwwkx]] and [[RUN-20261225-cgwxaf]].

- **P1 holds**: a turn, an interrupt over stdin, all hooks, `nix develop` and git under direct `bwrap`.
- **P2 holds**: mxc does the same with egress closed. With egress open it needs `slirp4netns` and stops with a clear error where
  there is none; with it and iptables there, it works.
- **P3 holds**: the key, the home, the holder's socket and other sessions' do not exist inside, in all of them.
- **P4 holds**: a kill leaves nothing, a tool in a session of its own neither; `--die-with-parent` the same. It holds only
  when no program stands between the node and `bwrap`: `pasta` in between lived on when its parent was killed, and its box
  with it.
- **P5 holds.** The registry entry is `2.json` with pid 2. On the host pid 2 is a kernel thread, always there, so
  `registry.rs` would take an ended session for a live one for ever, and two sessions of one directory write one file. A
  directory a session and the node's own child process in place of the pid are both needed.
- **P6 holds**: the arguments are 45 lines of Python here; nothing but `bwrap` is needed with egress closed.
- **P7 is half answered.** The sparks have the restriction on. `bwrap` ran there inside a Nix build, which is not a user's session,
  so whether a session there can have a box is not known. One command by the owner on a spark settles it:
  `nix run nixpkgs#bubblewrap -- --unshare-user --ro-bind / / true`.

Not predicted:
- **With the host's network, `bwrap` leaves the machine's loopback and its abstract sockets in reach**, and with them the node's
  own hook port and anything that listens there. So open egress on Linux needs a namespace of its own too: `pasta` gives one
  with nothing else to install (tried), as does the TUN of [[EXP-20261225-bey2j1]] with rules that allow all (not tried).
- The environment stands in `bwrap`'s arguments, where `ps` shows it to every user of the machine. mxc does so too. Called
  directly it can be given by `--args <fd>` (not tried).
- On NixOS files of `/etc` are links into the store, and nothing can be mounted on a link: the target has to be named.
- mxc 1.0.1 refuses a path as read-write that the user may not write, as the Nix daemon's socket directory is.

**The better one is `bwrap` called directly**: the same bounds with less to install, no crate for Linux, and the namespace is ours
to give, which closed egress by a TUN needs and mxc has no way for. mxc stays for seatbelt.

Not tried: ghost001 or any machine of the fleet; the session's user with other groups; cgroup limits.
