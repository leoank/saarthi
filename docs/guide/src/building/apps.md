# Apps

An app of yours can use the hub as the phone does: start Claude Code sessions for its own
work on your machines, follow them, answer what they ask and collect what they did. It is
a client of the hub's control service, the same gRPC API the app and `saarthi ctl` use,
defined in `crates/proto/proto/saarthi/control/v1/control.proto`.

> [!NOTE]
> **An app is a client of a person's.** It acts as that person: with the default policies
> an admin's app may do everything the admin's phone can, and a member's app what the
> member may. Hold it to less with [policies](../setup/hub.md#who-may-do-what) that name
> it. Apps as principals of their own, held to a grant of nodes, launch profiles and Claude
> accounts (ADR-0081, ADR-0082), are not built yet.

## Adding an app

1. **A token.** On the hub's [admin page](../setup/hub.md#people-and-tokens), under
   *clients*, add a client named for the app, such as `reports`, for the person
   whose app it is. The page shows the token once: put it where the app reads it, as a
   secret of its deployment. (Or add a line `reports 9c1e…` to the hub's client-token file
   and restart the hub; that one is the owner's.) The name is how the hub knows the app:
   sessions it starts are launched by `client:reports`, which the app can filter on.
2. **Where it runs sessions.** On the person's machines, as any client spawns; or on a
   node of the app's own, [embedded](embedded-node.md) in it, with a `node` token whose
   *in app* is `reports`.
3. **What it may do.** Write the limits as stored policies on the admin page's
   *policies*, and try a request as `Client` `reports` before saving. For example, to let
   it spawn only on one node:

   ```cedar
   @id("reports-on-ci-only")
   forbid (principal == Saarthi::Client::"reports", action == Saarthi::Action::"Spawn", resource)
   unless { resource == Saarthi::Node::"<the ci node's id>" };
   ```

   A node's id is in `saarthi ctl nodes`, or offered as you type on the page.
4. **Rotating or revoking** its token is a click on the page; a revoked token's open
   streams end at once.

## From Rust

`saarthi-client` is the client `saarthi ctl` and the phone's core use: a connection to the
hub that puts the app's token on every call, with the generated client and every message
re-exported. Depend on it by git revision, the same as your hub's.

```toml
[dependencies]
saarthi-client = { git = "https://github.com/leoank/saarthi", rev = "<the hub's commit>" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```rust
use saarthi_client::{Client, control::*};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let token = std::fs::read_to_string("/run/secrets/reports-token")?;
    let mut hub = Client::connect("http://hub:7700", &token).await?;

    // Which node to run on, and what the hub calls this app.
    let nodes = hub.list_nodes(ListNodesRequest {}).await?.into_inner();
    let node = nodes.nodes.iter().find(|n| n.name == "ghost001" && n.connected).ok_or("ghost001 is offline")?;
    println!("this app is {}", nodes.you); // client:reports

    // A session for job 1234, labelled so it can be found again.
    let spawned = hub
        .spawn(SpawnRequest {
            node_id: node.id.clone(),
            cwd: "/srv/reports/1234".into(),
            create: true,
            prompt: "Summarise yesterday's failures in failures.md".into(),
            labels: [("job".to_string(), "1234".to_string())].into(),
            ..Default::default()
        })
        .await?
        .into_inner();
    if !spawned.ok {
        return Err(spawned.error.into());
    }
    println!("started {}", spawned.session_id);

    // Later: this app's sessions for that job, live or ended.
    let mine = hub
        .list_sessions(ListSessionsRequest {
            include_ended: true,
            launched_by: nodes.you.clone(),
            labels: [("job".to_string(), "1234".to_string())].into(),
            ..Default::default()
        })
        .await?
        .into_inner()
        .sessions;
    for s in mine {
        println!("{} {:?} ended={}", s.id, s.status(), s.ended_ms.is_some());
    }
    Ok(())
}
```

`Client` derefs to the generated client, so every call of the control service is a method
taking its request message; `node_id` finds a node by name, and `collect_turn` waits for a
turn's result (below). `Client::with_channel` takes a channel made otherwise, such as
through a tailnet identity; `saarthi_client::endpoint` gives the phone's connect timeout
and keepalives for one.

## An example

[`crates/node/examples/app.rs`](https://github.com/leoank/saarthi/blob/main/crates/node/examples/app.rs)
is a whole app in one file: it runs a node of its own (see
[Embedding a node](embedded-node.md)) and a client in one process, finds its node among the
hub's as the app's, spawns a labelled session there under one of the hub's Claude
accounts, and prints Claude's reply when the turn ends. The hub needs the app's client
token (`reports <token>`) and its node's token with the app named
(`reports-node <token> app=reports`).

```console
$ SAARTHI_HUB=http://hub:7700 \
  APP_CLIENT_TOKEN_FILE=/run/secrets/reports-token \
  APP_NODE_TOKEN_FILE=/run/secrets/reports-node-token \
  APP_STATE=/var/lib/reports/node APP_ROOT=/srv/reports APP_CLAUDE_TOKEN=work \
  cargo run -p saarthi-node --example app -- "Summarise yesterday's failures"
Summary written to failures.md.
```

The hub's test suite runs the same code against a test hub (`crates/hub/tests/example_app.rs`).

## From other languages

Generate a client from the protos in
[`crates/proto/proto`](https://github.com/leoank/saarthi/tree/main/crates/proto/proto),
`saarthi/control/v1/control.proto` and the `event` and `node` files it imports, with your
language's gRPC tools (`grpcio-tools` for Python, `@grpc/proto-loader` for Node, `protoc`
with `protoc-gen-go-grpc` for Go). Send the token on every call as the metadata
`authorization: Bearer <token>`. There is no library of ours beyond the protos.

## Collecting a turn's result

An app that starts work and comes back for the answer need not follow the session's
stream. `AwaitTurn` waits for a turn to end and answers with how it ended and Claude's last
reply, whole:

- `end`: `stopped` (Claude finished; `reply` is its last message), `interrupted` (by a client, or
  by the person at its terminal), `killed`, `error` (the API refused it; `error` has its words) or
  `ended` (the session itself ended). By then the session's stream has everything the turn said.
- `seq`: pass it as `after_seq` to collect the next turn, after a `Prompt`.
- `after_seq` 0 is the turn after the session's latest prompt: for a new spawn its first
  turn, answered at once if that has already ended.
- `agents`: how many of the agents Claude started still work. The turn is over and takes a prompt; each that
  is done begins another turn by itself, which you collect with `seq` like any other. 0 is the last word.
- `timeout_s` (5 minutes by default, an hour at most): when it passes the answer is
  `done: false`; ask again with its `seq`.

```rust
let first = hub.collect_turn(&node.id, &spawned.session_id, 0).await?;
println!("{}: {}", first.end, first.reply);
// Then a follow-up, collected after the first turn's end.
hub.prompt(PromptRequest { node_id: node.id.clone(), session_id: spawned.session_id.clone(), text: "Now open a ticket for each".into(), ..Default::default() }).await?;
let second = hub.collect_turn(&node.id, &spawned.session_id, first.seq).await?;
```

`collect_turn` asks again each time the hub's wait times out; call `await_turn` yourself
for a deadline of your own.

Waiting is reading the session (`AwaitTurn`, in the `read` group of the hub's policies).
A held permission request blocks the turn until someone answers it; see
[Its sessions' requests](#its-sessions-requests). From a shell, `saarthi ctl wait`:

```console
$ saarthi ctl wait ghost001 <session id>             # the reply on stdout, "stopped 812" on stderr
$ saarthi ctl prompt ghost001 <session id> "now open a ticket for each"
$ saarthi ctl wait ghost001 <session id> --after 812 --timeout 600
```

## A session's agents

Claude may start agents within a session. Each `Session` lists those at work as `agents`, with what each
was asked for and did last; one whose turn is over is not done while there are any. `StreamSession` tells of
each, whole, whenever something of it is new, and has none of their steps: ask for an agent's own
conversation with its id as `agent`. In a stream an item of role `USER` is always a person's prompt; what
agents, or other sessions, send is a `MESSAGE`, which says from whom.

## Labels

A spawn may carry up to 16 labels, `key = value`, to match a session to the app's own
work: a job, a ticket, a run. Keys are 1 to 64 letters, digits or `_.-/`; values up to
256 characters. They come back on every `Session` as `labels`, a resume keeps them, and
a session a resume forks takes them too. Labels are the app's; who launched a session is
the hub's alone (`Session.launched_by`), and no request can set it.

## Its sessions' requests

A permission request or question held for an app's session reaches the owner's phone
and may be answered by the owner or the app (`Resolve`), unless the hub's policies say
otherwise: per app, the owner can leave the answering to the app and keep its requests
off the phone. The app hears of its own sessions on its `Notifications` stream either
way. See [An app's requests](../setup/hub.md#an-apps-requests).

## Finding your sessions

`ListSessions`, `History`, `Search` and `Watch` each take the same filter:

- `launched_by`: one launcher exactly (`client:reports`), or every launcher of a kind,
  ending in `:` (`client:` for every client or app, `node:` for sessions started by hand
  at a machine). `ListNodes` returns this client's own as `you`.
- `labels`: only sessions with every one of these.

`Watch` with a filter still sends every node and request update, and session updates only
for the sessions it keeps. `History` lists sessions with a transcript, so one that has not
started a turn yet is in `ListSessions` but not in `History`.

From a shell, `saarthi ctl` does the same:

```console
$ saarthi ctl spawn ghost001 /srv/reports/1234 "go" --create --label job=1234
$ saarthi ctl sessions --all --by client:reports --label job=1234
```

## Running sessions where the app runs

To run sessions on a machine of the app's own, without a saarthi daemon there, or apart
from the daemon's, the app can [embed a node](embedded-node.md).
