# How it works

saarthi has three parts. You run one hub, one node daemon on every machine where Claude
Code runs, and clients: the app on your phone, `saarthi tui` and `saarthi ctl` in a terminal,
or an app of your own.

```text
 clients                     hub machine                  each node machine
┌──────────────┐  gRPC     ┌──────────────┐   gRPC      ┌───────────────────┐
│ Android app  │◄─────────►│ saarthi-hub  │◄───────────►│ saarthi-node serve│
│ saarthi tui  │           │  SQLite      │  (outbound  │   ▲ hooks (HTTP)  │
│ your own app │◄──────────┤  notifier    │   from the  │   │ transcripts   │
└──────────────┘  notices  │  admin page  │   node)     │ claude  claude    │
                           └──────────────┘             └───────────────────┘
```

## The node daemon

`saarthi-node serve` runs as you, on each machine, and learns about Claude Code sessions in
three ways, none of which involve reading the terminal:

- **Hooks.** Claude Code can call an HTTP endpoint on events such as a prompt being sent,
  a tool about to run or a permission dialog opening. A `hooks` block in
  `~/.claude/settings.json` points every event at the daemon, so every session on
  the machine reports to it, including ones you start by hand.
- **Transcripts.** Each session writes its conversation to a JSONL file under
  `~/.claude/projects/`. The daemon tails it to show Claude's text and thinking, which
  hooks do not carry.
- **The session registry.** Claude Code lists its running sessions under
  `~/.claude/sessions/`; the daemon reads it to find sessions that started before it did.

When a permission dialog opens, the hook *waits* for the daemon's answer. The daemon holds
it while the hub asks you. If you answer on the phone, Claude proceeds. If you press a key
in the terminal, or nobody answers in time, the daemon lets go and the dialog in the
terminal works as normal. While the hub cannot be reached nobody could answer, so the daemon
lets go of what it holds ten seconds after it finds the hub gone (which can take it up to 25
seconds when the network just drops) and holds nothing more until the hub is back; only a
session started from a client, which has no terminal, waits for it.

The daemon also starts sessions for you, in directories you allow, of Claude Code and, where they are installed, of
[Pi](setup/node.md#pi) and [Codex](setup/node.md#codex). It samples the machine's
health every 30 seconds and, if you turn it on, reads your Claude rate-limit usage every five
minutes. It can offer a shell on the machine and carry web pages from local services, such as
[notebooks](using/notebooks.md), to the app.

An app can also carry [a node of its own](building/embedded-node.md), which sees only the
sessions that app starts.

## The hub

`saarthi-hub` is one binary with a SQLite database. Every node holds one outbound stream to
it, so nodes need no open ports. The hub records every session, every event and every
health sample, relays your decisions back to the right node, and sends notifications.
It keeps working if a node or a client disconnects; a node buffers its events until the
hub acknowledges them, so a hub restart loses nothing.

It also holds your **Claude accounts**, as named tokens. No token leaves it: a session under
one of them holds a dummy, and its requests to Claude go through its node and the hub, which
adds the token. That is what lets a running session move to another account, and what lets you
cut a machine off without renewing anything. It also means that such a session needs the hub:
a restart costs it one retry, an outage of more than about two minutes ends its turn. A
session under the machine's own Claude login does not depend on the hub.

Nodes and clients prove who they are with a secret each. They make it themselves as they join, by an
[invite](setup/hub.md#the-first-invite) that is good once, and the hub keeps its hash; or it is a token that you made, on the
[admin page](setup/hub.md#the-admin-page) or in a file. You are the hub's owner and an admin; you can
[invite other people](setup/person.md) in roles, and [policies](setup/hub.md#who-may-do-what) say who may do
what.

## The clients

The Android app joins by an invite's code, or with an address and a token. It shows every
machine with its live sessions, the requests waiting for you, each session's conversation
as it happens, and each machine's health as charts. Notifications come over a connection the
app holds to the hub, or, with that off, through [UnifiedPush](https://unifiedpush.org) and
the ntfy app; no Google services are involved.

[`saarthi tui`](using/tui.md) is the same in a terminal, [`saarthi start`, `send`, `wait`](using/verbs.md) and the other verbs are for
a shell, a script or an agent, and [`saarthi connect`](using/connect.md) is ssh through the hub.

## What you can do with a session

Every session is seen, and its dialogs and questions can be answered from any client.
What else you can do depends on how it was started:

| | `claude` | `saarthi run` | started from a client |
|---|---|---|---|
| Runs in | your terminal | your terminal | no terminal |
| Permission dialogs and questions from a client | yes | yes | yes |
| A key press in the terminal releases a held dialog | no, it waits up to 2 minutes | yes, at once | |
| Send a prompt | yes, as a message from another session | yes, typed into the terminal | yes |
| Interrupt the current turn | no | yes | yes |
| Kill the session | yes | yes | yes |
| Change its model, effort or permission mode | no | yes, typed into the terminal | yes |
| Move it to another Claude account while it runs | no | yes, under an account of the hub's | yes, under an account of the hub's |
| Resume it once it has ended | yes, from a client | yes, from a client | yes |

`saarthi run` starts `claude` under a terminal the daemon can type into and mirrors it to
yours, so it looks and behaves like plain `claude`. Use it for sessions you may want to steer
from the phone. A session started from a client can run in a
[sandbox](setup/sandboxes.md). Any session can be
[forked onto another machine](using/sessions.md#forking-a-session-onto-another-machine), with
its conversation and the project's memory. Starting, resuming and forking need a directory the
machine [allows](setup/node.md#starting-sessions-from-the-app). See
[Sessions](using/sessions.md).

## The network

The hub speaks plain gRPC without TLS, so keep its port off the public internet. The usual way
is [Tailscale](https://tailscale.com), which encrypts the traffic, in either of two forms:

- the machines and the phone run Tailscale, and the hub listens on its tailnet address;
- each part joins the hub's tailnet by itself, with an auth key and a device of its own,
  whatever network the machine or the phone is on. The hub can join
  [several tailnets](setup/hub.md#on-several-tailnets).

## The whole design

The [decision records](design/decisions/) say why each part is as it is. The
architecture, written for those who change the code, is
[in the repository](https://github.com/leoank/saarthi/blob/main/docs/architecture.md).
