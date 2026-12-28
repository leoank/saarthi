# Troubleshooting

Where to look first: the daemon's log (the file named in the launchd plist on macOS,
`journalctl --user -u saarthi-node` on Linux), the hub's (`journalctl -u saarthi-hub`), and
`saarthi ctl nodes` and `saarthi ctl sessions` to see what the hub knows.

## A node does not show up, or shows as offline

- The daemon logs `hub link down` with the reason and retries with backoff. A
  connection error means the hub's address or port is wrong, or the machine cannot reach
  the hub over the tailnet (`tailscale ping hub`).
- An `Unauthenticated` error means that the hub does not know the machine's secret: a token that is not in the node-token file, or
  the hub was not restarted since it was added.
- *this machine has joined no hub* means that the node was started without `--hub` and waits for
  [`saarthi join`](../setup/node.md#1-joining-the-hub). *who this machine is cannot be read* is about its
  `identity.toml`; the node looks at it again every few seconds, so a mended file needs no restart.
- *this way in to the hub was revoked* and *… is no more on this hub* are told to a phone, a machine or an app whose credential was good once, with whom to ask for an invite. *unknown client token* is
  a token that never was one: look for a character that is missing.
- *this is an invite's code, and no token* means that the `si_…` out of an invite's link stands where a client's token belongs. Open the whole link on the phone, or give it to `saarthi join`. Where only a token fits, as in the app's *client token*, make one on the [admin page](../setup/hub.md#people-and-tokens): it begins with `sc_`.
- *the hub is away: …* says what of a call only the hub has; the rest works on that machine meanwhile. See [When the hub is away](../setup/node.md#when-the-hub-is-away).
- *something else was asked for by this request_id* means that a script gave one id to two different things. Take another for each.
- *this machine's own socket does not carry …* is said of admin work and invites, which no program of a machine's user may do by its node. *no node of this machine answers on …* is
  about `SAARTHI_SOCKET`, which is set and names the socket of a session that has ended or of a node that does not run. In a terminal that a session left open, as in tmux, `unset SAARTHI_SOCKET` makes you yourself again.
- *this session is not known at the hub yet* is what `saarthi` says [in a session](verbs.md#in-a-session) that began a moment ago; under `saarthi run`, also in a program that is no Claude Code, which never is a session.
- *the hub is older than sessions that call it as themselves* means that the node is of 0.31 or later and the hub is not. Upgrade the hub.
- *say where this hub is reached*, at `saarthi-hub invite`: the hub listens on an address that is no machine's (`0.0.0.0`) or on `127.0.0.1`. Start it with `--address`, or say it at the invite.
- A node is named by its invite or its token's line, not by `--name`. Two
  machines with the same token show up as one node.

## A call fails with "not allowed"

*not allowed: Kill on this session* (or another action and thing) is the hub's policies
refusing it (see [Who may do what](../setup/hub.md#who-may-do-what)). The hub's log has
a `refused` line with who asked (`Saarthi::Client::"phone"`, or a node), the action and what it was on, and
`saarthi ctl refusals` lists the latest from any client allowed to read them. With the hub's default
policies every client in its client-token file may do everything. A machine's client does no admin work and invites nobody: see [how to administer the hub from there](../setup/node.md#1-joining-the-hub).

## The hub will not start: "the stored policies"

A policy stored from a client no longer fits the schema, usually after an upgrade changed
it. The hub refuses to start rather than run without it, since a `forbid` left out would
allow what it forbade. The error names the policy; remove it with the command it prints
(`sqlite3 … "DELETE FROM policies WHERE id = '…'"`), start the hub, and store a corrected
one.

## A second node will not start

- *another node runs on this state directory*: a daemon already runs as this user on this
  machine, with `~/.local/state/saarthi` as its state. Stop it first, or, for a second
  node on purpose, give it a `--state-dir` of its own, with `--wrapper-socket`,
  `--shells-socket` and `--hook-addr` apart too (see [A node](../setup/node.md#2-the-daemon)).
  Only one node should watch a Claude directory: two on `~/.claude` both list every
  session and upload every transcript.
- *another node answers there; give this one its own --wrapper-socket*: the socket
  `saarthi run` connects to belongs to a node that is still running.
- *a socket's path would be … bytes*: the state directory is too long for a unix socket
  (103 bytes on macOS). Choose a shorter one.

## A session is listed but its dialogs never reach the phone

The daemon finds sessions through Claude Code's session registry and transcripts even
without hooks, but only the hooks let it hold a dialog.

- Check `~/.claude/settings.json` has the block from `saarthi-node hooks`, with the same
  address as the daemon's `--hook-addr`.
- Restart sessions that were started before the hooks were added.
- A session whose directory matches an `--ignore-cwd` glob is not tracked at all.

## A dialog showed on the phone but the terminal answered first

That is by design. The daemon lets go of a held dialog when you press a key in a
session under `saarthi run`, or after `--hold-secs` (2 minutes) for a plain `claude`
session, and the terminal's dialog takes over.

## A prompt from the phone did not start a turn

- If the session runs in bypass-permissions mode and was not started with `saarthi run`,
  Claude Code holds a message from another session until it is approved at the terminal.
  The app and `saarthi ctl` say so.
- If Claude was working, a prompt waits until the current turn ends.

## Interrupt is missing

It exists only for sessions started with `saarthi run` or from a client. When `saarthi run` starts, it says
`no node daemon at …` if it could not reach the daemon; that session cannot be steered.
Check that the daemon is running and that both use the same `--wrapper-socket`, if you
set one.

## "Something of this session could not be stored"

The hub met an event it could not put in its database. It kept it, whole, and went on; the rest of the
conversation is there. `saarthi-hub set-aside hub.db`, on the hub's machine, lists all of these with why:
it is a fault of saarthi's to report. A release that mends it takes them in with the hub stopped: `saarthi-hub set-aside hub.db --again`
puts each at the end of its conversation, and lists what is left. *A line of the transcript is 70 MB, too large for the hub* is
another matter: that line is only in the transcript on the session's machine.

## A node links and drops again, and the hub's log says "database disk image is malformed"

The hub's database is damaged, as a failing disk can leave it. The hub takes nothing more and the nodes keep
what they have to say, so stop the hub and put a backup of `hub.db` in its place: each node sees that the
hub has less than it had and sends that again. A session you deleted since that backup would come back too: where the
damaged file can still be read, `saarthi-hub delete-again damaged.db hub.db` before the start deletes it again.

## A node links and drops again, and the hub's log says "an event of s_… waits"

The hub cannot store what the node sends, and it is not the event's fault: the disk is full, or the end of the line says what else. Nothing is
lost, as the node keeps it and everything after it, and tries again. Make room, and it goes on by itself, without a restart. Where the
line names no such trouble it is a fault of saarthi's to report, and that node's conversations stand still until a release mends it.

## No notifications

- The app holds a link to the hub for them, unless *hold a link to the hub* is off in its settings. Let it run in the background when it asks.
- saarthi has to be allowed to post notifications (Android settings, Apps, saarthi, Notifications).
- With the link off, the ntfy app must be installed on the phone. Open saarthi once after installing it, so it registers.
- The hub logs `push failed` with the push server's answer when it cannot deliver.
- Check that the kind is not switched off with `--no-notify`.

## The rate-limit charts are empty or stale

- Charts from the live endpoint need `--claude-usage` on the node. Without it, the numbers
  are Claude Code's own cached copy, updated only when you run `/usage`.
- `usage endpoint refused, too many requests; backing off` in the daemon's log means
  Anthropic's endpoint asked it to slow down; it resumes on its own.
- `usage poll failed` with the reason covers the rest: no network after the machine
  woke, no Claude login, or a keychain that would not hand over the item.

## The machine sleeps in the middle of a turn

Run the node with `--keep-awake`, or turn on the switch on its health screen. It keeps the
machine from idle sleep while any session is busy, but no longer than an hour while that only waits for
your answer. Closing the lid still sleeps it. On
Linux it needs a polkit rule; with none the node logs `keep-awake unavailable` and the app
shows no switch (see [Keep-awake on Linux](../setup/node.md#keep-awake-on-linux)).
