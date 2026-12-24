# ADR-0084: ssh and scp through the hub

Status: accepted (ank, 2026-12-24)
Date: 2026-12-10

## Context
The owner's machines are reached by ssh, over networks that sometimes break between two of
them while each machine's node still links to the hub (2026-12-10: "a replacement for ssh and
scp, in cases where the direct ssh connectivity is broken but saarthi is working on those
machines"). The hub already relays a shell on a node to a client (ADR-0054, ADR-0078): a
terminal stream carrying raw bytes each way and resizes, the node dialling it back. That is
ssh's interactive half. ssh's other half, `ssh host command` with stdin, stdout and stderr
apart and the exit status, is what scp, rsync and git build on, and a terminal cannot carry
it: a PTY mixes the two outputs, mangles bytes and has no exit status.

## Decision
- **`saarthi connect host`** is a shell on the machine in this terminal, over the existing
  `Terminal` relay: raw mode, the window's size and its changes, ssh's `~.` escape to leave.
  A shell left this way, or by a broken link, goes on in the machine's holder (ADR-0078):
  `--list` lists them, `--attach [id]` rejoins one. `exit` ends it, with its status.
- **A new relay, `Exec`**, runs a command on the node with no terminal, built as `Terminal` is:
  the client's `Exec` stream names the node and the command; the hub sends the node
  `OpenExec`; the node runs it with the owner's shell (`$SHELL -c`, in their home, in a
  process group of its own) and dials `ExecStream` back. Down goes stdin, then its end; up
  come stdout and stderr apart, as they come, and once the exit status (128 + a signal).
  The client going away hangs the group up and kills it.
- **`saarthi connect host command`** uses it, exiting with the command's status (255 when it
  could not run), so `rsync -e 'saarthi connect'` and `GIT_SSH_COMMAND='saarthi connect'`
  work; `user@host` and `-l` are taken and not used.
- **`saarthi cp`** copies as scp does over ssh, through `Exec`: a file with `cat`, several or
  folders (`-r`) with `tar`; `host:path` names a path on a machine.
- **Authorization:** `Exec` is as much as a shell, so a node runs one only with `--terminal`,
  and Cedar's `Exec` is in the `shell` group beside `Terminal`, with the same defaults (a
  client token has it; an app only with its terminal grant).

## Alternatives
- Bytes through the terminal for files (`base64` in a PTY): no exit status, no stdout and
  stderr apart, and rsync and git would not work.
- File RPCs on the node (read and write a path): a second way to reach the disk, no
  commands, and no rsync or git; `cat` and `tar` over `Exec` do the same with one relay.
- A real ssh server on each node behind the hub: a second authentication to run and keep,
  where the hub's tokens and Cedar already decide.

## Consequences
- Anyone with `Exec` on a node can run anything as its owner there, as with `Terminal`.
- A copy goes through the hub, twice over its network; checked on loopback at about 340 MB/s
  each way, it is bound by the links, not the relay.
- No port forwarding, agent forwarding or X11; `scp` between two remote machines goes through
  this one.
