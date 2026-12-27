<img src="design/web/mark.svg" width="72" height="72" alt="">

# saarthi

*Guiding agents to victory.*

Watch and steer your Claude Code sessions from your phone. A small daemon on every
machine reports each session to one hub; an Android app talks to the hub. When Claude
stops for a permission or a question, your phone buzzes and you answer from the
notification.

**Documentation: <https://leoank.github.io/saarthi/>**

- Every Claude Code session on every machine, listed live with its conversation, including
  sessions started by hand in a terminal.
- Allow or deny permission dialogs and answer Claude's questions from the phone; ignore
  them and the terminal's dialog works as usual.
- Start a session on any machine from the phone; prompt and kill any session, and
  interrupt those started from the phone or with `saarthi run`.
- Notifications through UnifiedPush and ntfy, including alerts when your Claude rate
  limits are running out early.
- Node health and rate-limit usage as charts per machine.
- Sandboxes for the sessions you start, on macOS and Linux, and accounts of Claude's on the hub, which no machine
  has the token of, with quotas.
- Other people on your hub, who see nothing of yours.
- Your own apps start sessions through the hub, label them and find them again, or run
  them on a node they embed with the Rust library.

saarthi is in active development, made for a person and those they trust, on their own machines and
tailnets: [what you trust it with](https://leoank.github.io/saarthi/setup/trust.html). Claude Code is the agent it is made for;
sessions of Pi and Codex can be started through it too. Android is the only phone client so far.

## Try it

With [Nix](https://nixos.org/download) (flakes enabled):

```console
$ nix profile install github:leoank/saarthi#saarthi github:leoank/saarthi#saarthi-hub
```

then follow the [quickstart](https://leoank.github.io/saarthi/quickstart.html) to run a hub
and a node on one machine, and [Setting up](https://leoank.github.io/saarthi/setup/hub.html)
for a real deployment and the Android app. Without Nix there will be files for Linux, macOS and
Android on the releases page: [Install](https://leoank.github.io/saarthi/install.html).

## Repository

| Path | What |
|---|---|
| `crates/node` | `saarthi-node`: the node daemon and the shell holder, and the node as a library |
| `crates/cli` | `saarthi`: what a person types, `saarthi start` and the other verbs, `saarthi tui`, `saarthi mcp` for agents, `saarthi ctl` and the `saarthi run` wrapper |
| `crates/hub` | `saarthi-hub`: gRPC services, SQLite, notifications |
| `crates/proto` | The protobuf definitions of both services |
| `crates/core` | The client core in Rust, exposed to Kotlin through UniFFI |
| `android/` | The Compose app |
| `docs/guide/` | The user guide (mdBook) |
| `docs/architecture.md`, `docs/decisions/` | How it is built, and one record per decision |
| `design/`, `docs/design/` | How it looks: the tokens, the tools that draw and check the screens, and the page that describes them |
| `notes/` | The project's [yajna](https://github.com/leoank/yajna) lab notebook: experiments, runs, progress |

## Development

```console
$ nix develop                         # Rust toolchain and protoc
$ cargo test --workspace
$ cargo xtask bump 0.29.0             # the version of the hub, the node and the app
$ cargo xtask tokens                  # after editing design/tokens.json
$ nix run .#design -- check           # the design's screens: guides, contrast, calm
$ nix flake check                     # format, clippy, the tests, the guide; CI runs it on Linux and macOS
$ nix build .#docs                    # the guide, into result/
$ nix develop .#android               # Android SDK, NDK, Gradle (several GB)
$ cd android && gradle assembleDebug
```

Agents picking this up: start with `docs/architecture.md` and the decision records in
`docs/decisions/`, then the *Progress* checklist on the notebook page, `notes/README.md`,
for what has been built. `notes/HANDOFF.md` is the phase 0 handoff, kept for its history.
