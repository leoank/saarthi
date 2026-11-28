# saarthi-client

A client of the [saarthi](https://github.com/leoank/saarthi) hub's control service, for
apps that start Claude Code sessions on your machines, follow them and collect what they
did. It is the client `saarthi ctl` and the phone's core use: a connection to the hub that
puts the app's token on every call, with the generated gRPC client and every message
re-exported.

```rust
use saarthi_client::{Client, control::*};

let mut hub = Client::connect("http://hub:7700", &token).await?;
let node_id = hub.node_id("ghost001").await?;
let spawned = hub
    .spawn(SpawnRequest { node_id: node_id.clone(), cwd: "/srv/reports".into(), prompt: "go".into(), ..Default::default() })
    .await?
    .into_inner();
let turn = hub.collect_turn(&node_id, &spawned.session_id, 0).await?;
println!("{}: {}", turn.end, turn.reply);
```

Building it needs `protoc`. Its version follows the hub's; use the one your hub runs. See
[Apps](https://github.com/leoank/saarthi/blob/main/docs/guide/src/building/apps.md) in
the guide.
