# ADR-0105: Confinement is three properties, each session has its own box behind one trait, and egress is decided by rules

Status: proposed
Date: 2026-12-25
Supersedes: ADR-0017
Amends: ADR-0038, ADR-0050

## Context
A sandbox today is seatbelt on the one Mac, with open egress and one state directory a profile. The Linux nodes have none. The
owner wants a guard against accidents and stray access on both systems, and against data leaving (`docs/cleanup-plan.md`,
section 6). Five experiments asked what holds:

- [[EXP-20261225-bey1k7]]: **a session in the sandbox gets out of it through the shell holder's socket**, which nobody put on the list
  of denied paths. It uses its siblings' API sockets too. A command hook's shell sees the session's environment.
- [[EXP-20261225-bey1ps]]: `bwrap` called directly and mxc's bubblewrap backend both run a session and hide the home. With a pid
  namespace a kill leaves nothing, and claude's registry entry says pid 2. With the host's network the machine's
  loopback and abstract sockets are in reach.
- [[EXP-20261225-bey2j1]]: a TUN served by sandhi, as it is, closes egress to a list, and every program tried works without a setting. A
  forwarder to a proxy does too, for programs that honour the proxy variables.
- [[EXP-20261225-bey2yb]]: on macOS seatbelt with a proxy closes it, and most programs honour the proxy.
- [[EXP-20261225-bey3n3]]: a directory a session keeps history and both resumes, and finding a thousand takes 22 ms.
- While it was built: [[EXP-20261225-n6ffnc]], any program that listens on a socket is the shell holder's way out again, and what is denied is reached by moving a
  directory above it; [[EXP-20261225-n6fjn9]], claude uses a memory through a link; [[EXP-20261225-n6fpkk]], `pasta` joins a box that waits and goes with it.
- In both of the egress ones **the Nix daemon fetched from a host that is on no list**.
- When the list was built: [[EXP-20261226-7bbc2e]], on Linux the node's own sockets in the box's network namespace can be its only way out; no TUN, every program works
  unset, and what is refused is seen. [[EXP-20261226-7c7rvj]], on macOS no rule tells a session's own server on loopback from another's.

## Decision
**1. Three properties, named apart**, in the guide and wherever a profile is shown.

| Property | Keeps | By |
|---|---|---|
| no credential in reach | the accounts' tokens | the dummy and the API socket (ADR-0051), for every session under a hub account |
| bounds | the owner's files, keys, sockets and other sessions | `seatbelt`, `bubblewrap` |
| egress | data from leaving but to the hosts of a list | `network = "allowlist"` or `"none"` |

**2. One trait**, `Containment`, with one method, `spawn`: what a session may do is made once, by the same code for all, as a list of rules on
paths, an environment and a kind of network (`Prepared`), and a backend turns that into its own. The rest of the plan's 6.1 (`place`, `endpoints`, `network`, `stop`) would be the same in
all three, so it waits for a backend in which a path or a socket is another inside. Three implementations:

- `host`: no bounds. The profile's `path` and `env` hold; its path lists are a warning at the start.
- `seatbelt`: started by mxc, as now, **with a profile whose text is ours** (`profile_override`). mxc's own puts what is denied last, so a session's directory
  cannot be allowed inside one that its siblings are denied, and it leaves every unix socket that nobody named in reach: a tmux server of
  the user's starts a program outside as the shell holder did ([[EXP-20261225-n6ffnc]]). Ours refuses every socket but those under what may be written, the
  resolver's, the Nix daemon's and those that the profile's `env` names, and opens no terminal but one made inside. It has IPv4 alone, as an IPv6 socket reached this
  machine's ports by `::ffff:127.0.0.1` ([[EXP-20261225-rwyvtp]]).
- `bubblewrap`: `bwrap` called directly, its arguments made from the same profile. No mxc on Linux. The program is started by the node
  itself with nothing between that could outlive it, in a pid namespace, with `--die-with-parent`, its environment by a
  descriptor and not in its arguments, where `ps` shows it. `--die-with-parent` means the *thread* that started it, so the node keeps one for that ([[EXP-20261225-n6fpkk]]).
  A link that lies where the session may write grants no more than it has already, as the session could have made it.

