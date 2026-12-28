# A node

A node is any machine where you run Claude Code: a laptop, a desktop, a build server. What the hub can then do there is on
[What you trust it with](trust.md).
Each runs `saarthi-node serve` as the user who runs Claude Code, since it reads that
user's `~/.claude`. macOS and Linux are supported. The package `saarthi` has both
binaries: `saarthi-node`, the daemon, and `saarthi`, which you type (`saarthi run`,
`saarthi ctl`, `saarthi tui`).

## 1. Joining the hub

Since 0.31 a machine can join by an invite, which leaves no token to copy. Whoever is a hub's admin, or it is your own machine, makes
one from a laptop's client:

```console
$ saarthi invite machine box                 # --person ana for somebody else's, --for 1h for longer than ten minutes
saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=machine&code=si_…
```

or on the hub's machine, with [`saarthi-hub invite machine box`](hub.md#the-first-invite). On the new machine, as the user who runs
Claude Code:

```console
$ saarthi-node serve &                       # or the service of below, with neither --hub nor --token-file
$ saarthi join
Paste the invite's link: …

  hub     home, at http://hub:7700
  this is box, ana's machine
  so      ana's clients see it, and start sessions on it
          saarthi here acts as ana, but does no admin work

❯ join? [y/N] y

▹ joined: this is box, ana's. Kept in ~/.local/state/saarthi/identity.toml, for you alone.
  Its node is linked, and `saarthi` here goes by it.
```

The node waits for that file, links within five seconds, and is not restarted. `saarthi ls`, `saarthi tui` and the others go by the
same file, unless a token file is named in [`ctl.toml`](../using/ctl.md) or by a flag. `saarthi join` takes no link as an argument, since `ps` and the
shell's history would have it; a script pipes it in: `echo "$LINK" | saarthi join --yes`. If the answer is lost on the way, join again
with the same link: it goes on where it was.

- **A link with the tailnet's key** (`--tailnet`) is for a machine on no network that has the hub: it then joins the hub's tailnet as a machine of
  its own. The key outlives the invite, so ask for it only when it is needed.
- **A machine that is there already** gets new credentials with `saarthi invite machine box --replace`. It keeps its sessions and its
  history, and its old credentials go on until the new ones are first used.
- **From a secrets manager:** `saarthi invite machine box --identity` joins for the machine and prints its `identity.toml`, which you put into
  a secret, and `saarthi-node serve --identity-file <path>` reads it there, and again when it changes. Set `SAARTHI_IDENTITY_FILE` to the same path for `saarthi`; the home-manager module
  does both by `identityFile`.
