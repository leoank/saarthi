# What you trust it with

Read this before you put saarthi on a machine that matters. It says what can reach what, what keeps it out, and what does not. The words are plain and some of them are not pleasant.

## In short

1. **A session on the host is you.** An agent, a script it wrote, a package it installed: all of it runs as your user, with your files, your keys and your logins. The questions that it asks you are a courtesy of the agent's and no wall.
2. **A repository runs its programs in a session once you trust the folder, and not before.** See [What a repository can do](#what-a-repository-can-do). Trust one only where you would run a script of that repository's.
3. **A sandbox is a wall**, on macOS and on Linux: around your files, your keys and your other programs. With an open network it does not keep your data in.
4. **Whoever is an admin of the hub is you on every machine that has joined it.** So is whoever holds an admin's phone, unlocked. Join only a hub whose admins you would give a shell.

## What a repository can do

<!-- EXP-20261226-pd5shb, EXP-20261226-phcx0z and EXP-20261227-5gr038, run by hand: spikes/44-repository. No test of the suite runs the real program. What the node remembers and when it asks: crates/node/src/trust.rs, crates/hub/tests/trust.rs, with a stand-in. -->

At a terminal, Claude Code asks whether you trust a folder before it uses that folder's settings. That is so under `saarthi run` too. A session that you start from the phone, the app or `saarthi start` has no terminal, and there Claude Code asks nobody. **So saarthi starts it with your own settings alone until you trust the folder**, since 0.31. What a repository can do:

| | In a folder that you did not trust | On the host, once you trust it | In a sandbox, once you trust it |
|---|---|---|---|
| runs its hooks and helpers (`.claude/settings.json`) and the servers of its `.mcp.json`, as the session starts | no | **as you, with all that you may** | yes, within the sandbox |
| allows the agent's calls in your place, by a hook that says *allow* | no | **yes, in `manual` too: you are not asked** | the same, for what the sandbox allows |
| turns saarthi's own hooks off, by which you are asked | no | no | no |
| has the credential of a hub's account | no: it is not on the machine | no | no |
| has the machine's own Claude login | no | **a program of its can read it where it lies**, and its settings can name where your requests go | no |
| tells the agent what to do, by `CLAUDE.md` or any file that it reads | yes | yes | yes |

- **The agent runs programs all the same**, those of the repository too, as `cargo test` does. In `manual` you are asked first. What the table says is what runs by itself.
- **In a repository that you trust, its hooks may answer for you** as well.
- **Pi** loads nothing of a project's but its `AGENTS.md`. <!-- crates/hub/tests/pi.rs: neither_the_project_nor_the_session_turns_the_holding_off -->
- **Codex** uses nothing of a project's `.codex`, and is told its `AGENTS.md`. <!-- crates/hub/tests/codex.rs: it_asks_before_every_command_and_every_change_and_a_repository_has_no_say -->
- **What a session leaves in the project, you run later**: a git hook, a build script, an `.envrc`. That is so from inside a sandbox too. Look before you do.

For a repository of somebody else's: do not trust it, or use a sandbox.

### Trusting a folder

- **A folder that you trust in Claude Code is trusted here too.** Start `claude` in it once and say yes. For a repository that is its root, and counts for all below it and for its worktrees. That you trust a folder above it does not count.
  **Except where its settings could send your login or your conversation elsewhere**: any variable that is an address, a proxy, a certificate, a key, headers, a helper that makes a login; the switches to Bedrock, Vertex and Foundry with what belongs to them; and telemetry (`OTEL_…`). That may have come after you trusted it, so it waits until you have seen it here. <!-- crates/node/src/trust.rs: where_the_requests_go_is_seen_here_before_it_is_followed -->
- **Or from a client of yours**, after it has shown you what the repository would run: each hook, server and helper with its command and all its arguments, the variables and other settings with their values, **every other file under a `.claude` that may run something**, and **the text of these and of the repository's own programs that any of them names**, the first 64 KiB of each. Of an address its login and its query are left out, with a `…` for them. Of a `.claude/settings.local.json` that git does not have, and that is so taken for yours, the variables are named without their values; without git they are shown, as an archive may have brought the file. What such a program calls in its turn is not shown, nor a program from outside of the folder, as `npx something`.
- **It holds from the next start.** What runs goes on as it was started: end it and resume it.
- **You are asked again when anything of that has changed or is new**, in the folder and in all below it, as Claude Code uses a skill wherever it reads a file. A directory of the repository that a setting names counts too: that of a marketplace whole, and any other, as one in `PATH`, with the files that git has. <!-- what_lies_in_a_directory_that_a_setting_names_counts --> Where the marketplace is the repository itself, each change in it asks, but for texts. Until you have looked, sessions go without all of it. Going back to what you trusted before asks nothing, on another branch for example. <!-- crates/node/src/trust.rs: whatever_a_pull_brings_that_claude_code_would_run_is_asked_about_and_shown -->
- **What asks nothing**: a skill, a command, an agent or a rule that is only a text. It is more than that when it has a command in it (`` !`git status` ``), or in its front matter anything but plain `key: text` lines with harmless keys, such as `allowed-tools`, `hooks`, `paths`, or a description over several lines. Then each change of the file asks. <!-- a_text_that_only_tells_the_agent_something_is_no_question -->
  Nor does what Claude Code writes down for you in `.claude/settings.local.json` when you say *don't ask again*, **as long as git does not have that file**: one that comes with the repository counts like any other. In a folder without git it is taken for yours.
- **What is not looked at**: what a program calls in its turn, what `npm run` or `make` finds, a program whose name is put together as it runs, a directory that a command is given (`node tools/server`) or that is named as `.`, and a folder below a link that leads out of the repository, but for its first level.
- **A folder that nobody can trust** is one with too much in it to be looked through: more than a million files, some 60 MB or 20,000 files under its `.claude`s, more words in its settings than anybody writes, more than ten seconds, or your home. <!-- how_long_a_look_takes_at_the_worst --> Work in the project's own directory.
- **A tool that writes files of its own under `.claude` asks at each start**, unless they end in `.log`, `.lock`, `.pid`, `.tmp` or `.jsonl` and git does not have them. Have it write elsewhere.
- **Only you trust folders of your machine, and an admin of the hub.** No app may, whatever you granted it, no session, no `saarthi` that joined with the machine, and nobody with whom you share the machine. On the host this is a guard rail: a session there is you, and can write the file in which it is remembered (`trusted.json`, in the node's state directory).
- **While the hub is away** the node goes by what it remembers. A folder that has changed waits then.

**What a session does not have in a folder that you did not trust**: the repository's hooks, servers, helpers, variables, rules for tools, plugins, skills, commands and agents; `CLAUDE.local.md`; a `CLAUDE.md` above or below the folder that it starts in, and rules with `paths`; and of your own the servers and rules that you added for this folder alone. `CLAUDE.md` of the folder and
`.claude/rules` are read. The session says what it goes without when it starts.

Where you trusted the folder here and never in Claude Code, a few things still wait for that one: the repository's rules that allow tools, `bypassPermissions` that it asks for, its plugins, and hooks that its agents bring.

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
