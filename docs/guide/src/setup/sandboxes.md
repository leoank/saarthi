# Sandboxed sessions

A session that a client starts can run confined, under a *launch profile* (ADR-0038, ADR-0105): with
macOS's own sandbox, seatbelt, or on Linux in [bubblewrap](https://github.com/containers/bubblewrap).
It then sees its working directory, the Nix store and what the profile lists. The rest of your
home directory, your SSH keys and other sessions are out of its reach. Sessions you start yourself at a
terminal, with `saarthi run` or without, are not confined.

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
| sees your other programs | yes | their arguments **and their environment** | no |
| leaves programs running when it is killed | those that made a session of their own | the same | no |
| your own Claude Code: its login, `~/.claude.json`, its conversations | reaches them | the first two never; of `~/.claude` only what the profile names in it | the same |
| saarthi's own files and sockets | reaches them | does not, whatever the profile grants | the same |

In plain words:

- **With `network = "open"` a sandbox is a guard rail against accidents**: a wrong `rm`, a tool that looks where it
  should not, a session that reads another's. It does not keep your data in. What the session can read,
  it can send anywhere.
- **With `network = "none"` nothing leaves by the network**, but for what goes to the model with the conversation. With
  `nix = true` beside it that is no longer so: the Nix daemon downloads any address it is asked for, and an address can carry data.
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
network = "open"                                 # the default; or "none"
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
  works, as its requests go through the node. (`"allowlist"`, a list of hosts, is refused until it
  is built.) With `"none"` the sockets that `env` names are out of reach too unless `readwrite` has them.
- `nix` says whether the session reaches the Nix daemon, which `nix develop` needs: with `"open"` it does unless you write
  `nix = false`, and with `"none"` it does not unless you write `nix = true`.

A session runs under one of the hub's accounts, the one picked when it starts or the node's default, from
the [hub's Claude accounts](hub.md#claude-accounts). `token_file` names a token of the profile's own, for a session that
has none: then the node adds that one.

```console
$ claude setup-token        # in your own terminal; paste the token into a file
$ chmod 600 ~/.config/saarthi/claude-oauth-token
```

A `host` profile runs without a sandbox: its `path` goes before the login shell's `PATH` and its `env` is added; its
lists of paths mean nothing there, and the node says so in its log.

**A profile that this machine cannot hold to is refused**, with the reason in the node's log and at
each start under it, and never started with less: the other system's backend, `"allowlist"`, a limit on a `host` profile, a
Linux machine that lets nobody make a sandbox. The other profiles of the file work.

The app's *New session* offers the node's profiles under *Runs as*, with each one's
`description`; `saarthi ctl spawn ... --profile sandbox` does the same from a terminal. A
session started under a profile shows its name in the session list, its header and
History.

## Linux

`bubblewrap` needs three programs on the node's `PATH`: `bwrap`, `pasta` (of [passt](https://passt.top), for an open network) and `curl`,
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
| `network`, `nix` | | `"open"`, and the Nix daemon in reach, as before; on macOS IPv4 alone, as 0.29 let a session reach this machine's ports by an IPv6 spelling of 127.0.0.1 |
| `seatbelt` on Linux | the whole file was left out | that profile is refused |