- **A laptop without a node** takes `saarthi invite client`. The same `saarthi join` reads it. A phone takes the same invite: [the app](app.md#connect) reads its code.

The client that comes with a machine does [no admin work](hub.md#policies-of-your-own), so it invites nobody, and one laptop is not both: `saarthi join` on a machine that has a node takes no client's link.
**To administer the hub from there**, use its page, or make a token there (*clients*, *make a token*), put it in a file that only you read, and say `--hub http://hub:7700 --direct --token-file <file>` at the command that needs it.

### The machine's own socket

The node of a machine that joined answers on a socket, `run/control.sock` in its state directory, and carries what is asked there to the hub as the machine's client. So
`saarthi ls`, `start`, `tui`, `ctl`, `connect` and the others, and an app's [`connect()`](../building/apps.md#from-rust), need no address, no token and no tailnet of their own
there. `saarthi whoami` says when it was that way.

- **Whoever is your user on that machine is you at the hub**, for all but admin work. The socket is for your user alone, and that is all that it can tell: a program that you start, an agent
  too, is as good as you there. **A session that runs on the host is such a program.** What it calls with `saarthi` goes by [a socket of its own](../using/verbs.md#in-a-session) and is held to itself and
  what it started, but nothing keeps it there: an agent that leaves `SAARTHI_SOCKET` out of a command, or names the machine's socket, can start and steer your sessions on every machine, open a terminal
  where a node offers one, and allow its own held call. To hold a session to less, run it [in a sandbox](sandboxes.md): from there neither the socket nor the machine's identity is in reach, whatever the profile grants.
- **No admin work and no invite goes over it**, whoever's credential comes with the call: no people, credentials, policies, refusals, quotas or label rules to be set. That is done on the hub's page, or by a client of your own
  with `--hub` and `--token-file`.
- **What you give goes first**: `--hub`, `--token-file` or `--direct`, and their variables; then the socket that `SAARTHI_SOCKET` names; then a token file in `ctl.toml`; then the
  machine's socket. When one that is there fails, the next is not tried: a token that is no longer good is an error, and not a reason to be somebody else.
- **While the hub is away** the node answers for its own sessions: [see below](#when-the-hub-is-away).
- **Two nodes on one machine** have a socket each, in their state directories. `saarthi` goes by the one in `~/.local/state/saarthi`, and by the other with
  `SAARTHI_SOCKET=<its state directory>/run/control.sock`. A node keeps its own state directory and `~/.local/state/saarthi` from its sandboxes and knows of no other: with a second one elsewhere, name that directory
  in the `denied` of each profile that is granted what is around it.

A node with `--hub` and `--token-file` has no such socket, as its token is a node's and no client's: `saarthi` there needs [`ctl.toml`](../using/ctl.md), as before.

### When the hub is away

A machine that joined goes on without its hub. (*the hub knows this machine no more* is something else: its credential was revoked, or whoever it is of was offboarded.) `saarthi ls` says *hub away: this machine only*, and there you can start, follow, prompt, interrupt, resume and end sessions, and allow
or deny what they ask, as you do else. When the hub is back, some seconds after it is reached again, its record has all of it: what was said and decided and by whom, and of a session begun
meanwhile that this machine's client began it, its labels, its mode and what it was held to. What you follow goes on by itself, and what you asked for at the moment of the change is done once.

**It runs on the machine's own login**, the one that `claude` has there, and only when you say so: `saarthi start … --own-login`. Which account is usual on a machine the hub knows, and nobody's own subscription is
used for the lack of that. A session under one of the hub's accounts cannot reach the model until the hub is back, since its token is only there: Claude Code tries for some minutes, and then the turn ends with *the hub is away, and the account … is there*. Send the prompt again once it is back. To go on with it before, end it and resume it with `--own-login`.

**What needs the hub is refused, and says so**: other machines and the phone, one of the hub's accounts, a fork, labels on a session that is there, drafts, statistics, deleting, the terminal and commands on a machine, an app's
question, and lists by words, label or launcher. So is going on with a session of which the machine does not know what it is held to, or taking one out of a mode that it is kept in.

**No policy is asked then**, as the hub has them. A machine without its hub does what a policy would have refused its client there, such as a start on the host or in `bypassPermissions`. That is no more than its user can do by typing
`claude`: it is the same login, the same files and the same user. It gives nothing of what the hub guards, neither its accounts, and so none of its quotas, nor another machine, and the record shows afterwards what was
begun and allowed. Who must be held to a policy on a machine must not be that machine's user.

A session at a terminal has its permission dialogs back there after ten seconds. One that was started from elsewhere waits for `saarthi allow`.

### With a token

Tokens go on as before, and a machine that has one needs no invite. On the hub's [admin page](hub.md#people-and-tokens), add a node token for the machine
(*machines*, and at its foot *make a token*: a name such as `laptop`, and whose machine it is); the page shows
the token once. Or add a line for it to the hub's node-token file and restart the hub:

```text
laptop 3f9a…
```

Put the token alone in a file on the machine, readable only by you, for example
`~/.config/saarthi/node-token`.

## 2. The daemon

```console
$ saarthi-node serve                     # one that joined
$ saarthi-node serve --hub http://hub:7700 --token-file ~/.config/saarthi/node-token   # one with a token
```

The app shows the node by the name in its invite or its token's line:
the hub knows a node by its secret, whatever name it registers with. `--name`, which
defaults to the hostname, is the name it registers with and logs. The daemon connects out
to the hub and reconnects by itself, with backoff, when the link drops. While the hub is
unreachable it keeps up to 200,000 events and sends them when the link is back.

Its own files live in its state directory, `~/.local/state/saarthi` unless `--state-dir`
says otherwise: photos sent to sessions, the tailnet
identity, for a day what it was asked to start and send (ids, not the prompts), and `node.lock`. One node runs per state directory: a second daemon started on
the same one stops at once with *another node runs on this state directory*, and one given
the socket of a node still answering on it stops with *another node answers there* rather
than taking it. Keep the path short: a socket's path has at most 103 bytes on macOS, and
the node refuses a state directory that would make one longer. Stopping the daemon (Ctrl-C, or
its service stopping) ends the sessions it started from the app: their input closes, and
any still running five seconds later are killed. A turn under way is interrupted, so an update
that restarts the daemon cuts short what works then. Their transcripts stay, so they can be
resumed. Sessions you started yourself are not touched.

Useful flags (all of them are in the [command line reference](../reference/cli.md)):

| Flag | What it does |
|---|---|
| `--identity-file <file>` | Who this machine is, where a secrets manager puts it, in place of `--hub` and `--token-file`. See [Joining the hub](#1-joining-the-hub). |
| `--claude-usage` | Report your Claude rate-limit usage as health, polled every five minutes. See [Rate limits](../using/health.md#rate-limits). Off by default. |
| `--no-prompt-suggestions` | Do not ask the sessions this node starts for a suggested next prompt after each turn. By default they are asked, as Claude Code's own terminal asks, and the app and `saarthi tui` offer it in the prompt box; each costs one more request on the session's Claude account. (`promptSuggestions = false` in the home-manager module.) |
| `--keep-awake` | Keep the machine from idle-sleeping while any session is busy (`caffeinate -i` on macOS, a `systemd-inhibit` lock on Linux where polkit allows it; see [Keep-awake on Linux](#keep-awake-on-linux)), so a turn finishes when the screen turns off. Lid-close sleep still happens. Off at start by default; the switch on the node's health screen turns it on and off while the daemon runs. |
| `--spawn-root <dir>` | Allow the app to start sessions in this directory or below it. Repeatable; without it, nobody can start sessions on this node. A missing directory is created at start; one that cannot be is left out, with an error in the log. See [Starting sessions from the app](#starting-sessions-from-the-app). |
| `--claude <path>` | The `claude` that started sessions run. Default `claude`, found on your login shell's PATH. |
| `--pi <path>`, `--codex <path>` | The same of [Pi](#pi) and [Codex](#codex). |
| `--profiles <file>` | Launch profiles a started session may run under, such as a sandbox. A file that does not parse is left out, with an error in the log, and sessions run on the host. See [Sandboxed sessions](#sandboxed-sessions). |
| `--services <file>` | Local HTTP services on unix sockets, such as yajna's notebook server, that your clients reach through the hub. A file that does not parse is left out, with an error in the log. See [Local services](#local-services). |
| `--terminal` | Let your clients open a shell on this machine: your login shell, in your home directory, through the hub, kept by the shell holder until it exits or is killed. Off by default; a shell is your whole account. See [The terminal](../using/terminal.md). |
| `--shells-socket` | Where the shell holder listens (`saarthi-node shells serve`); the node starts one there when none answers. Default `$XDG_RUNTIME_DIR/saarthi/shells.sock`, else `~/.local/state/saarthi/shells.sock`. With the home-manager module the holder runs as a service of its own, `saarthi-shells`, so your shells outlive the node's restarts. |
| `--state-dir <dir>` | Where the node keeps its own files and its lock (see below). Default `~/.local/state/saarthi`; the tailnet state defaults to it. |
| `--ignore-cwd <glob>` | Do not track sessions whose working directory matches, for example throwaway test sessions. Repeatable. |
| `--hold-secs` | How long a permission dialog of a plain `claude` session waits for the phone before falling through to the terminal. Default 120. |
| `--wrapped-hold-secs` | The same for sessions under `saarthi run`, where a key press releases it at once. Default 540. |
| `--hook-addr` | Where the hook endpoint listens. Default `127.0.0.1:7777`; must match the hooks block. |
| `--claude-dir` | Claude Code's config directory, if not `~/.claude` (honours `CLAUDE_CONFIG_DIR`). |

Without `--hub`, and until the machine has joined one, the daemon prints everything it observes to stdout as JSON lines, which
is a handy way to see what it sees, and keeps it for the hub.

### Reaching the hub on another tailnet

If the hub serves a tailnet this machine is not on (see
[On several tailnets](hub.md#on-several-tailnets)), the daemon can join it with a machine
of its own, whatever tailnet the host itself uses (ADR-0048). Make a pre-approved auth key
on the hub's tailnet and:

```console
$ saarthi-node serve --hub http://saarthi-hub:7700 --token-file ~/.config/saarthi/node-token \
    --tailnet --tailnet-authkey-file ~/.config/saarthi/tailnet-key
```

Every connection to the hub then goes through that machine, named `saarthi-<name>`
(`--tailnet-hostname` to change it), with its state in `~/.local/state/saarthi/tailnet`
(`--tailnet-state`). The key is needed for the first join, and again if the tailnet ever
logs the machine out (its key expired, or you removed it): the node sees that within half a
minute and joins again by itself when the key file is there and its key still good, so keep a
reusable one in place. Without the file, or with a key the tailnet no longer takes, it says so
in its log and waits for another; that goes for a node started while it is logged out too.
The log says `on the tailnet` once it has joined; until then, and for a moment after a
restart, the link reports `not on the tailnet yet` or a name it cannot resolve, and
retries. A join that fails (the key file not there yet, the control server out of reach)
is logged and tried again every 30 seconds, so a key that arrives after the node starts is
picked up without a restart.

## 3. The hooks

Claude Code has to be told to send its events to the daemon. `saarthi-node hooks` prints
the block to merge into `~/.claude/settings.json`; it registers one HTTP hook per event
(`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PermissionRequest`,
`Notification`, `Stop`, `StopFailure`, `SubagentStop`, `SessionEnd`), all pointing at
`http://127.0.0.1:7777/hook`. A block from before `StopFailure` was added goes on
working.

```console
$ saarthi-node hooks                     # print the block
$ saarthi-node hooks --hook-addr 127.0.0.1:7788 --timeout 600
```

The block must be in your user settings file. Claude Code reads hooks passed with
`--settings` only after the session has started, so the session-start event would be
missed. Merge it by hand, or with `jq` as in the [Quickstart](../quickstart.md#5-point-claude-code-at-the-daemon)
when you have no hooks of your own. Restart sessions that were already running so they
load the hooks; until then the daemon still finds them through the session registry and
their transcripts, but cannot hold their dialogs.

**Only your own programs may post there**, since 0.31. The daemon asks the system whose the other end of each connection is, and answers
another user of the machine, root among them, or a web page in your browser, with *403* and a line in its log. The hooks have no part in it, so a block of before goes on
working. A Claude Code that you run as another user, or in a container with a user of its own, is not heard any more.
On Linux a hook may be lost whose program is gone before the daemon has looked, as one that was killed: seldom since Linux 6.17, now and then before; the log says that the system does not tell whose program sent it. So it is on a Mac with macOS 27, where the system may tell the daemon of programs that are still there alone. Claude Code waits for its answer. A
session that ended so is seen to be over within two seconds, by its process.

If the daemon is not running, the hook calls fail and Claude Code carries on without
them: a failed HTTP hook does not block a session.

## 4. Start at login

The paths below are those of `nix profile install`. For the files of a release write `.local/bin` in place of
`.nix-profile/bin` ([Install](../install.md#without-nix)). The node waits for `saarthi join`, or goes by it. One with a token gets `--hub` and
`--token-file` after `serve`, and each of the flags above goes there too.

### macOS: a launchd agent

`~/Library/LaunchAgents/me.leoank.saarthi-node.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>me.leoank.saarthi-node</string>
  <key>ProgramArguments</key>
  <array>
    <string>/Users/you/.nix-profile/bin/saarthi-node</string>
    <string>serve</string>
    <string>--spawn-root</string><string>/Users/you/workspace</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>/Users/you/Library/Logs/saarthi/saarthi-node.err.log</string>
</dict>
</plist>
```

```console
$ mkdir -p -m 700 ~/Library/Logs/saarthi     # launchd starts nothing without it; not /tmp, where every user reads the log
$ launchctl load ~/Library/LaunchAgents/me.leoank.saarthi-node.plist
```

### Linux: a systemd user service

`~/.config/systemd/user/saarthi-node.service`:

```ini
[Unit]
Description=saarthi node daemon

[Service]
ExecStart=%h/.nix-profile/bin/saarthi-node serve --spawn-root %h/workspace
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
```

```console
$ systemctl --user enable --now saarthi-node
$ loginctl enable-linger $USER     # keep it running when you are logged out
```

#### Keep-awake on Linux

Keep-awake takes a blocking `idle:sleep` lock from logind with `systemd-inhibit`. logind
asks polkit, and polkit's default refuses the lock to a user service, which runs outside
your login session. The node checks at start: when the lock is refused it logs
`keep-awake unavailable` and the app shows no switch. To allow it, add a polkit rule; on
NixOS:

```nix
security.polkit.enable = true;
security.polkit.extraConfig = ''
  polkit.addRule(function(action, subject) {
    if ((action.id == "org.freedesktop.login1.inhibit-block-sleep" ||
         action.id == "org.freedesktop.login1.inhibit-block-idle") &&
        subject.user == "me") {
      return polkit.Result.YES;
    }
  });
'';
```

Replace `me` with your user, and restart the node after the switch. Closing the lid
still suspends the laptop.

### With home-manager

The flake exports a home-manager module that writes the launchd agent or the systemd
user service, with an option per flag, and puts `saarthi-node` and `saarthi` (for `saarthi
run`, `saarthi ctl` and `saarthi tui`) on your PATH:

```nix
{ inputs, config, ... }:
{
  imports = [ inputs.saarthi.homeModules.saarthi-node ];
  services.saarthi-node = {
    enable = true;                       # then `saarthi join`, once
    spawnRoots = [ "${config.home.homeDirectory}/workspace" ];
    # in place of joining by hand: one secret, from `saarthi invite machine <name> --identity`
    # identityFile = "/run/agenix/saarthiIdentity";
    # or, as before 0.31, a token, and if need be a tailnet machine of the node's own
    # hub = "http://hub:7700"; tokenFile = "/run/agenix/saarthiNodeToken";
    # tailnet = { enable = true; authKeyFile = "/run/agenix/saarthiNodeTailnetKey"; };
  };
}
```

with `inputs.saarthi.url = "github:leoank/saarthi";` in your flake. It adds the hooks
block to the Claude settings home-manager declares (`claudeHooks`, on by default), and its
`profiles` option is written to the file `--profiles` reads, so a sandbox's token can be a
secret at the path its `token_file` names. On macOS give `identityFile` and `tokenFile` a fixed path: launchd
does not expand the per-user temporary directory agenix uses by default. A profile that this machine could not hold a session to (a
word that no profile has, the other system's `backend`, `allow` without a list) fails the switch and not the first session. `pi` names the program
for [Pi](#pi) when it is not on the login shell's `PATH`, and `codex` that for [Codex](#codex). Every option is
in [`nix/node-module.nix`](https://github.com/leoank/saarthi/blob/main/nix/node-module.nix).

**To 0.31 on a Mac**: the logs move from `/tmp`, where every user reads them, to `~/Library/Logs/saarthi` (`logDir`). The shell holder's service changes with that, so
home-manager starts it again and **the shells that are open end, this once**. The old files stay until you delete them: `rm /tmp/saarthi-node.*.log /tmp/saarthi-shells.*.log`.

## 5. The wrapper

For sessions you want to interrupt or kill from the phone, start Claude Code with
`saarthi run` instead of `claude`. Everything after `--` goes to `claude`:

```console
$ saarthi run
$ saarthi run -- --resume
$ saarthi run -- --model opus
```

A shell alias makes it the default: `alias claude='saarthi run --'`. The wrapper talks to
the daemon over a unix socket under `$XDG_RUNTIME_DIR` on Linux, or the per-user temporary
directory on macOS, which it asks the system for rather than reading `$TMPDIR` (a Nix
shell changes that), so it finds the daemon from any shell; if
the daemon is not running, the session still works and the wrapper says it cannot be
reached remotely. It tries again every two seconds, so a session started before the
daemon, or running while the daemon restarts, becomes reachable as soon as it is back.

When the hub holds [Claude accounts](hub.md#claude-accounts), a wrapped session runs under
the node's **default account**, the one set on the node's health screen in the app, and
the wrapper prints which before Claude Code starts. A change in the app applies to the next
session you start. The session holds a dummy token and sends its API requests through the
daemon to the hub, which adds the token (ADR-0051), so Claude Code shows a warning at start
that remote managed settings could not be loaded. It starts in auto permission mode, the
default the dummy cannot read from the account, unless you pass a mode of your own. On a
machine where Claude Code never ran, or whose home was wiped, the wrapper marks Claude
Code's first-run setup done in `~/.claude.json`, which would otherwise ask for a theme and
then how to sign in although the account is already there. To
pick another account, or the machine's own login:

```console
$ saarthi run --account personal
$ saarthi run --own-login
```

A name the hub does not hold stops the wrapper before Claude Code starts. If the default
cannot be had (the hub is down), the session starts under the machine's own login and the
wrapper says why.

Two things the wrapper needs: the working directory must already be trusted in Claude
Code (the trust dialog cannot be answered remotely), and Claude Code's own `CLAUDE*`
environment variables are cleared before it starts, so a session started from inside
another one is a fresh session.

## Starting sessions from the app

To let the app start sessions on this node, give the daemon the directories they may run
in:

```console
$ saarthi-node serve ... --spawn-root ~/workspace --spawn-root ~/scratch
```

A session can then start in any directory at or below a root, never outside one (the
path is checked after symlinks are resolved). The daemon starts it through your login
shell (`$SHELL -l`), so it gets the PATH and environment a terminal would, even when the
daemon itself runs under launchd or systemd with almost none; `claude` must be on that
PATH, or named with `--claude`. It runs under the machine's [default account](hub.md#claude-accounts) when the hub has one for it, and
else with this machine's own Claude login.

**What the daemon itself was started with stays behind** since 0.31: of its own environment a session has who and where you are (`HOME`, `USER`, `SHELL`, `PATH`,
`TERM`, the language, `TMPDIR`, the `XDG_…` directories), your ssh agent and display, and where Claude Code's and Pi's directories are. All else has to come from your
login shell's profile. A variable that you set in the service for your sessions, a proxy's address say, goes there, or in a [launch profile](sandboxes.md)'s `env`.

### Pi

Where the login shell finds [Pi](https://github.com/earendil-works/pi) 1.11 or a later one, or `--pi` names it, sessions of it can be started too: `saarthi start laptop ~/workspace/app "…" --harness pi --own-login`, and an
app of yours names the `harness`. In the phone's and the terminal's form for a new session it is the line *agent*, which is there on a machine that has more than Claude. The node looks for Pi as it starts, and offers it once `pi --version` has answered, which may take a while on a machine that is starting itself. One that you installed or updated since is looked for every five minutes, and at once by a start that asks for `--harness pi`, and offered from then on. Its log says when there is none, and why. A machine whose login shell finds no `claude` does not offer that either, and a start of it is refused and says so, as is one that names no agent, which always means Claude Code.

- **It runs on this machine's own login or key**, those that `pi` has in a terminal here. Of the hub's accounts it takes those at [a server of your own](hub.md#a-model-of-your-own), with whose models it then runs, in a sandbox too, and your `models.json` counts for nothing; Claude's are not for it, and a start under one says so.
- **saarthi holds its calls**, as Pi asks nobody by itself. In `manual`, the mode when none is picked, it reads in its directory and asks you for everything else: every command, every change, every path that leads out of the directory, and every tool of a server. In `acceptEdits` it also writes there without asking, but not to a place with a name that begins with a dot (`.git`, `.envrc`), as something runs what is there by itself. `bypassPermissions` asks nothing. You can switch between the three while it runs, as with Claude Code: from the next call on, and a call that waits for you goes by itself when the new mode asks for none like it. Who may not start a session in `bypassPermissions` there may not switch one to it. A session goes on in the mode that it was in. Nothing that the session runs can change it. <!-- crates/hub/tests/pi.rs: the_mode_of_a_session_of_pi_is_told_and_changed_while_it_runs -->
- **A link is judged by where it leads**, so one that a repository brings opens no way out, nor into `.git`. A file with a second name (a hard link) is not written to without asking, since the other name may be anywhere; to read one is not told from any other file of the directory. What runs by itself from a place without a dot, as a
  hooks directory that you set in git, saarthi cannot know. And a command that you allowed can change where a path leads, for the calls after it and for those beside it: it could have written there itself.
- **Your own extensions are not loaded, nor are the project's** (`.pi/`), its packages and its settings: one of them could change a call after you allowed it. `AGENTS.md` and your `models.json` are read as always. In a terminal Pi asks you before it trusts a project, and then loads what the project has, which runs as you. A session that saarthi starts never does.
- The mode is a guard rail, as Claude Code's are: a command that you allow may do all that you may. For more than that take a [sandbox](sandboxes.md#pi).
- Tools are allowed and forbidden by their whole names (`--allow-tool bash`), and by no patterns.
- A session that you start by hand with `pi` is not seen.

### Codex

Where the login shell finds [Codex](https://developers.openai.com/codex) 0.180 or a later one, or `--codex` names it, sessions of it can be started too, **in a [sandbox](sandboxes.md#codex) and with an API key**: `saarthi start laptop ~/workspace/app "…" --harness codex --profile sandbox --own-login`.

- **A ChatGPT login does not work yet.** A start with one is refused and says so. Give Codex an API key on that machine, `codex login --with-api-key`; it replaces the ChatGPT login there. What sessions use is then billed to the key.
- **It asks by its own rules**, which saarthi sets to the strictest: in `manual`, the mode when none is picked, before every command and every change to a file. As it reads files by commands, that is for each of those too. `bypassPermissions` asks nothing, and then the sandbox alone holds it. There is no mode between the two. What nobody answers is not run.
- **It is never started without a sandbox**, as those rules are Codex's and not saarthi's.
- **saarthi was tried with Codex 0.180.0.** An older one is not started. In a later one the session says at its beginning that whether it asks before everything is not known.
- **A repository has no say**: its `.codex` (settings, servers, rules, hooks) is not used, whether you trust it in Codex or not. Its `AGENTS.md` is told to the agent, as it is when the session begins.
- Its web search is off, as nobody would be asked. Tools are allowed and forbidden by no rules, and it has no tool to ask you a question: it asks in its messages.
- A session that you start by hand with `codex` is not seen.

## Sandboxed sessions

A started session can run confined, with its working directory and what a *launch profile* lists in its reach and
nothing else of yours: see [Sandboxed sessions](sandboxes.md) for what that holds and what it does not. The profiles
are in a TOML file given with `--profiles`.

## Local services

A node can put HTTP servers that listen on unix sockets in front of your clients, through
the hub and the node's own link to it: no port is opened and no key added on the machine.
yajna's notebook server is the first. They are named in a TOML file given with
`--services`:

```toml
[services.yajna]
socket = "~/.local/state/yajna/serve.sock"
start = ["yajna", "serve", "--socket", "~/.local/state/yajna/serve.sock"]
idle = "10m"
```

- `socket` is where the service answers; `~` is your home.
- `start`, optional, starts the service when nothing answers on the socket at a request;
  without it the node only uses a service that is already running.
- `idle`, optional, stops a service the node started after that long without requests
  (`90s`, `10m`, `1h`).

The node lists the services' names to the hub, and `saarthi ctl nodes` shows them. The app
knows two of them by name: `yajna`, the [notebooks](../using/notebooks.md), and `changes`,
[what a session changed](../using/sessions.md#what-it-changed). Any of your clients may reach
any of them, as it may start a session, so list only services that need no more protection
than that; sandboxed sessions are denied their sockets. With home-manager, the module's
`services` option writes the file. To try one from a terminal:

```console
$ saarthi ctl service laptop yajna /api/info
```

## Checking it

The node appears in the app and in `saarthi ls nodes` as connected. Start a session and it
appears under the node within a couple of seconds. On macOS the daemon logs to the file
named in the plist, with the module to `~/Library/Logs/saarthi/saarthi-node.err.log` (`logDir`); on Linux, `journalctl --user -u saarthi-node`.
