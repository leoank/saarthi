# saarthi-client

Apps on [saarthi](https://github.com/leoank/saarthi): start sessions of a coding agent on
your machines, say something to them, wait for what they answer, follow what they do, and
decide what they ask a person.

```rust
use saarthi_client::{On, connect};

let hub = connect().await?; // $SAARTHI_HUB, with the token in the file $SAARTHI_TOKEN_FILE
let mut s = hub.start(On::node("ghost001").dir("/srv/x")).prompt("go").label("job", "42").await?;
println!("{}", s.wait().await?.reply);
s.send("now open a ticket for each").await?;
println!("{}", s.wait().await?.reply);
```

What is asked for is done once, however often the hub or the network fails in the midst of
it; what is waited for, followed or watched goes on by itself where it was; and a failure
says what became of the call.

In `examples/`: `job` starts one, interrupts it and answers what it asks, `follow` prints a
session as it goes, `answer` decides requests, and `teachers` is
[yajna](https://github.com/leoank/yajna)'s driver of its lessons' teachers.

Its version follows the hub's; use the one your hub runs. See
[Apps](https://github.com/leoank/saarthi/blob/main/docs/guide/src/building/apps.md) in
the guide. The client of the older API, `Client`, is beside it until saarthi's own programs
have moved.