**3. A state directory a session**: `<state_dir>/s/<id>/{claude,tmp,home}`, and it alone is granted. `<id>` is 16 digits of the session's, and `s` is short, as `$TMPDIR` and the
sockets are in it and a socket's path has 103 bytes on macOS; so no `state_dir` that worked in 0.29 is too long now. In it are its API socket and
its hook socket, `$SAARTHI_HOOK_SOCK`, and since 2026-12-26 the one by which it calls the hub, `$SAARTHI_SOCKET` (ADR-0110, 4); the node takes what comes on a hook socket as that session's and refuses another id, and follows a file that a hook names only in
that directory. The node knows such a session by the process it started, and does not read claude's registry there at all. A project's memory is one a
profile, where it is today (`<state_dir>/claude/projects/<project>/memory`), and that directory alone of the old one is given to each session of that project, with a link to it in its own ([[EXP-20261225-n6fjn9]]). Which project that is the session does not say (2026-12-27): a repository's `.git` and a transcript are files it may
write, so its directory is the one the node wrote down, and a repository counts when it knows of that worktree itself.
The old directory of a profile is still read, so its sessions stay in history; one that is resumed is moved to its own.

What the node reads there it opens first, and then looks where the open file lies: a name that was looked at can be another file by then, as a link put in its place, or a name with `..` past a directory that is made only later. A file that a
session names as the output of a shell of its is read only there too. A file with a second name is not read, as nobody can say whose it is; nor is a pipe or a device. This holds for its transcript, its agents' lines and
their small files, the output of its shells and what a hook of it names; and for the memory that its profile's sessions share, which a fork carries and is written the same way.

Nor is what a session writes of itself taken for true. The directory that it was started in, and under which profile, is written beside its own, and it goes on there, whatever its transcript or a
hook says; else it could have itself resumed with another project to write in. A transcript that does not have its session's name is nobody's.

A session may put anything in its directory, a link to elsewhere too, and the node, which is not confined, writes there at the next start. So each thing that the node does in it is checked to
stay in it, and one that made a link of the directory itself, or of the three in it, is not started again.

**4. What is kept from every box comes from one register** (`containment/kept.rs`), **of directories and not of sockets**: the node's state directory, the user's configuration of saarthi, where
the wrappers, the API proxies and the shell holder listen, every profile's state directory, and the files that hold a token. It holds whatever a profile grants, the home itself too.
In it are also the files with the user's own login, and the harness's directory in the home with every conversation. Of that a profile has what it names in it, as `claude_files` does: to grant the home, or `~/.claude`
whole, does not say that other sessions' words are meant. On Linux a file cannot be kept, as the mount over it goes when it is replaced, which Claude Code does with its login ([[EXP-20261225-rwyvtp]]):
a session whose grants show the directory of one is refused, the home itself among them (the owner, 2026-12-25: where the sockets cannot be guarded, the session is refused).
A test starts a node, asks the system which sockets it has bound, and tries each from inside, so one that is added elsewhere fails it.
Neither a denied socket nor a denied directory holds by itself: a directory above it is moved, when the profile may write there, and what was denied lies in the open, for the next session at the latest. So the directories above what
a rule names cannot be renamed: on macOS by a rule for each, on Linux as each is mounted on itself. Nor can a directory be cloned there on macOS, as one call (`clonefile`) copies all that is in it past
every rule; this was found after the experiment, by a probe of its rules. This takes the place of ADR-0109's refusal of a profile that may write above the
state directory.

**5. Egress is decided by rules.** A profile gains

```toml
network = "allowlist"                     # or "open", the default as today, or "none"
allow = ["github.com:443", "*.docs.example.com:443"]
audit = true                              # let all through, and tell what the list would have refused
```

The provider need not be listed, as its API goes by its own socket. `allow` also takes `github`, `cargo`, `npm`, `pypi` and `nix`, each a short list that the guide spells out.

