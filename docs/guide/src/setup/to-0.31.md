# Changing to 0.31

From 0.30 to 0.31 nothing has to be moved by hand, and nothing has to go at one time. A hub and a node of the two releases work together, whichever is the newer, and so do the app and the
command line of 0.30 with a hub of 0.31. A hub that is still at 0.29 goes to [the new record](new-record.md) first.

The order that says the most as you go is this one: **the hub, then the machines one by one, then the command line and the app**. A machine that is upgraded before the hub works too, and waits for the hub with what is new.

## What you will notice

| When | What happens |
|---|---|
| the hub is restarted | It is away for a second or less, whatever the size of its record, and the nodes are back some seconds later. Sessions run on. One that waits for you to allow something waits on, and you can allow it afterwards. A terminal in which you have a shell open with `saarthi connect` is cut off: press Enter, and rejoin the shell with `saarthi connect <machine> --attach` |
| a machine's node is restarted | **The headless sessions that it started end**, as at every upgrade of a node. Resume them: nothing of the conversation is missing. Sessions under `saarthi run` go on, and so do shells that you opened from elsewhere: rejoin one as above. A terminal session that waited to be allowed something shows its own dialog instead |
| the command line is newer than the hub | What the hub does not have yet is refused: *the hub is older than this program* |

So upgrade a machine when its headless sessions are idle.

## Before you start

- **Your own `--policies` file**, if you have one. A request of a session's is asked of its person as well since 0.31, and the built-in policies have `member-use` for it. A file from before
  lacks it, and then every session of a member's is refused under every account of the hub's; an admin's are not. The hub's log says so in a line at its start, *the policies have no `member-use`*. Copy that policy, and
  `member-share`, `session-…` and `app-…` if you want what they are for, from [`default.cedar`](https://github.com/leoank/saarthi/blob/main/crates/hub/src/authz/default.cedar).
- **Variables in a node's service**, if you set any for your sessions. They no longer get [what the daemon was started with](node.md#starting-sessions-from-the-app). What they need goes into your login shell's
  profile, or into a launch profile's `env`.
- **Folders that you never opened in Claude Code at a terminal.** Sessions that a client starts there no longer follow the project's own settings, hooks, servers and skills
  [until you trust the folder](trust.md#trusting-a-folder). Start `claude` in it once and say yes. A `--policies` file of your own needs `member-trust` from `default.cedar` for people who are no admins.
- **A tool that is on the service's `PATH` alone.** It is the login shell's that counts, for `claude` too.
- **[Pi](node.md#pi)** is offered on every machine whose login shell finds it, from 0.31 on, and so is **[Codex](node.md#codex)**, in a sandbox and with an API key alone.
- **The node's log on a Mac**, with the home-manager module, moves out of `/tmp`, and **the shells that are open end for that, once**: [the module](node.md#with-home-manager).

## The change

1. The hub: stop it, put the new program in its place, start it. The first start adds the tables that are new. Then `saarthi ctl nodes` shows every machine connected.
2. Each machine: upgrade its node when what runs there is idle. Look for `registered with the hub` in its log, and resume what you go on with. Leave the shell holder running (`saarthi-shells`): that of 0.30 serves the new node, and your shells are in it.
3. The command line, which comes with the node in most installations, and the app.

**On NixOS, and with home-manager**, a switch is all of that: give the flake's input the new release. A switch restarts the hub (half a second in a test of the modules, on a small record), and that of a home its node and not the shell holder. A machine that has both may take them in one switch.

Until its machine is upgraded, and until the hub is:

- a session there is held to a [quota](hub.md#quotas) all the same, since the hub counts;
- **`saarthi` inside a session is whoever the machine's `ctl.toml` says**, as in 0.30. On a machine of 0.31 it is [that session](../using/verbs.md), and nobody else; with a hub of 0.30 it says *the hub is older than sessions that call it as themselves* and does nothing;
- what is new asks for the hub too: quotas, invites, apps and shared accounts are refused by an older one, in those words.

**A machine that goes on alone while the hub is away** is one that [joined](node.md#1-joining-the-hub). One that is started with `--hub` and `--token-file` works as before, and has no [socket of its own](node.md#the-machines-own-socket), on 0.31 too. To make it one that joined, once
hub and node are at 0.31: `saarthi invite machine <its name> --replace --identity` prints its identity, for a file that only you can read, or for your secrets. Start the node with `--identity-file` in place of the two (`identityFile` in the home-manager module). It is the same machine to the hub, with its
sessions and its history.

## Back to 0.30

A node goes back by its old program alone, with the state that 0.31 left. The hub needs one line, and no copy, as 0.31 only added tables: for quotas, invites, apps and shared accounts. If you gave yourself a name, start 0.31 once more with
`--owner owner` first: 0.30 knows you by that alone. With the hub stopped, as the user it runs as:

```console
$ sqlite3 hub.db 'DELETE FROM _sqlx_migrations WHERE version > 1'
```

On NixOS that is `sudo systemctl stop saarthi-hub`, then `sudo -u saarthi-hub nix shell nixpkgs#sqlite -c sqlite3 /var/lib/saarthi-hub/hub.db '…'`, by its whole path in your `dataDir`, which you cannot enter yourself, and a switch to the configuration of before. Switched back without the line, the hub's service does not start, and its log says that the record *was last
written by a newer hub*. Nothing is harmed: stop the service, run the line, start it.

Then start 0.30. It keeps everything that came since and **holds nobody to a quota**. Machines and devices that joined by an
invite go on, and **a machine's client is there as any other**, with the rights of its person: revoke it first if that is too much. **An account is shared with nobody** there, whatever 0.31 knew. **Apps are not let in** by 0.30, and what they
had started is the machine's owner's while it runs; both are as they were when 0.31 starts again. Before you start 0.31 again, take the tables out, and set the quotas anew after it:

```console
$ sqlite3 hub.db 'DROP TABLE quotas; DROP TABLE spent; DROP TABLE spenders; DROP TABLE refused;'
```

Any machine can go back by itself, and so can the hub alone.
