# ssh and scp through the hub

When ssh cannot reach a machine (a broken route, a firewall, a VPN down) but its node is
linked to the hub, `saarthi connect` and `saarthi cp` stand in for `ssh` and `scp`. They go
through the hub, as the app's shells do, under the same rule: only a machine whose node runs
with `--terminal` (`terminal = true` in the node module) takes them. They read the hub and
your client token as [saarthi ctl](ctl.md) does, and reach it the same way: through the CLI's
own identity on the hub's tailnet, so they work when this machine's own network cannot reach
the hub either, or with `--direct` over this machine's network.

## A shell

```console
$ saarthi connect lgspark1
```

A shell on lgspark1 in this terminal, at its size and following it. `exit` ends it, and
`saarthi connect` exits with its status. As in ssh, `~.` at the start of a line leaves
(`~~` types one `~`). A shell left that way, or by a broken link, goes on in the machine's
shell holder, as the app's do:

```console
$ saarthi connect lgspark1 --list          # the shells lgspark1 keeps
$ saarthi connect lgspark1 --attach        # rejoin the latest no one is on
$ saarthi connect lgspark1 --attach 16359092304a
```

The app's *machines* tab shows the same shells.

## A command

```console
$ saarthi connect lgspark1 uptime
$ saarthi connect lgspark1 'cd ~/data && du -sh *' | sort -h
$ echo hello | saarthi connect lgspark1 'cat > ~/hello.txt'
```

A command runs with no terminal, as `ssh host command` runs one: with your shell (`$SHELL
-c`) in your home, its stdout and stderr apart, every byte through, and `saarthi connect`
exits with its status (255 when it could not run). Interrupting `saarthi connect` ends the
command and what it started.

Because it behaves as ssh does here, tools that run ssh take it in its place:

```console
$ rsync -a -e 'saarthi connect' results/ lgspark1:results/
$ GIT_SSH_COMMAND='saarthi connect' git clone lgspark1:repos/thing
```

## Copying files

```console
$ saarthi cp report.pdf lgspark1:              # into lgspark1's home
$ saarthi cp report.pdf lgspark1:docs/new.pdf  # under a new name
$ saarthi cp a.txt b.txt lgspark1:incoming/    # several, into a folder (made if missing)
$ saarthi cp -r results lgspark1:runs/         # a folder and what is in it
$ saarthi cp lgspark1:runs/log.txt .           # from the machine
$ saarthi cp -r lgspark1:runs/results ./back   # a folder from the machine
```

As with scp, `host:path` is a path on a machine, relative to its home; a path with `/`
before its first `:` is local. One file goes into the destination if it is a folder, else
becomes it; several files and folders (`-r`) go into a folder. A copy between two machines
is not done in one step: copy to here, then on. For large trees, `rsync -e 'saarthi connect'`
copies only what changed.

Everything goes through the hub, twice over its network; no ports, agents or X11 are
forwarded.
