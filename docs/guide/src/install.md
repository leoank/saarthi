# Install

> **Not released yet.** No release has these files so far: the commands under [Without Nix](#without-nix) work from the first
> release that attaches them, which the [releases page](https://github.com/leoank/saarthi/releases) will show. Until then,
> use Nix.

There are three programs. A machine that runs Claude Code needs the first two, and one machine needs the third:

| Program | What it is |
|---|---|
| `saarthi` | what you type: the terminal app, `ctl`, and `run` around `claude` |
| `saarthi-node` | the daemon that reports this machine's sessions |
| `saarthi-hub` | the hub that all of them, and the phone, connect to |

The hub, the nodes and the app are of one version. Update them together, the hub first. The app and `saarthi tui` from
0.31 on need a hub of 0.30 or later, and say so when they meet an older one.

## With Nix

On macOS and Linux, with flakes enabled:

```console
$ nix profile install github:leoank/saarthi#saarthi github:leoank/saarthi#saarthi-hub
```

For machines that Nix configures there are a NixOS module for the hub and a home-manager module for the node: see
[The hub](setup/hub.md) and [A node](setup/node.md#with-home-manager).

## Without Nix

| Your machine | File |
|---|---|
| Linux, Intel or AMD | `saarthi-linux-x86_64.tar.gz` |
| Linux, 64-bit ARM | `saarthi-linux-aarch64.tar.gz` |
| macOS 14 or newer, Apple silicon | `saarthi-macos-arm64.tar.gz` |

The Linux programs are static and need no library of the system's: they were tried on Debian, Ubuntu 20.04, Fedora
and Alpine. There is no file for a Mac with an Intel processor, nor for Windows.

Fetch the file and its checksum, with the name for your machine in the first line:

```console
$ file=saarthi-linux-x86_64.tar.gz
$ curl -fLO https://github.com/leoank/saarthi/releases/latest/download/$file
$ curl -fLO https://github.com/leoank/saarthi/releases/latest/download/SHA256SUMS
```

Check it. On Linux:

```console
$ grep $file SHA256SUMS | sha256sum -c
saarthi-linux-x86_64.tar.gz: OK
```

On macOS it is `grep $file SHA256SUMS | shasum -a 256 -c`. With GitHub's command line, `gh attestation verify $file
--repo leoank/saarthi` says too that the file was built from this repository, and from which commit.

Then put the programs on your `PATH`:

```console
$ tar -xzf $file
$ mkdir -p ~/.local/bin
$ install -m 755 saarthi-*/saarthi saarthi-*/saarthi-node saarthi-*/saarthi-hub ~/.local/bin/
$ ~/.local/bin/saarthi --version
```

If `saarthi` alone is not found, add `export PATH="$HOME/.local/bin:$PATH"` to your shell's profile. The archive also holds
`THIRD-PARTY-NOTICES`, the licences of what others wrote of them.

On macOS use `curl`, as above. A file that a browser fetched is marked as from the internet, and macOS refuses to start what
was in it, as the programs are not signed with an Apple developer's name. After an update it may ask again whether
`saarthi-node` may find devices on your local network.

Now go on with the [quickstart](quickstart.md) from its second step, or set it up for good: [the hub](setup/hub.md) and
[a node](setup/node.md).

### The hub as a service

On a Linux machine with systemd 247 or newer (Debian 11, Ubuntu 22.04), put `saarthi-hub` where a service finds it and the token files where only root reads them
(what is in them is in [The hub](setup/hub.md#what-it-needs)):

```console
# install -m 755 saarthi-*/saarthi-hub /usr/local/bin/
# install -d -m 700 /etc/saarthi
# install -m 600 node-tokens client-tokens /etc/saarthi/
```

`/etc/systemd/system/saarthi-hub.service`:

```ini
[Unit]
Description=saarthi hub
After=network-online.target
Wants=network-online.target

[Service]
# Your machine's address on the tailnet, never one that the internet reaches.
ExecStart=/usr/local/bin/saarthi-hub --listen 127.0.0.1:7700 --db /var/lib/saarthi-hub/hub.db \
    --node-tokens ${CREDENTIALS_DIRECTORY}/node-tokens \
    --client-tokens ${CREDENTIALS_DIRECTORY}/client-tokens
LoadCredential=node-tokens:/etc/saarthi/node-tokens
LoadCredential=client-tokens:/etc/saarthi/client-tokens
DynamicUser=yes
StateDirectory=saarthi-hub
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```console
# systemctl enable --now saarthi-hub
# journalctl -u saarthi-hub          # "hub serving"
```

It runs as a user of its own, and its database is in `/var/lib/saarthi-hub`: that folder is what to back up. The node's
service, for Linux and macOS, is in [A node](setup/node.md#4-start-at-login).

### Update and remove

To update, fetch and install the new files over the old ones and restart the services, the hub's first. To remove
saarthi, stop its services, delete the three programs, take its hooks out of `~/.claude/settings.json`, and delete
`~/.config/saarthi` and `~/.local/state/saarthi`.

## The app

`saarthi-android-arm64.apk`, for Android 8 or newer on a 64-bit ARM phone, comes with a release too. Open the release's page
on the phone and install the file; Android asks once whether the browser may install apps. To hear of new versions, give
`https://github.com/leoank/saarthi` to [Obtainium](https://obtainium.imranr.dev). If a build of your own is on the phone, remove
it first: it has another key, and Android takes an update only from the same one.

Until there is such a release, [build the app](setup/app.md#build-it).
