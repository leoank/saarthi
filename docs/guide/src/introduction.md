# saarthi

*Guiding agents to victory.*

saarthi lets you watch and steer the Claude Code sessions running on your machines from
your phone. A small daemon on each machine reports every session to one hub; an Android
app talks to the hub. When Claude stops to ask for a permission or a question, your phone
buzzes, and you can answer from the notification without opening a laptop.

```text
 phone ──────── hub ──────── node: laptop      claude, claude, ...
 (Android app) (saarthi-hub) node: desktop     claude
                             node: GPU box     claude, claude
```

## What it does today

- **Every session, live.** Every Claude Code session on every machine running the
  daemon, listed by machine, with its conversation streaming as it is written: your
  prompts, Claude's replies and thinking, every tool call with its output and diff.
  Sessions you start by hand in a terminal are included; nothing has to be launched
  through saarthi to be seen. Past sessions stay, and can be searched.
- **Decide from anywhere.** A permission dialog or a question from Claude shows up on the
  phone. Allow, deny with a reason, or answer; the terminal moves on as if you had typed
  it there. Ignore it and the dialog stays in the terminal as usual.
- **Start, prompt, interrupt, kill, resume.** Start a session on a machine from the phone, in
  a directory you allow. Send a prompt to any session and kill any session; sessions
  started from the phone or with `saarthi run` can also be interrupted and switched to another
  model or permission mode. Resume a finished session, or fork one onto another machine.
- **Several Claude accounts.** The hub holds their tokens and never hands them out;
  pick one per session, set a default per machine, and move a running session between them.
- **Sandboxed sessions**, on macOS and Linux: a session started from a client can be kept to its
  directory and what you allow besides, [the network too](setup/sandboxes.md).
- **Notifications.** A push when a session waits on you, finishes a turn or ends, and
  when your Claude rate limits are running out early. Each kind can be turned off.
- **Node health.** CPU, memory, GPU, disk, load, network and your Claude rate-limit windows
  (5-hour, 7-day and the 7-day Fable limit) as charts per machine.
- **Usage.** Tokens, time and estimated cost per turn and per session, and
  [statistics](using/statistics.md) by project, account, model or machine.
- **From a terminal too.** [`saarthi tui`](using/tui.md) does what the app does,
  [`saarthi start`](using/verbs.md) and its like do it from a script or for an agent, and
  [`saarthi connect`](using/connect.md) is a shell on any of your machines through the hub.
- **For other people too.** [Somebody else](setup/person.md) joins your hub by a link, with machines and sessions of
  their own, sees nothing of yours, and can have a share of an account of yours.
- **For your own apps.** An [app](building/apps.md) can start sessions through the hub and
  collect what they did.

## What it is not (yet)

saarthi is in active development. It is made for a person and those they trust, on their own machines, and not for
a company: [what you trust it with](setup/trust.md) says why.

- Claude Code is the agent that it is made for. Sessions of [Pi](setup/node.md#pi) and [Codex](setup/node.md#codex) can be started
  through it, and do less. Android is the only phone.
- The hub has no TLS, only tokens: it belongs on a private network such as a
  [Tailscale](https://tailscale.com) tailnet, never on the public internet.
- There are no released files yet: [Nix](install.md#with-nix) builds the hub and the node, and you build the app.

## Where to go next

- [How it works](how-it-works.md) explains the parts and what flows between them.
- [Quickstart on one machine](quickstart.md) runs a hub and a node on your laptop and
  drives a session from the command line in ten minutes.
- [Setting up](setup/hub.md) covers a real deployment: the hub on an always-on Linux
  machine, a node per machine, the app and notifications. [What you trust it with](setup/trust.md) comes before a machine
  that matters.
- The [decision records](design/decisions/) say why each part is as it is.
