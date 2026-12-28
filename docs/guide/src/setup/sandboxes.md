# Sandboxed sessions

A session that a client starts can run confined, under a *launch profile* (ADR-0038, ADR-0105): with
macOS's own sandbox, seatbelt, or on Linux in [bubblewrap](https://github.com/containers/bubblewrap).
It then sees its working directory, the Nix store and what the profile lists. The rest of your
home directory, your SSH keys and other sessions are out of its reach. Sessions you start yourself at a
terminal, with `saarthi run` or without, are not confined. What a session on the host can do, and a repository in either, is on [the page before](trust.md).

## What a sandbox holds, and what it does not

Three things are kept apart, and a profile may have the one without the other:

| | Keeps | By |
|---|---|---|
| **No credential in reach** | the hub's Claude accounts | the node: Claude holds a dummy, and its requests go through the node and the hub, which add the token (ADR-0050, ADR-0051). So for every session under a hub account, sandboxed or not. The machine's own Claude login is another matter: a session on the host can read it, as any program of yours can, and one in a sandbox cannot |
| **Bounds** | your files, keys and programs, and other sessions | the profile's `backend` |
| **Egress** | data from leaving | the profile's `network` |

| A session in it | `host` | `seatbelt` | `bubblewrap` |
|---|---|---|---|
| reads and writes | all that you can | its working directory, a directory of its own, `readwrite`; reads `readonly`, the Nix store and the system | the same |
| reads other sessions' conversations | yes | no | no |
| reaches your other programs' sockets (a tmux server, Docker, an editor) | yes | only those that `env` or `readwrite` name | the same |
| reaches what listens on this machine's ports | yes | no, by none of the addresses its interfaces have | no by `localhost`; by another address of the machine's, as any other host of that network does |
| runs a TCP server, as a dev server or a test does | yes | **no, whatever its `network`**: `listen` is refused, on `localhost` too. One on a unix socket works | yes, on its own `localhost`, which nothing outside reaches. **Not on a port that its list has**: with `api.example.com:8443` on it, 8443 is taken |
| sees your other programs | yes | their arguments **and their environment** | no |
| leaves programs running when it is killed | those that made a session of their own | the same | no |
| your own Claude Code: its login, `~/.claude.json`, its conversations | reaches them | the first two never; of `~/.claude` only what the profile names in it | the same |
| saarthi's own files and sockets, [the machine's own](node.md#the-machines-own-socket) and other sessions' too | reaches them, **and so acts as you at the hub**, but for admin work | does not, whatever the profile grants | the same |
| calls the hub with `saarthi`, when that is on the profile's `path` | as [the session](../using/verbs.md#in-a-session), unless it goes round that as said above | as the session, and in no other way | the same |

In plain words:

- **With `network = "open"` a sandbox is a guard rail against accidents**: a wrong `rm`, a tool that looks where it
  should not, a session that reads another's. It does not keep your data in. What the session can read,
  it can send anywhere.
- **With `network = "none"` nothing leaves by the network**, but for what goes to the model with the conversation. With
  `nix = true` beside it that is no longer so: the Nix daemon downloads any address it is asked for, and an address can carry data.
- **With `network = "allowlist"` it reaches the hosts that you name**, and what it tries besides is refused and told. A host on the list is
  still a way out by whatever it lets its users store: see [what a list does not hold](#what-a-list-does-not-hold).
- **What it writes into the project, you run.** A build script, a git hook, an `.envrc` that a session left in
  its working directory has all your rights when you or a tool of yours starts it outside.
  Git runs what the project's `.git/config` and `.git/hooks` name, and an editor or `cargo build` what the project says. Look at what
  changed before you run it, those files too, which `git diff` does not show.
- **The Nix daemon builds outside the sandbox**, as its own users. If you are one of its `trusted-users`, whoever speaks to it
  as you may do anything on the machine: write `nix = false` for a session that you do not trust with that.
- **On macOS keep secrets out of the environment** of programs that run for long: the system shows it to
  every program of yours, and no sandbox can be told otherwise.
- **On macOS a sandbox has IPv4 alone**, as an IPv6 socket could reach this machine's own ports past the rule that closes them. A program that
  speaks IPv4 through IPv6 sockets, as Java does, has to be told (`-Djava.net.preferIPv4Stack=true`), and on a network that has only IPv6 a sandbox reaches no host.
- An agent's socket in `env` (`SSH_AUTH_SOCK`) lets the session use your keys, though not see them.
- **What it starts itself is held as it is, and is in its working directory or below it.** `saarthi start` and `fork` elsewhere are refused to it, by the real path: a session in another directory could write
  there. What `readwrite` names is not its working directory, not even the main checkout of the repository whose worktree it is in. Start such a session yourself.
- Sessions of a profile share the memory that Claude keeps of a project, so one can leave words there for the next.
- None of it withstands a hole in the system's kernel. That would take a virtual machine.

## A profile

The profiles live in a TOML file given with `--profiles`, or in the home-manager module's `profiles`:

```toml
[profiles.sandbox]
backend = "seatbelt"                             # on Linux "bubblewrap"
description = "Confined: the working directory, the nix store, git identity and the SSH agent"
state_dir = "~/.local/state/saarthi/sandbox"     # a directory for each of its sessions
token_file = "~/.config/saarthi/claude-oauth-token"   # optional, see below
path = ["~/.nix-profile/bin", "/etc/profiles/per-user/me/bin", "/run/current-system/sw/bin"]
readonly = ["/private/etc/profiles", "/private/var/run/current-system", "~/.nix-profile",
            "~/.local/state/nix/profiles", "~/.config/git", "~/.ssh/config", "~/.ssh/known_hosts"]
claude_files = ["CLAUDE.md", "skills", "commands", "agents"]
env = { GIT_CONFIG_GLOBAL = "~/.config/git/config", SSH_AUTH_SOCK = "~/.bitwarden-ssh-agent.sock" }
network = "open"                                 # the default; or "none", or "allowlist" with allow = [...]
```

- `state_dir` holds a directory for each session of the profile, `s/<id>/`, with its Claude
  config directory, its scratch and its home. A session sees its own and no other's; the
  memory Claude keeps of a project is shared by the profile's sessions there. History and
  resume find the transcripts, and a resumed session runs under the same profile. Keep the
  path short: a unix socket path may be at most about 100 characters, and a spawn under a
  longer one is refused.
- Each session's home is empty at first, so what it downloads is downloaded again in the next.
  A cache its sessions are to share goes into `readwrite`, with the variable that names it in
  `env`. Thirty days after a session was last there its home and scratch are deleted. Its
  conversation stays, so it is still in History, and can be resumed, with an empty home, and forked. So do not leave
  the only copy of anything in a session's home.
- `path` and `readonly` bring in your tools. The profile directories are links into the
  Nix store, which is always readable. On Linux what `path` names is readable by that, such as `/run/current-system/sw/bin` and
  `~/.nix-profile/bin`.
- `readwrite` and `denied` add and take away; what is denied is, however it was granted. A path is written
  whole, without `..`. On Linux name a directory in `denied` and not a file: a file that is replaced outside while the session
  runs, as many programs save one, is seen by it from then on.
- Your own `~/.claude` is not meant by a grant of your home, nor by naming it: name what in it the session is to have, such as
  `~/.claude/plugins`, or use `claude_files`. `.credentials.json` in it and `~/.claude.json`, which hold your login and the keys of your MCP
  servers, are out of reach however they are named.
- **On Linux the home itself cannot be granted**, nor a session started in it: a single file cannot be kept from a sandbox that has the
  directory around it, and `~/.claude.json` is one. The session is refused and the refusal names the file. Grant the directories in it. The same goes for the directory of a
  [local service](node.md#local-services)'s socket.
- `claude_files` links those entries of `~/.claude` into the session's config directory, so it
  follows your `CLAUDE.md` and has your skills.
- `env` adds variables. With `SSH_AUTH_SOCK` naming your agent's socket, the session can
  fetch and push with your keys; leave it out to keep it from pushing. An agent that only your `~/.ssh/config`
  names (`IdentityAgent`) goes into `readwrite`.
- `network` is `"open"`, every host but the machine itself, or `"none"`, no host at all: Claude still
  works, as its requests go through the node. `"allowlist"` is [a list of hosts](#a-list-of-hosts). With `"none"` and `"allowlist"` the sockets that `env` names are out of reach too unless `readwrite` has them.
- `nix` says whether the session reaches the Nix daemon, which `nix develop` needs: with `"open"` it does unless you write
  `nix = false`, and with `"none"` or `"allowlist"` it does not unless you write `nix = true`.

A session runs under one of the hub's accounts, the one picked when it starts or the node's default, from
the [hub's Claude accounts](hub.md#claude-accounts). `token_file` names a token of the profile's own, for a session that
has none: then the node adds that one.

```console
$ claude setup-token        # in your own terminal; paste the token into a file
$ chmod 600 ~/.config/saarthi/claude-oauth-token
```

### Pi

A session of [Pi](node.md#pi) can run under a profile like any other. **Under an account at [a server of your own](hub.md#a-model-of-your-own) it needs nothing more**: it has the server's models, by way of the hub, with any `network`, and the key is nowhere in the sandbox. On the machine's own login its requests go from the sandbox to its provider and not through the node, so **the key is in the sandbox**, where the session can read it.

- Name what it is to have of your `~/.pi/agent` in `pi_files`: `pi_files = ["auth.json", "models.json"]`; or give it a key in `env`, best one that you made for this and can take back. Nothing else of that directory is in its reach.
- **A session for which the profile names too little says so**, at its start or in its first turn: that the login or the model is the machine's own, and that this sandbox does not have it. <!-- crates/node/tests/boxes_pi.rs -->
- **A model that the machine itself serves** (`http://127.0.0.1:…`, Ollama or the like) is out of reach of every sandbox, whatever the profile names. Start such a session without one.
- With `network = "allowlist"` the provider goes on the list, as `api.openai.com:443`. With `"none"` it reaches no model.
- `pi` has to be on the profile's `path`.
- It has no tool to ask you a question, and asks in its messages, as Claude does there.

### Codex

A session of [Codex](node.md#codex) runs under a sandboxed profile and nowhere else. Its requests go from the sandbox to OpenAI.

- **Its API key is not in the sandbox's files.** saarthi reads it from your `~/.codex/auth.json` and hands it to Codex as it starts. A command of the session does not find it, and no profile can give it that file. On Linux a machine with `kernel.yama.ptrace_scope` at 0 lets one program of yours read the memory of another, and there a command that you allow
  could read the key; the session says so. Set it to 1.
- Name what it is to have of your `~/.codex` in `codex_files`: `codex_files = ["config.toml"]`, for a provider of your own or servers. How it asks is not for that file to say, nor which folders you trust: here none is. A server of yours that calls a tool read-only is not asked about.
- Its own directory in the sandbox is cleared at each start but for the conversation.
- With `network = "allowlist"` put `api.openai.com:443` on the list. With `"none"` it reaches no model.
- `codex` has to be on the profile's `path`.

A `host` profile runs without a sandbox: its `path` goes before the login shell's `PATH` and its `env` is added; its
lists of paths mean nothing there, and the node says so in its log.

**A profile that this machine cannot hold to is refused**, with the reason in the node's log and at
each start under it, and never started with less: the other system's backend, an entry of a list that cannot be read, a limit on a `host` profile, a
Linux machine that lets nobody make a sandbox. The other profiles of the file work.

The app's *New session* offers the node's profiles under *Runs as*, with each one's
`description`; `saarthi ctl spawn ... --profile sandbox` does the same from a terminal. A
session started under a profile shows its name in the session list, its header and
History.

## A list of hosts

```toml
[profiles.listed]
backend = "seatbelt"                             # on Linux "bubblewrap"; the rest is the same
description = "Confined, with GitHub, crates.io and our API"
state_dir = "~/.local/state/saarthi/listed"
path = ["~/.nix-profile/bin", "/run/current-system/sw/bin"]
network = "allowlist"
allow = ["github", "cargo", "api.example.com:443", "*.docs.example.com:443"]
audit = true                                     # at first: let all through, and tell what the list would refuse
```

An entry of `allow` is one of

- **a host with its port**, `api.example.com:443`. The name alone is meant, not those below it.
- **the names below one**, `*.example.com:443`, and not `example.com` itself. **A session can write data into such a name**, `the-secret.example.com`, and to look it up asks the name's own DNS server, which then has
  it. So write a pattern only for a domain whose owner you would trust with what the session reads, and rather name the hosts.
- **an address, or a range of them**, `192.168.1.20:5432`, `10.0.0.0/8:22`, `[2001:db8::1]:443`.
- **a word for the hosts of a usual tool**:

  | | |
  |---|---|
  | `github` | `github.com:443`, `github.com:22`, `api.github.com:443`, `codeload.github.com:443`, and `raw`, `objects` and `release-assets` of `githubusercontent.com:443` |
  | `cargo` | `index.crates.io:443`, `static.crates.io:443` |
  | `npm` | `registry.npmjs.org:443` |
  | `pypi` | `pypi.org:443`, `files.pythonhosted.org:443` |
  | `nix` | `cache.nixos.org:443`, `channels.nixos.org:443`, `releases.nixos.org:443`. For programs that fetch from there themselves: the Nix daemon is outside the sandbox and is held to no list, so it needs `nix = true` |

None of these words brings a pattern.

Claude's own requests need no entry: they go through the node. What claude fetches beside them, as its updates and the pages that its *WebFetch* reads, does.

**Some addresses are closed whatever the name that leads there.** This machine, by any of its addresses, and link-local ones, where clouds keep a machine's credentials,
are closed always. So is a private network, your tailnet among them, unless the list has the *address* beside the name: with `db.lan:5432` alone the refusal says what to add,
`"192.168.1.20:5432"`. Else whoever runs the name of a listed host could point it into your network.

**What is refused is told.** The session shows a notice, once for each host and for 20 of them at most, and the program gets an error. `saarthi why` on the machine where the session runs says of each connection
which entry let it through, or why not:

```console
$ saarthi why                # the last sandboxed session with a list here; or: saarthi why <the beginning of its id>
s_4f1c…  listed  /Users/me/workspace/app
refused       telemetry.example.net:443     3x  it is not on this profile's list
allowed       github.com:443               12x  by github: github.com:443
$ saarthi connect laptop saarthi why        # of another machine
```

**To find out what a list needs**, begin with `audit = true`: nothing is refused but this machine's own addresses, and `saarthi why` shows what would be. An audit holds nothing back, and
the Nix daemon is in reach as with `"open"`. Take the line out once the list is right.

**On macOS** the session's one way out is a proxy of the node's, with a password of the session's own. `http_proxy`, `https_proxy` and their like name it, and git's ssh is told of it, so curl, git, cargo, npm, pip, claude and most others work as they are.
What does not work, or not without a word:

- a program that ignores these variables, ssh called by itself among them, reaches nothing and is not told of in `saarthi why`, in an audit either: there it goes out by itself.
  For ssh: `ssh -o "ProxyCommand=saarthi-node reach %h %p" …`, which is what `GIT_SSH_COMMAND` says for git. A profile whose `env` has a `GIT_SSH_COMMAND` keeps its own.
- UDP, and with it QUIC. Names are not looked up in the sandbox at all.

Two things to know there. One session can read another's proxy password, as macOS shows every program's environment; it gains nothing by it, as it can dial its own proxy's port alone. And a program that a session left behind lives on when the session is over
([see above](#what-a-sandbox-holds-and-what-it-does-not)), with the rule that lets it dial that one port of `localhost`: its proxy is gone then, but whatever program of yours comes to listen on that port later is in its reach.

**On Linux** the session's `localhost` and every other address are its own, and the node waits there on each port that the list has. Nothing has to be told of it, so every program that speaks TCP works,
ssh too, and `saarthi why` has everything that was tried, in an audit as well. A listed name has an address of `198.18.0.0/15` in there, which means nothing outside. What does not work:

- **a server of the session's own on a port above 1023 that the list has**, for any host: that port is taken, on `localhost` too.
- UDP, and with it QUIC; programs go on by TCP.
- an IPv6 address that is dialled as such, and nothing tells of that one. A name that leads to one works.
- more than 64 different ports in one list, or 4096 names in one session.

### What a list does not hold

- **What a listed host lets its users do.** With `github` a session can push to any repository that it has a key or a token for, and open a gist. It can send what it read there. Keep keys
  and tokens out of the profile that it does not need.
- **Who else is behind the same address.** The node looks at the name that an encrypted connection asks for first, and ends it when that name is not on the list. It does not open the connection, so a large front (a CDN) that serves other sites under a
  listed name can be asked for them inside. An unencrypted connection (port 80) is not looked into at all.
- **A name below a pattern**, which carries data to that domain's DNS server, as said above.
- **What the Nix daemon fetches**, with `nix = true`.
- **What Claude's API fetches for a request.** The API offers to load a picture, a document or an MCP server by its address, from Anthropic's side: such an address leaves with the session's own requests, which go through the node past the list, and it can carry data.
  We have not tried whether it does so for a subscription.
- **What goes to the model**: the conversation, and so everything that was read into it.

## Linux

`bubblewrap` needs three programs on the node's `PATH`: `bwrap`, `pasta` (of [passt](https://passt.top), for an open network and an audit) and `curl`,
which has to be in `/usr` or the Nix store. The home-manager module brings them when a profile names the backend. The session has its
own network, processes and `/tmp`; what is not granted is not there at all, and when it ends, or the node does, so does everything it started.

It also needs user namespaces, which a machine may not allow. The node tries at its start and says what to change:

- `user.max_user_namespaces = 0` or `kernel.unprivileged_userns_clone = 0`: set them with `sysctl`, as root.
- **Ubuntu** from 23.10 allows them only to programs that AppArmor knows. Either use Ubuntu's own `bubblewrap` and `passt`, or tell it of the
  one that the node has. As root, in `/etc/apparmor.d/saarthi-bwrap`, then `apparmor_parser -r` on it:

  ```text
  abi <abi/4.0>,
  include <tunables/global>
  profile saarthi-bwrap /nix/store/*-bubblewrap-*/bin/bwrap flags=(unconfined) {
    userns,
  }
  ```

  This has not been tried on such a machine yet.

Restart the node after either.

## From 0.29 and before

### Before you switch

A sandboxed profile of 0.29 whose paths are written whole is not refused on macOS. There is no command yet that only checks a profiles
file; a second node of the new build, with everything of its own and no hub, says the same and leaves the running one alone. The
file is the one after `--profiles` in the command of the running node:

```console
$ T=$(mktemp -d /tmp/s.XXXX)
$ saarthi-node serve --state-dir $T/st --claude-dir $T/claude --wrapper-socket $T/w.sock \
    --hook-addr 127.0.0.1:0 --profiles <file>        # Ctrl-C once it says "node serving"
```

A line `launch profile refused` is a profile that no session starts under. A warning after a profile's line is something in it that comes to nothing.

**Refused when the node starts**, and at each start under the profile, which then begins with *the launch profile … is refused on this node:*

| In the profile | The node says | Write |
|---|---|---|
| a path in `state_dir`, `readonly`, `readwrite` or `denied` that has `..` in it or does not begin with `/` or `~/` | *~/a/../b: write the whole path, without ..* | the path itself. 0.29 refused `..` when a session started, and passed a relative path over |
| `backend = "seatbelt"` on Linux | *seatbelt runs only on macOS; on Linux it is bubblewrap* | `backend = "bubblewrap"`, and the paths as they are on Linux |
| `backend = "bubblewrap"` where no sandbox can be made | what is missing or which setting to change | see [Linux](#linux) |

**Refused when a session starts**, for where it starts or for what is granted together:

| | The node says | Do |
|---|---|---|
| a session in saarthi's own directories | *… is saarthi's own (…) and kept from every sandbox: start the session elsewhere* | start it in a project |
| a session in `~/.claude` | *… has every conversation in it and is kept from every sandbox: start the session elsewhere* | the same, or start it in a directory in it |
| on Linux a grant of the home, or a session in it, or a grant of any directory with a file directly in it that is kept: `~/.claude.json`, a `token_file`, a local service's socket | *… is not for a sandbox, and lies in …, which this one is given: on Linux a single file cannot be kept from it. Give it the directories there that it is to have, and not the one around them* | name the directories. On macOS such a grant holds, without what is kept |

**Not refused, and other than before**, is the rest of this table. The first thing to be noticed is that each session begins with an empty
home, so `nix develop` and package managers download again. To go on with the caches that a profile's sessions had, of which there is one copy:

```toml
readwrite = ["~/.local/state/saarthi/sandbox/home/.cache"]
env = { XDG_CACHE_HOME = "~/.local/state/saarthi/sandbox/home/.cache" }     # with what is there already
```

### Option by option

What a profile written for 0.29 means now, option by option. Nothing that was closed is open.

| | 0.29 | Now |
|---|---|---|
| `state_dir` | one config directory, scratch and home for all its sessions | one for each. The old sessions stay in History, and one that you resume is moved to its own. A `settings.json`, `.claude.json` or anything else that you put into the shared `claude/` by hand is not read any more (name it in `claude_files`, from `~/.claude`), and the caches of the shared `home/` are fetched again |
| `readonly`, `readwrite` | as written | the same, but for what is saarthi's own (its state directory, `~/.config/saarthi`, where it listens) and your own login and `~/.claude` but for what is named in it. That stays shut |
| `denied` | as written; a denied socket could be reached by moving a directory above it, and what a link led to was not denied | holds against both. `denied = ["~/.local/state/saarthi/shells.sock"]` is no longer needed |
| `env` | variables | the same, and the sockets that it names are the ones the session may use. A directory in `state_dir` that it names has to be in `readwrite` too, since `state_dir` is no longer open whole |
| sockets of other programs | every one that was not denied | none but those that `env` or `readwrite` name, and the Nix daemon's |
| terminals | those of all your windows could be opened | only one that the session made |
| `path`, `env` of a `host` profile | ignored | used |
| `network`, `allow`, `audit`, `nix` | | `"open"`, and the Nix daemon in reach, as before; on macOS IPv4 alone, as 0.29 let a session reach this machine's ports by an IPv6 spelling of 127.0.0.1 |
| `seatbelt` on Linux | the whole file was left out | that profile is refused |
