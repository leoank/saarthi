# ADR-0115: The hook port hears the programs of its own user

Status: proposed
Date: 2026-12-26
Amends: ADR-0037

## Context
The node takes hooks on `127.0.0.1:7777` from whoever connects. That is every user of the machine, and every page in its user's browser: a page may post text to any address without asking, though it cannot read the answer. Such a one could, by [[EXP-20261226-sazn08]]:

- **show a session that is not there**, with a transcript of their own, which looks like any other in History. A fork of it goes on with their words, on the host;
- **end one that runs** in the list, which lets go of what it had asked, and put notices into it;
- **ask the person something in the name of a session that runs, and be told the answer**, with the words of a refusal. The id is in `ps`;
- have the node read a file as a transcript. Only what is a transcript in it goes to the hub, and nothing to who asked.

They could not answer a request of the session's own.

## Decision
**The node asks the system whose program has the other end of the connection, and hears its own user's alone.** On Linux `/proc/net/tcp` says it. On macOS the system shows a program the sockets of its own user's programs, so one that is not among those is not ours; that takes about a millisecond. What has an `Origin` or a `Sec-Fetch-Site`, which every browser sends and Claude Code does not, is refused too. This goes for the question tool on the same port.

What cannot be told is refused, as whoever holds many connections open could bring that about. Whether the system tells at all is tried at the start, on a connection of the node's own; where it does not, the node says so in its log and hears everybody, as before.

## Alternatives considered
- **A word of the node's own in each hook's address or header.** The hooks of sessions at a terminal are in `~/.claude/settings.json`, which home-manager writes into the Nix store, where every user reads it. A word taken from the environment is not there for a `claude` that is started without `saarthi run`. Sessions of before an upgrade, and people who merged the block by hand, would not have it, and would be shut out or let in as before.
- **A unix socket in a directory of the user's**, by a command with `curl`, as sandboxed sessions have it. It closes the next point too. It starts a program for each hook, and asks everybody to change their settings while the port stays for those who have not. It is what to do if the next point is to be closed.

## Consequences
- **Not closed: who answers when the node does not run.** Another user who takes the port in that time is sent what the hooks have, prompts and files among it, and can allow calls. The node does not start while they hold it, and says why. The guide says so.
- No hook, setting or session changes.
- A Claude Code run as another user on purpose, or by root, is not heard any more.
- Root can be anybody, and is not kept out by this.
