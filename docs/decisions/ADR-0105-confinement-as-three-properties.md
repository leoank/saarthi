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
- In both of the egress ones **the Nix daemon fetched from a host that is on no list**.

## Decision
**1. Three properties, named apart**, in the guide and wherever a profile is shown.

| Property | Keeps | By |
|---|---|---|
| no credential in reach | the accounts' tokens | the dummy and the API socket (ADR-0051), for every session under a hub account |
| bounds | the owner's files, keys, sockets and other sessions | `seatbelt`, `bubblewrap` |
| egress | data from leaving but to the hosts of a list | `network = "allowlist"` or `"none"` |

**2. One trait**, `Containment`, as in the plan's 6.1: `prepare`, `spawn`, `place`, `endpoints`, `network`, `stop`. Three
implementations:

- `host`: no bounds. The profile's `path` and `env` hold; its path lists are a warning at the start.
- `seatbelt`: through mxc, as now.
- `bubblewrap`: `bwrap` called directly, its arguments made from the same profile. No mxc on Linux. The program is started by the node
  itself with nothing between that could outlive it, in a pid namespace, with `--die-with-parent`, its environment by a
  descriptor and not in its arguments, where `ps` shows it.

**3. A state directory a session**: `<state_dir>/sessions/<id>/{claude,tmp,home}`, and it alone is granted. In it are its API socket and
its hook socket, `$SAARTHI_HOOK_SOCK`; the node takes what comes on a hook socket as that session's and refuses another id. The
node knows such a session by the process it started, not by the pid in claude's registry. A project's memory is one a
profile, as it is today, given to each session of that project. The old directory of a profile is still read, so its sessions
stay in history; one that is resumed gets its own.

**4. What is denied comes from one register** of every socket that the node and its helpers bind: a socket is bound through it, so none
is forgotten. It is needed where a list fails open, which is seatbelt with open egress. Elsewhere what is not granted is
not there.

**5. Egress is decided by rules.** A profile gains

```toml
network = "allowlist"                     # or "open", the default as today, or "none"
allow = ["github.com:443", "*.githubusercontent.com:443"]
audit = true                              # let all through, and tell what the list would have refused
```

decided by sandhi's `rules`, used as a library. The provider need not be listed, as its API goes by its own socket.

- **Linux, `allowlist`**: a network namespace whose only way out is a TUN that the node serves with sandhi's `tun` and `dns`, the
  internet being a backend of ours. The resolver is a peer of that backend, so each query passes our code: there a pattern is matched and
  a refused name is told, which sandhi has no way for itself.
- **Linux, `open`**: a namespace of its own by `pasta`, so that the machine's loopback and abstract sockets are out of reach.
- **macOS, `allowlist`**: egress denied but for a proxy of the node's on loopback, a port and a password a session, with CONNECT and plain
  HTTP decided by the same rules. git over ssh goes by a `ProxyCommand`, node by `NODE_USE_ENV_PROXY`; both are set.
- A refused flow is a notice on the session, one a host, and a line of `saarthi why`.

**6. The Nix daemon is not given under `allowlist`** unless the profile says `nix = true` (decided by the owner, 2026-12-25). Then the profile is shown as one whose list
Nix gets past: it holds programs to the list and does not keep data in. Under `open` the daemon is in reach as now.

**The threat model**, for the guide: with `open`, a guard rail against accidents. With `allowlist` without Nix, data leaves only by
the listed hosts' own channels: a push to GitHub, a paste on a listed site, another site behind the same front. None of it
withstands a kernel exploit; a VM behind the same trait is what would.

## Alternatives considered
- **mxc on Linux too**: one library for both. Its open egress needs slirp4netns and iptables, it cannot be given a namespace of ours, and it
  saves some 50 lines.
- **The forwarder to the proxy on Linux**: one proxy for both systems, no namespace to make, and a refusal has its port. It is less
  code, and node's `fetch`, plain ssh and whatever ignores the variables fail. It is what Linux gets if the TUN disappoints in use.
- **A config directory a profile**, as ADR-0038 chose: memory and caches shared for nothing, and siblings read each other's transcripts
  and spend each other's accounts.
- **The deny list as it is, with the holder added**: the next socket is forgotten as this one was.
- **Nix through a filter that refuses what fetches**: the daemon's protocol would have to be read, and on macOS a build has the network anyway.
  **A Nix store of the session's own**, its builds in the session's namespace, would close the hole on Linux; not tried.
- **Every connection's TLS opened**, to see what is sent: a certificate authority of ours in every session.

## Consequences
- Until it is built, the way out through the holder is open on every node with a seatbelt profile. A profile closes it today with
  `denied = ["~/.local/state/saarthi/shells.sock"]`.
- Every project of the owner's is a Nix project, so `allowlist` asks each profile which of the two it wants. A session without the daemon
  uses what is in the store and builds nothing.
- On macOS a process under `allowlist` cannot listen on loopback, so tests that start a server fail there. On Linux they work.
- On macOS `audit` sees only what honours the proxy. On Linux it sees every flow.
- `bwrap` and `pasta` are needed on a Linux node; the module brings them. Ubuntu closes user namespaces to programs that AppArmor does
  not know, and the sparks run it: whether a session can have a box there is to be tried first. Where not, the profile
  is refused with that reason.
- `home/` apart means that each session fetches its caches anew; a profile may name one as `readwrite`, and then its sessions share it.
- Under `allowlist` and `none` an SSH agent's socket is out of reach on macOS too unless its path is granted: a profile that is to push
  with the owner's keys has to say so in two places.
- sandhi is asked, not waited for, for host patterns, an identity for a host and word of what it refused.
- Not tried, and to be tried before the code that rests on it: whether claude follows a link to a memory outside its directory; the
  matching and telling in our resolver; `pasta` told to die with the node.
