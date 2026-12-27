# Embedding a node

An app can run a node of its own, in its own process, with the `saarthi-node` library
(ADR-0080). The node links to the hub by the app's own credential, shows up among the hub's nodes as the
app's, and runs the sessions that the app starts on it. It needs no `saarthi-node
serve` on the machine, and runs beside one if there is.

```console
$ saarthi invite app reports --own-node --accounts work --credential
```

```toml
[dependencies]
saarthi-node = { git = "https://github.com/leoank/saarthi", rev = "<the hub's commit>", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal"] }
```

```rust
use saarthi_client::On;
use saarthi_node::node::{Hub, Node, Options};

#[tokio::main] // multi-threaded: the node's health sampler blocks in place
async fn main() -> anyhow::Result<()> {
    let token = std::fs::read_to_string("/run/secrets/reports-token")?.trim().to_string(); // sa_…
    let mut opts = Options::new("worker", "/var/lib/reports/node".into());
    opts.hub = Some(Hub::direct("http://hub:7700", token));
    opts.spawn_roots = vec!["/srv/reports".into()];
    opts.claude_files = vec!["CLAUDE.md".into()]; // linked from ~/.claude, if you want them
    let node = Node::start(opts).await?;

    let here = On::node(node.linked().await?).dir("/srv/reports/1234");
    let hub = node.client().await?; // as the app
    let mut s = hub.start(here).create().account("work").prompt("Summarise yesterday's failures").await?;
    println!("{}", s.wait().await?.reply);
    node.stop().await;
    Ok(())
}
```

`saarthi-client` is a dependency beside it, by the same revision.

## What it brings

With `default-features = false` the node brings no native library, and an app needs nothing
but Cargo to build it. It can do everything below but the parts that are cargo features,
which the daemon has all of (ADR-0094). Name the ones you want in `features`:

| Feature | What it adds | What it costs |
|---|---|---|
| `tailnet` | Reaching the hub through [a tailnet identity of its own](#over-a-tailnet) | libtailscale, about 22 MB in the app; `LIBTAILSCALE_LIB_DIR` set to build |
| `sandbox` | Sandboxed launch profiles on macOS, and a profile's own token file; on Linux [bubblewrap](../setup/sandboxes.md#linux) needs neither | about 70 crates, 4 MB |
| `shells` | The holder of a terminal's shells, which an embedded node does not use | libghostty-vt; `LIBGHOSTTY_VT` set to build |

An app with an embedded node and a client of the hub is about 10 MB without any of them (7 MB
stripped); `tailnet` alone makes it 32 MB. All of them are what you get if you leave
`default-features = false` out. `nix build` of this repo's `libtailscale` package gives the
library `tailnet` needs: `LIBTAILSCALE_LIB_DIR` is its `lib` directory.

## The app's node

- **There is no other credential.** The app's `sa_` one links the node, when its grant says that it may run nodes of its own:
  `--own-node` (`Grant.own_node`). Taken from the grant, the link ends at once.
- **It is called `<app>/<name>`**, `reports.3f9c21ab/worker`, by the name in `Options::new`. `Node.app` is `app:reports.3f9c21ab`, and only
  the hub says so. It is its owner's node too, who sees it, apart from their machines, and may end what runs there.
- **There the app starts what it likes**, in any profile, under the accounts of its grant: that is where the app runs, so no wall is between them.
  `--bounds` and `--extras` are still asked for. No other app has the node.
- **`Node::start` does not wait for the hub**, which may be away. `node.linked()` does, and gives the node's id. It fails when the hub is there and
  does not take the node, with the hub's words. The node goes on trying all the same.
- **Two at a time under one name are refused, the second one**: an app that was started twice hears of it from `linked()`. Give each a name and a
  state directory of its own. One that was started again is the same node, with the sessions it had.
- When the app is revoked, or its owner offboarded, the link ends, and its sessions are over on the hub's record.

A node embedded in **an app from before 0.31**, or for an app that has a client's token, has a node token instead. Add one on the hub's admin page with
the app's client name under *in app*, or a line in the hub's node-token file, and restart the hub:

```text
reports-node 51ab… app=reports
```

The hub knows it by that name, `reports-node`, whatever it calls itself, and `Node.app` is `client:reports`. `node.client()` is not for it, as a node's
token is no client's. Without `app=` it is a machine like any other. The page refuses an app it has no client for, and
the hub warns at start when a file's `app=` names one.

The app on your phone keeps app nodes apart from your machines: they are counted on their
own in the Agents header, listed under *app nodes* in the filter, and not offered for a new
session; `saarthi ctl nodes` marks them `app: reports`.

[`crates/node/examples/app.rs`](https://github.com/leoank/saarthi/blob/main/crates/node/examples/app.rs)
puts an embedded node and a client together in one app; see [Apps](apps.md#an-example).

## What differs from the machine's daemon

- **It sees only the sessions it starts.** It does not watch `~/.claude`, take `saarthi
  run` sessions, offer a terminal or poll the account's usage: those stay the daemon's.
- **Its sessions run in a Claude config directory of its own**, `<state>/claude`, with its
  hooks in that directory's `settings.json`. They do not see your `CLAUDE.md`, plugins or
  MCP servers unless you list them in `claude_files`, and your daemon does not see them.
- **They run only under the hub's Claude accounts.** That directory has no login, so a
  spawn on the node names one of the hub's accounts, or the node needs a default
  account set at the hub (`saarthi ctl default-account`); one without is refused.
- **`claude` is looked for on the login shell's `PATH`** and not on your app's, which the system's own profile replaces on NixOS and nix-darwin. Where
  only your app has it, give its whole path in `opts.claude`.
- **Everything it writes is under its state directory**: sockets, the Claude config,
  photos sent to sessions, its lock. Two nodes may not share one, and the path must be
  short (a socket's path has at most 103 bytes on macOS). The hook endpoint takes a free
  port unless `hook_addr` names one.
- **Stopping it ends the sessions it started.** `Node::stop` closes their input and kills
  any still running five seconds later; their transcripts stay in the state directory, so
  a node started again on it can resume them.
- **Nothing in it is the process's.** Several nodes, for several hubs or tailnets, can run
  in one process; it installs no signal handler or log subscriber of its own (its log
  lines are `tracing` events, under a span with the node's name if you add one).

## Over a tailnet

With the feature `tailnet`, a node can reach the hub through a tailnet identity of its own
instead of the host's network. Its state goes in `<state>/tailnet`:

```rust
use saarthi_node::link::HubAddr;
use saarthi_node::node::AuthKey;

let mut hub = Hub::direct("http://saarthi-hub:7700", token);
hub.addr = HubAddr::via_tailnet("http://saarthi-hub:7700"); // named as on the tailnet
hub.tailnet.authkey = Some(AuthKey::File("/run/secrets/reports-tailnet-key".into()));
opts.hub = Some(hub);
```