**The rules, the dialling and the telling are one piece of code** (`egress::Way`), whichever way a connection comes in:

- *Rules* (`egress/rules.rs`): a name, the names below one, or a range of addresses, each with its port. Every host has one spelling here; another (`0x7f.1`, `2130706433`) is refused.
- *Dialling*: the node looks the name up, checks each address, and dials the very one that it checked, so a name that changes its address between two lookups gains nothing. This machine, link-local and
  multicast addresses are closed always; private ones, a tailnet's among them, unless the list has the *address* too, as a name alone says nothing of who
  answers it. The first bytes of a TLS connection say which host it asks for, and one that is not on the list ends it.
- *Telling* (`egress/log.rs`): a refusal is a notice on the session, one a host and 20 at most, and a line of `saarthi why`, read from a file of the node's own.

**This is the seam, and there is no other**: a way in gives `Way` the host and port as the program had them, and a stream. There are two.

- **Linux, `allowlist`**: a network namespace with nothing in it but sockets of the node's (`egress/inside.rs`). Every address there is the box's own by one route, and the node listens on each port of the list at all of them, before
  anything runs. A resolver of the node's gives each listed name an address of 198.18.0.0/15, so the address that is dialled says which name is meant. A packet socket sees what is tried besides. The box has no right over its
  namespace, so it can change none of this. The way to make it is a process of the node's that enters the two namespaces, makes the sockets and hands them back.
  With `audit` the box has an open network by `pasta` and the packet socket looks on.
- **Linux, `open`**: a namespace of its own, which `pasta` joins from beside while the box waits, so that the machine's loopback and abstract sockets are out of reach. It
  goes when the namespace does. The machine's other addresses, as on a tailnet, are dialled as any host's.
- **macOS, `allowlist`**: egress denied but for a proxy of the node's on loopback, a port and a password a session, with CONNECT and plain
  HTTP decided by the same rules. git over ssh goes by a `ProxyCommand`, node by `NODE_USE_ENV_PROXY`; both are set.

**Without sandhi, for now.** The plan and this record's first form had sandhi's `tun`, `dns` and `rules` as libraries. Its rules know no names, only addresses and identities, so the names, the patterns, the refusals and the
looking up were ours in any case; it has no licence yet; and what was left, the TUN, turned out not to be needed. Asked, the owner said (2026-12-26): *"yes without sandhi if it works. I am actively working on sandhi, and when
I'll do a next pass on confinement, I'll think about integration with sandhi then."* What an integration would replace is `egress/inside.rs`, the way in on Linux, and nothing of the rules, the
refusals, `why` or macOS. What it would bring: UDP, any port without a socket for each, and hosts by their identity.

**6. The Nix daemon is not given under `allowlist` or `none`**, as it would fetch for either, unless the profile says `nix = true` (decided by the owner, 2026-12-25). Then the profile is shown as one whose list
Nix gets past: it holds programs to the list and does not keep data in. Under `open` the daemon is in reach as now, but with `nix = false`. A node says of each profile
its `network` and whether it has the daemon (`LaunchProfile`), so that a client can show it.

**A profile that a node cannot hold to is refused by its name**, with what to write instead, and the file's others are offered: a backend that is another system's, limits on the
host. It is refused at each start, a resume's too, and never started with less.

**The threat model**, for the guide: with `open`, a guard rail against accidents. With `allowlist` without Nix, data leaves only by
the listed hosts' own channels: a push to GitHub, a paste on a listed site, another site behind the same front. None of it
withstands a kernel exploit; a VM behind the same trait is what would.

## Alternatives considered
- **mxc on Linux too**: one library for both. Its open egress needs slirp4netns and iptables, it cannot be given a namespace of ours, and it
  saves some 50 lines.
- **A TUN on Linux**, by sandhi or another user-space TCP stack: see rule 5. It would carry UDP too, and QUIC with it, whose TLS we could not read the name of.
- **A few ports named by the profile for a server on macOS**: such a port is open to the machine's network as well ([[EXP-20261226-7c7rvj]]). Not built; asked of the owner.
- **The forwarder to the proxy on Linux**: one proxy for both systems, no namespace to make, and a refusal has its port. It is less
  code, and node's `fetch`, plain ssh and whatever ignores the variables fail.
