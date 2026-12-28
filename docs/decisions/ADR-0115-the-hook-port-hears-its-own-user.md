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
**The node asks the system whose program has the other end of the connection, and hears its own user's alone.** On Linux `sock_diag(7)` says it. On macOS the list that `netstat` reads does, in a third of a millisecond. What has an `Origin` or a `Sec-Fetch-Site`, which every browser sends and Claude Code does not, is refused too. This goes for the question tool on the same port.

**It is looked up as a connection is taken**, once for each, before anything is read, by a thread that does nothing else. And the server hears of the end of a connection a second late: it drops what it has not answered when that comes, even what it has not begun with. What a hook says is taken in apart from its request, as that second is over before its turn comes on a busy machine. Looked up with the request, as this was built first, a program that posts and goes was not heard: 0 of 200.

**On Linux the look has to come soon.** Once the node's end has acknowledged that the program is gone, which waits 40 ms, the kernel keeps a remainder that has no user, and says 0 of it; before 6.17 it says that at once. To look again later helps nobody. So Linux is asked for the one connection (`NETLINK_SOCK_DIAG`), which finds it without reading a list, and `/proc/net/tcp` is read only where that is not answered. macOS keeps the user as long as the connection, and is asked beside the accepting of others, whom its list would keep waiting.

What cannot be told is refused, as whoever holds many connections open could bring that about. Whether the system tells at all is tried at the start, on a connection of the node's own; where it does not, the node says so in its log and hears everybody, as before.

## Alternatives considered
- **A word of the node's own in each hook's address or header.** The hooks of sessions at a terminal are in `~/.claude/settings.json`, which home-manager writes into the Nix store, where every user reads it. A word taken from the environment is not there for a `claude` that is started without `saarthi run`. Sessions of before an upgrade, and people who merged the block by hand, would not have it, and would be shut out or let in as before.
- **A unix socket in a directory of the user's**, by a command with `curl`, as sandboxed sessions have it. It closes the next point too. It starts a program for each hook, and asks everybody to change their settings while the port stays for those who have not. It is what to do if the next point is to be closed.

- **On macOS `proc_pidfdinfo`**, which is in a public header: it knows the sockets of programs that run, and not of one that is gone. The list that we read is in none, so a system may come to have another; the try at the start finds that out.

## Consequences
- **A program that stays for its answer is always told, whatever the load. One that is gone may be lost on Linux**: before 6.17 some are, 958 and 599 of 3000 in a storm on 6.12, and since then those of a moment in which the machine stalls for 40 ms, none of 6000. The log says of them that they were lost, and of nobody that is the user's own that they were another's. That is a hook that was killed or that gave up: Claude Code waits for the answer, for a `SessionEnd` 1.5 seconds. The end of a session is seen without it, by its own process or, every two seconds, by the registry and its pid; what stays as live is one that no scan saw, which lived for less than that.
- A request whose asker is gone is let go one second later than before.
- **Not closed: who answers when the node does not run.** Another user who takes the port in that time is sent what the hooks have, prompts and files among it, and can allow calls. The node does not start while they hold it, and says why. The guide says so.
- No hook, setting or session changes.
- A Claude Code run as another user on purpose, or by root, is not heard any more.
- Root can be anybody, and is not kept out by this.

## Amended 2026-12-28: a system that does not tell of other programs (proposed)
On a Mac with macOS 27.3.1 the node refused every hook. That system gives some programs the whole list and others their own connections alone, by how they were started; the rule is not known ([[EXP-20261228-r1475x]]). The node was given its own, and so its trial at the start, on a connection of its own, had passed.

- **Where the list on a Mac has no such connection, each program of this user is asked for its sockets** (`proc_pidfdinfo`, of a public header). It is `Ours` only if one of them has that very end open. What is found nowhere stays refused, so a stranger gets in by nothing that he can bring about. It takes 3 ms for 550 programs. Tried on that Mac: 40 of 40 that wait were let in. A socket that was reset counts for nothing, though its program has it open still: another may have its port by now.
- **On a Mac one thread looks, for all at once that came since its last look.** With a look for each, at once, one stranger who made connections as fast as he could had 12.6 of 14 cores busy and kept a hook waiting for 191 ms, half of the time; it is 3 ms now, with 30 times as many connections taken (a debug build, 550 programs, a list played as empty).
- The list still goes first, as it knows whose a connection was whose program is gone. **By libproc alone such a hook is lost**: 40 of 40 there that posted and went at once. Claude Code waits for its answers over one connection, so it would have to be killed within milliseconds of making it; the end of its session is then seen by its process or by the registry, as above.
- **The node tries a connection of another program too**, `/usr/bin/curl`, which every Mac has, and says in its log when it is told nothing of that. It looks for the sockets of that very `curl`, so whoever connects beside it has no part in what is said, and runs it without the person's `~/.curlrc`. It opens nothing then: where the system tells of nothing at all everybody is heard, as before, but here a stranger could spoil the trial and have the port opened. Linux says it of every program alike, and is tried with the node's own.
- A refusal that nobody can explain says that, and no longer that the program was gone.
