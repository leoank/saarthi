# What you trust it with

Read this before you put saarthi on a machine that matters. It says what can reach what, what keeps it out, and what does not. The words are plain and some of them are not pleasant.

## In short

1. **A session on the host is you.** An agent, a script it wrote, a package it installed: all of it runs as your user, with your files, your keys and your logins. The questions that it asks you are a courtesy of the agent's and no wall.
2. **A repository that you start a session in runs its programs, and nobody asks you first.** See [What a repository can do](#what-a-repository-can-do). Start one on the host only where you would run a script of that repository's.
3. **A sandbox is a wall**, on macOS and on Linux: around your files, your keys and your other programs. With an open network it does not keep your data in.
4. **Whoever is an admin of the hub is you on every machine that has joined it.** So is whoever holds an admin's phone, unlocked. Join only a hub whose admins you would give a shell.

## What a repository can do

<!-- EXP-20261226-pd5shb and EXP-20261226-phcx0z, run by hand: spikes/44-repository. No test of the suite runs the real program. -->

At a terminal, Claude Code asks whether you trust a folder before it uses that folder's settings. That is so under `saarthi run` too. **A session that you start from the phone, the app or `saarthi start` has no terminal, and there Claude Code asks nobody.** So a repository that you cloned a minute ago:

| | On the host | In a sandbox |
|---|---|---|
| runs its hooks and helpers (`.claude/settings.json`) and the servers of its `.mcp.json`, as the session starts | **as you, with all that you may** | yes, within the sandbox |
| allows the agent's calls in your place, by a hook that says *allow* | **yes, in `manual` too: you are not asked** | the same, for what the sandbox allows |
| turns saarthi's own hooks off, by which you are asked | no | no |
| has the credential of a hub's account | no: it is not on the machine | no |
| has the machine's own Claude login | not by naming an address for it. **But a program of its can read the login where it lies** | no |
| tells the agent what to do, by `CLAUDE.md` or any file that it reads | yes | yes |

- **Claude Code's rules that allow tools, and its `bypassPermissions`, wait until you trust the folder**, which you do at a terminal in it. Hooks do not wait.
- **In a repository that you trust, its hooks may answer for you** as well, and a hook that comes with the next `git pull` is not asked about.
- **Pi** loads nothing of a project's but its `AGENTS.md`. <!-- crates/hub/tests/pi.rs: neither_the_project_nor_the_session_turns_the_holding_off -->
- **Codex** uses nothing of a project's `.codex`, and is told its `AGENTS.md`. <!-- crates/hub/tests/codex.rs: it_asks_before_every_command_and_every_change_and_a_repository_has_no_say -->
- **What a session leaves in the project, you run later**: a git hook, a build script, an `.envrc`. That is so from inside a sandbox too. Look before you do.

For a repository of somebody else's: read its `.claude` folder and its `.mcp.json` first, or use a sandbox.

## What each profile holds

A [profile](sandboxes.md) says how a session is held. `host` is no sandbox, and is what you have when you name none.

| | `host` | `seatbelt` (macOS) | `bubblewrap` (Linux) |
|---|---|---|---|
| your files | open | closed but for the project and what you list | the same |
| your Claude login | open | closed whatever you list | the same |
| `~/.ssh`, the conversations of other sessions | open | closed, unless you list them | the same |
| saarthi's own files and sockets | open: the session can be you at the hub | closed whatever you list | the same |
| your other programs | open: it can read, stop and steer them | it sees their arguments **and their environment**, and can do nothing to them | not there |
| ports of this machine | open | closed | `localhost` closed; **what listens on the machine's other addresses is open** with an open network |
| the internet, `network = "open"` | open | **open**: what it read it can send | **open** |
| `network = "allowlist"` | | the hosts you name; what refuses to use a proxy has no way out | the hosts you name, for every program that speaks TCP |
| `network = "none"` | | closed | closed |
| what it started, once it ends | goes on | may go on | ends with it |

<!-- crates/node/tests: boxes.rs (files, login, sockets, other sessions, by links, moves and clones), boxes_net.rs (open, none, nix, this machine's ports, sockets), boxes_egress.rs (allowlist, on both), boxes_linux.rs (processes, terminals, the service manager, what ends), boxes_pi.rs.
     Each runs on macOS on a developer's machine, as seatbelt does not start in a Nix build there, and on Linux in the machines of nix/boxes.nix.
     No test: that a Mac shows a sandbox other programs' environment (seen by hand, EXP-20261225-n6ffnc); the machine's other addresses on Linux with an open network. -->

**None of them holds against:**

- **a hole in the kernel**, or in seatbelt or `bwrap`. For that, take a virtual machine.
- **the Nix daemon, if you are one of its `trusted-users`.** Whoever speaks to it as you may then do anything on the machine, and with an open network a sandbox does speak to it. See with `grep trusted-users /etc/nix/nix.conf`: `@admin` there is you on most Macs. Write `nix = false` in the profile, or take yourself out of the list.
  <!-- That the daemon is in reach: boxes_net.rs. That trusted is as good as root: Nix's manual, not tried here. -->
- **sending what it may read to whom it may reach.** An open network is everybody. A list with `github` on it is everybody who has an account there, if the session has a key.
- **the model's provider.** All that a session reads goes there with the conversation.
- **you, afterwards**, running what it left in the project.

## Where the credentials are

- **The hub's Claude accounts are on the hub.** No machine has them and no session does; the hub adds the token to each request. <!-- tokens.rs: sessions_run_under_named_tokens_…; spikes/44: nothing of a project's moved it --> A session can use the account while it runs, and what it uses is counted.
- **A machine's own login** lies where Claude Code keeps it, for every program of yours to read. A sandbox does not have it. <!-- boxes.rs -->
- **Pi's key is in the session**, in a sandbox too, if you give it one.
- **Codex's key is in the memory of Codex**, and in no file that the session sees. <!-- codex.rs, the same test; that the memory is not read: EXP-20261227-47majk, by hand --> On Linux that wants `kernel.yama.ptrace_scope` at 1 or more.
- **A session has no credential of saarthi's.** It has a socket that is that session at the hub: it sees and steers itself and what it started. In a sandbox it has no other way there, and starts others in its own directory or below it alone. On the host it can take the machine's, and be you. <!-- crates/cli/tests/session.rs, crates/core/tests/boxed.rs, boxes.rs -->
- **The machine's identity** is in a file of yours that no sandbox reads. Whoever takes it is that machine, and you but for admin work, until you [revoke it](hub.md#people-and-tokens).

## The hub, and the people on it

**The hub can start any session on your machine**, in the directories that you gave it (`spawnRoots`), in any mode, on the host. That is what it is for. So whoever rules the hub rules your user there: its admins, root on its machine, and whoever breaks into it. With `--terminal` they have a shell without the detour. Nothing on your machine asks again.

| Who | May |
|---|---|
| an **admin** | everything: every machine, every conversation, everybody's requests |
| a **monitor** | read everything, and change nothing |
| a **member** | their own machines, sessions and accounts, and what is shared with them. Of others they learn [nothing but a few names](hub.md#what-a-member-sees-of-the-others) <!-- crates/hub/tests/member.rs makes every call as one --> |
| an **app** | what its grant says, and no more than its owner <!-- member.rs: an_app_is_held_to_its_grant_and_to_its_owner --> |

- **The hub has every conversation in the clear**, in `hub.db`, with all that was read into it. Only the accounts' tokens that you add on its page are encrypted there. <!-- people.rs: a_sealed_token_opens_only_under_its_key_and_its_name --> Whoever has that file, or a backup of it, has them.
- **Between the machines there is no encryption of saarthi's own.** Put the hub on a tailnet or another private network, and never on the internet.
- **Your phone is you.** Whoever unlocks it starts sessions and answers requests. Revoke it on the hub's page when it is lost.
- **A notification has words of the session in it**, and may pass a push server: `ntfy.sh`, unless you run your own.
- **An account that you share** is spent by the other's sessions, whatever they do in them, until you end it. They never see its token. <!-- crates/hub/tests/quotas.rs, member.rs -->

## Other accounts on the same machine

For a lab's server, or a computer that you share.

- Your sockets and saarthi's files are your user's alone. Root is above all of it. <!-- own_socket.rs: it_is_this_users_alone_whatever_was_put_in_its_place -->
- **The port that hooks are posted to** (`127.0.0.1:7777`) hears your own programs and nobody else: no other user, and no web page in your browser. <!-- nix/boxes.nix "another user at the hook port", on Linux; crates/hub/tests/hook_port.rs; caller.rs. With another user on a Mac: root's sockets, by spikes/45-hook-port, and not a post of theirs --> In 0.30 and before it hears everybody: another user can make up a session or end one of yours in the list, and ask you something in its name, and has your answer.
- **While the node does not run, that port is anybody's.** Another user who takes it then is sent what your sessions do, by the hooks in your Claude Code settings, and can allow their calls. The node does not start as long as somebody has the port, so a machine that stays away is worth a look: `lsof -i :7777`. <!-- Read, not tried. Open. -->
- **The node's log is yours alone** where our home-manager module starts it. On a Mac that came with 0.31: before, it lay in `/tmp` for everybody to read, with the names of your projects and what an agent writes to its error output. <!-- nix/module-tests.nix -->
- Everybody sees the arguments of your programs. saarthi puts no credential there.

## What nobody has tried

We say what we did not see for ourselves:

- a repository's settings with the real Claude Code in a sandbox **on Linux**. The walls there are tested with a stand-in, and on macOS with both;
- a machine's own login that lies in the macOS keychain, against a repository that names an address for it. One in a file was tried;
- a sandbox on Ubuntu with the profile for AppArmor that [the guide has](sandboxes.md#linux). Without one its AppArmor refused `bwrap`, on 24.04;
- an attack by somebody who is better at it than we are. Nobody outside has reviewed this.