- **A config directory a profile**, as ADR-0038 chose: memory and caches shared for nothing, and siblings read each other's transcripts
  and spend each other's accounts.
- **The deny list as it is, with the holder added**: the next socket is forgotten as this one was.
- **Nix through a filter that refuses what fetches**: the daemon's protocol would have to be read, and on macOS a build has the network anyway.
  **A Nix store of the session's own**, its builds in the session's namespace, would close the hole on Linux; not tried.
- **Every connection's TLS opened**, to see what is sent: a certificate authority of ours in every session.

## Consequences
- In 0.29 the way out through the holder is open on every node with a seatbelt profile. A profile closes it there with
  `denied = ["~/.local/state/saarthi/shells.sock"]`.
- Every project of the owner's is a Nix project, so `allowlist` asks each profile which of the two it wants. A session without the daemon
  uses what is in the store and builds nothing.
- On macOS a session cannot listen on loopback, so tests that start a server fail there, under `allowlist` and `none` and, as it turned out, under `open` as well. On Linux they work, but for a server on a port that is on
  the list: the node has it.
- On Linux what is on the list is reached by TCP alone, and by IPv6 only where the name leads to it: a program that dials an IPv6 address itself is refused, unseen.
- On macOS `audit` sees only what honours the proxy. On Linux it sees every connection, and takes its name from the last answer that the resolver gave for that address.
- **A pattern lets data out by the names themselves**: the node looks `<data>.example.com` up, and that domain's DNS server hears it. No short word brings a pattern, and the guide says it beside the pattern. A bound on how many names a session may ask for under one, or on their length,
  was weighed and left out: a key or a token fits into one name of a usual length, so it would keep nothing in, and it would break the hosts that patterns are for, as those of a CDN are many and have long names.
- Claude's API offers to fetch addresses for a request (pictures, documents, MCP servers). Those go out from Anthropic, past the list. The node does not read requests, so it is said in the guide and not held.
- On macOS a program that left its session's process group keeps the rule for its proxy's port after the session. To hold the port closed for as long would take a descriptor for each session that ever was, and end with the node's process; so it is said and not held.
- A listed host is a way out for data by whatever it lets its users store: a push, a gist, an upload. Nor does the name in the TLS bind a front that serves many sites to one of them.
- `bwrap`, `pasta` and a `curl` for the hooks are needed on a Linux node; the module brings them, after what is on the `PATH`. The node makes an empty box at its start and refuses the profile where that
  fails, with what to set. Ubuntu closes user namespaces to programs that AppArmor does not know, and the sparks run it: there it takes a profile for `bwrap`, which root installs. Not tried on one yet.
- The Nix daemon builds outside the box, on both systems. To one of its trusted users it does anything as root: under `open` a profile that is to hold against more than accidents says `nix = false`.
- On macOS a box reads the arguments and the environment of the user's other programs, which nothing can keep back ([[EXP-20261225-n6ffnc]]).
- `home/` apart means that each session fetches its caches anew; a profile may name one as `readwrite`, and then its sessions share it. Thirty days after a session was last there its `home/` and
  `tmp/` are deleted, and `claude/` stays for history, a resume and a fork (decided by the owner, 2026-12-25). What is deleted is what a session made, by a node that is not confined: only what the node wrote down as a session's, moved first
  by descriptors to where no session writes, so that a link put there at any moment leads nowhere.
- A `settings.json` or a `.claude.json` that somebody put into a profile's one directory by hand is no longer read. `claude_files` brings one from `~/.claude`.
- A fork in the same profile is in another config directory than its source. Its paths are moved as in a fork to another place, so claude leaves out what it thought and
  reads the conversation without its cache, once.
- Under `allowlist` and `none` an SSH agent's socket is out of reach on macOS too unless its path is granted: a profile that is to push
  with the owner's keys has to say so in two places.
