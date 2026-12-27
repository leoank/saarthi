# Quickstart on one machine

Ten minutes to a hub and a node on your own laptop, with a Claude Code session you
watch and answer from the command line. Nothing here needs the phone; the
[Setting up](setup/hub.md) section moves the same pieces to their real homes.

You need [Claude Code](https://docs.anthropic.com/en/docs/claude-code) logged in, and
[Nix](https://nixos.org/download) with flakes enabled, or the files of a release once there is one
([Install](install.md#without-nix)). macOS and Linux both work.

## 1. Get the binaries

```console
$ nix profile install github:leoank/saarthi#saarthi github:leoank/saarthi#saarthi-hub
```

Or run them without installing: `nix run github:leoank/saarthi#saarthi -- --help`.
The package `saarthi` has two binaries: `saarthi`, which you type (the terminal app `saarthi
tui`, the command-line client `saarthi ctl` and the wrapper `saarthi run`), and `saarthi-node`,
the node daemon. `saarthi-hub` is the hub.

## 2. Start the hub

```console
$ mkdir -p ~/.local/share/saarthi-hub
$ saarthi-hub --listen 127.0.0.1:7700 --address http://127.0.0.1:7700 --db ~/.local/share/saarthi-hub/hub.db
INFO saarthi_hub: hub serving listen=127.0.0.1:7700 db=/Users/you/.local/share/saarthi-hub/hub.db
```

Leave it running and open a second terminal. `--address` is where others reach the hub, which it writes into its invites.

## 3. Start the node daemon

```console
$ saarthi-node serve --spawn-root ~/src
```

It says that this machine has joined no hub yet, and waits. Under `~/src`, or another folder of yours, sessions may be
started from elsewhere. Leave this running too.

## 4. Join the hub

In a third terminal the hub makes an invite, and this machine takes it:

```console
$ saarthi-hub invite machine laptop --db ~/.local/share/saarthi-hub/hub.db
saarthi://join?v=2&hub=http%3A%2F%2F127.0.0.1%3A7700&kind=machine&code=si_…
good once, for 10 minutes
$ saarthi join
Paste the invite's link: …
$ saarthi ls nodes
laptop  …  connected
```

The machine and `saarthi` on it make their own secrets, and the hub has only their hashes. No token is copied.

## 5. Point Claude Code at the daemon

`saarthi-node hooks` prints a `hooks` block that sends every Claude Code event to the
daemon. It has to live in your own `~/.claude/settings.json` (a `--settings` file misses
the session-start event). If you have no hooks of your own yet, merge it in with `jq`:

```console
$ cp ~/.claude/settings.json ~/.claude/settings.json.bak
$ saarthi-node hooks > /tmp/saarthi-hooks.json
$ jq -s '.[0] * .[1]' ~/.claude/settings.json.bak /tmp/saarthi-hooks.json > ~/.claude/settings.json
```

If you already have hooks, add saarthi's entries to each event's list by hand instead:
`jq`'s `*` replaces lists rather than appending to them.

## 6. Watch a session

In a third terminal, in a project directory you have already trusted in Claude Code:

```console
$ saarthi run
```

This is `claude` under the daemon's wrapper. Ask it to do something that needs a
permission, such as "create a file hello.txt saying hi". While the dialog is on screen,
look at it from another terminal:

```console
$ saarthi ls
s_…  laptop  waiting  …/src/app  create a file hello.txt saying hi
$ saarthi ls requests
acc307f5…  s_…  Write  /Users/you/src/app/hello.txt
$ saarthi allow acc307f5…
ok
```

(`…` stands for the rest of an id, which you copy whole.) The dialog in the terminal disappears and Claude writes the file. Try
`saarthi send s_… "now delete it"`, and `saarthi watch` to see changes as they happen. [From a shell](using/verbs.md) has all of them.

## Next

- Run the hub somewhere always on: [The hub](setup/hub.md).
- Run the daemon at login on every machine: [A node](setup/node.md).
- Before that, know [what you trust it with](setup/trust.md).
- Install the phone app: [The Android app](setup/app.md).

To undo the quickstart, stop both processes, restore `~/.claude/settings.json.bak`, and delete `~/.local/state/saarthi` and
`~/.local/share/saarthi-hub`.
