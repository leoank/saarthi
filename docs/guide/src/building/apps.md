# Apps

An app of yours can use the hub as the phone does: start Claude Code sessions for its own
work on your machines, follow them, answer what they ask and collect what they did. It is
a client of the hub's control service, `saarthi.control.v2`, a gRPC API defined in
`crates/proto/proto/saarthi/control/v2/`.

An app is a caller of its own since 0.31 (ADR-0110). It has an owner and a **grant**: the machines, the profiles and the
accounts that it may use. It may what is in the grant and, of that, what its owner may on the day of the call. It has the sessions
that it started, and no others.

## Adding an app

```console
$ saarthi invite app reports --nodes ci --profiles yajna --accounts work --credential
The app is reports.3f9c21ab, ank's. Its token is printed this once:
sa_…
```

Put the token where the app reads it, as a secret of its deployment. Without `--credential` you get a link that is good once, for an app
that joins by itself: it makes its own secret, `sa_` and 32 random bytes, and sends the hub its SHA-256 (`Hub.Redeem`).

| | |
|---|---|
| `--nodes` | The machines where it may start sessions. There is no grant of everything, so an invite without any is refused, unless with `--own-node`. |
| `--own-node` | It may run [a node of its own](embedded-node.md) in its process, with this same credential, and start there what it likes. |
| `--profiles` | The [profiles](../setup/sandboxes.md) there. **`host`, outside any, is as much as that machine's user**: whoever may answer for a session may let it run anything. |
| `--accounts` | The accounts that its sessions run under. It never has the machine's own login. |
| `--terminal` | A shell on those machines. Without it, and with `host`, it is one step further and no wall. |
| `--bounds` | A system prompt after the harness's own, and tools allowed or forbidden. |
| `--extras` | Variables and MCP servers lent to its sessions. |
| `--person` | Whose it is; yours unless you say it. |

- **It goes by an id**, its name and random digits, that no other app ever has. Its sessions are launched by `app:reports.3f9c21ab`, which is
  what *me* stands for in a filter. When it is revoked and you add another `reports`, that one has nothing of the first.
- **Its grant is changed** by its owner or an admin (`Admin.SetGrant`), from its next call on. What its sessions do by then goes on.
- **You see its sessions** like your own, and may steer them and answer for them.
- **It ends** when its credential is revoked, or its owner is offboarded: its calls fail and its streams close. Its sessions run on, and are
  yours to end.
- What you type and have not sent is not told to it. An app has no admin work, no invites, no accounts to set.

An app from before 0.31 is **a client** of its person's, with all that the person may: with the default policies an admin's app may do everything that the
admin's phone can. It goes on as it is. To hold it to a grant, add it anew and give it the new token. The sessions it started before stay the
client's, and the new one does not see them.

From a shell script the [verbs](../using/verbs.md) do it without any library: `saarthi start … --wait --json`.

## From Rust

`saarthi-client` is the library for it. Depend on it by git revision, the same as your
hub's.

```toml
[dependencies]
saarthi-client = { git = "https://github.com/leoank/saarthi", rev = "<the hub's commit>" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

```rust
use saarthi_client::{On, connect};

#[tokio::main]
async fn main() -> Result<(), saarthi_client::Failure> {
    let hub = connect().await?;
    let mut s = hub
        .start(On::node("ghost001").dir("/srv/reports/1234"))
        .create()
        .prompt("Summarise yesterday's failures in failures.md")
        .label("job", "1234")
        .await?;
    println!("started {}", s.id());
    println!("{}", s.wait().await?.reply);

    s.send("Now open a ticket for each").await?;
    println!("{}", s.wait().await?.reply);
    Ok(())
}
```

`connect` takes the hub's address from `SAARTHI_HUB` (`http://hub:7700`) and the token from
the file that `SAARTHI_TOKEN_FILE` names. Without the address it goes by [this machine's node](../setup/node.md#the-machines-own-socket):
with a token file as the client that this is, and with neither as the machine's owner, which is good for a tool of your own; a service has a
client of its own, so that you can see what it does and end it. A token that is no longer good is an error there too. `connect_to` takes both, `Hub::at` too, for a
program that may start before its hub does, and `Hub::over` a channel made otherwise, such
as through a tailnet identity. A token from a file is read again when the hub does not know
it any more, so it can be changed while the app runs.

What the library takes care of, so that your app does not:

- **Nothing is done twice.** A start, a prompt, a resume and a question have an id of their
  own. When no answer comes, the same is asked for again by the same id, and the hub and
  the machine do it once. Give one yourself (`.request_id("job-1234")`) and an app that was
  itself restarted finds the session it had started, for a day. The same id with
  something else asked is `Invalid`, and nothing is done.
- **A hub that is away for a moment is waited for**: a call for 30 seconds
  (`hub.patience(…)`), and what you wait for, follow or watch for as long as you hold it.
- **`wait` after a prompt is for that prompt's turn**, not for the one before.

`cargo doc -p saarthi-client --open` has all of it, with examples.

## When a call fails

Every call fails with a `Failure`, whose words are for a person and whose kind says what
your app can do:

| `Failure` | What it means | What to do |
|---|---|---|
| `Refused` | the hub's policies do not give it to this app | have them changed; asking again does not help |
| `Unsupported` | the session's harness cannot do `what` | do without |
| `WrongState` | the session `is` ended, or waits for a person | `resume` it; or answer it, or send the prompt `queued()` |
| `Closed` | somebody else decided the request: `closed.by` | nothing |
| `Away` | the machine, `node`, is not connected; nothing was done | try later |
| `Unreached` | the hub did not answer; nothing was done | try later |
| `Unsure` | it was asked for, and nobody can say what came of it | ask again with the same `request_id`; without one, look first |
| `Unauthenticated` | the hub does not know the token | give it another |
| `NotFound`, `Invalid` | there is no such thing, or it makes no sense | correct the call |
| `Outdated` | the hub or the app is too old for the other | update the one it names |

## Collecting a turn's result

An app that starts work and comes back for the answer need not follow the session.
`wait` waits for a turn to end, for as long as that takes, and gives a `Turn`:

- `end`: `Done` (`reply` has the agent's last message, whole), `Interrupted`, `Killed`,
  `Error` (the model's API refused it; `error` has its words) or `Ended` (the session itself
  ended).
- `agents`: how many of the agents that it started still work. The turn is over and the session takes a
  prompt; when they are done another turn begins by itself, which the next `wait` gives. 0 is the last word.

The next `wait` is for the next turn. For a session that your app did not just start,
`hub.session(id)` is the handle, and its first `wait` is for the turn after the latest
prompt, at once if that has ended. For a limit, put `tokio::time::timeout` around it: the
next `wait` goes on from the same place. `wait_or_asked` also returns when the session comes
to wait for a person.

A held permission request blocks the turn until someone answers it; see
[Its sessions' requests](#its-sessions-requests). From a shell, `saarthi ctl wait`:

```console
$ saarthi ctl wait ghost001 <session id>             # the reply on stdout, "stopped 812" on stderr
$ saarthi ctl prompt ghost001 <session id> "now open a ticket for each"
$ saarthi ctl wait ghost001 <session id> --after 812 --timeout 600
```

## Following a session

`s.items()` is what is said and done in it, as a person reads it: prompts, answers, tool
calls. `s.events()` has everything: turns, usage, state.

```rust
let mut items = s.items().last(20).follow(); // or `.all().await?`, for what there is now
while let Some(item) = items.next().await {
    let item = item?;
    println!("{:?} {}", item.role(), item.text);
}
```

A tool call comes again under the same `id` once its result is there. The stream goes on
over a hub that is restarted, without a gap; `items.place()` is where your app is, and
`s.items().after(place)` goes on from there another day. It ends with a `Failure` when the
session is deleted, or your app may not read it any more.

## Watching all of them

```rust
let mut watch = hub.watch(mine()); // the sessions this app launched; a filter for others
while let Some(change) = watch.next().await {
    match change? {
        Change::Session(s) => println!("{} is {:?}", s.title, s.state()),
        Change::Request(r) if r.can_resolve => hub.allow(&r.id).await?,
        Change::Away(why) => eprintln!("{why}"),
        _ => {}
    }
}
```

It begins with all there is, then `Ready`, then each change: of machines, sessions, requests
and drafts. When the connection breaks it says `Away`, and once it is back it tells what
changed meanwhile, a session's end among it. `watch.keep()` keeps the whole for you instead, to look at from
any thread.

`session.commands()` has what a prompt to this session may begin with, as its agent says it at that moment: skills, files with prompts and
the agent's own, each with a name (without the `/`), a description, a hint for the words after it and whose it is. Send one as any prompt, `/name words`. Where nobody can say, as of
a session that was started by hand without `saarthi run` or one of Codex, there are none, and `unlisted` says why; that is no error. **Show the texts and run nothing of them**: a project's files
say what is in them. A hub before revision 5 has no list either. <!-- crates/hub/tests/slash.rs; the real Pi in pi.rs -->

`session.can` has what your app would not be refused on a session now, `node.can` the same of
a machine. A session is `Idle` up to two seconds before `last_turn` and `last_reply` say how
its turn ended; `wait` has the end that belongs to a prompt. With `waits` set it is `Busy`, and what it does is wait for
its turn at a quota. A turn or an agent that failed as a quota was used up has `at_quota`: which one, of which account. With an empty `quota` it was none: the account may not be used any more, and another one is what helps.

## Everything else

Each call of the hub's API is there with its messages in `saarthi_client::v2`. `hub.ask`
makes one that reads or sets something, again when no answer comes, and `hub.act` one that
must not be done twice:

```rust
let ask = v2::SetLabelsRequest { sessions: vec![id], set, ..Default::default() };
hub.ask(ask, |c, r| async move { c.sessions().set_labels(r).await }).await?;
```

## Examples

In [`crates/client/examples`](https://github.com/leoank/saarthi/tree/main/crates/client/examples),
each run by the hub's own tests or as short as this page's:

```console
$ export SAARTHI_HUB=http://hub:7700 SAARTHI_TOKEN_FILE=/run/secrets/reports-token
$ cargo run -p saarthi-client --example job -- ghost001 /srv/x   # start, interrupt, answer what is asked
$ cargo run -p saarthi-client --example follow -- <session id>
$ cargo run -p saarthi-client --example answer
```

`teachers.rs` there is a whole driver: by it another program, yajna, runs the teachers of its
lessons. And [`crates/node/examples/app.rs`](https://github.com/leoank/saarthi/blob/main/crates/node/examples/app.rs)
is an app with a node of its own in the same process (see
[Embedding a node](embedded-node.md)): it starts a labelled
session there under one of the hub's Claude accounts, and prints Claude's reply. It needs one credential, of an app
that may have its own node (`saarthi invite app reports --own-node --accounts work --credential`).

```console
$ SAARTHI_HUB=http://hub:7700 SAARTHI_TOKEN_FILE=/run/secrets/reports-token \
  APP_STATE=/var/lib/reports/node APP_ROOT=/srv/reports APP_ACCOUNT=work \
  cargo run -p saarthi-node --example app -- "Summarise yesterday's failures"
Summary written to failures.md.
```

## From other languages

Generate a client from the protos in
[`crates/proto/proto`](https://github.com/leoank/saarthi/tree/main/crates/proto/proto),
`saarthi/control/v2/` and `saarthi/event/v2/`, with your
language's gRPC tools (`grpcio-tools` for Python, `@grpc/proto-loader` for Node, `protoc`
with `protoc-gen-go-grpc` for Go). Send the token on every call as the metadata
`authorization: Bearer <token>`. There is no library of ours beyond the protos, so what the
Rust one takes care of is yours to do:

- Give every `Start`, `Send`, `Resume` and `Ask` a random `request_id`, and when no answer
  comes, or the failure is `Unsure`, or `Started.starting` is set, make the same call again.
- Read why a call failed from `grpc-status-details-bin`, a `google.rpc.Status` with a
  `saarthi.control.v2.Failure`.
- Give `Wait` the `cursor` of `Started`, `SendResponse` or the last `WaitResponse`, whole.
- Open `Events` again with `after`: the last event's `seq` and `from_record` with the
  `reading` of the stream's first event. When the new stream's first event has another
  `seq`, drop what you had.
- Open `Watch` again with the ids of the sessions you know (`known`) and the `mark` of the
  last `ready` (`since`). What is not named by the next `ready` is no more.

## A session's agents

Claude may start agents within a session. Each `Session` lists those at work as `agents`, with what each
was asked for and did last; one whose turn is over is not done while there are any. `s.events()` tells of
each, whole, whenever something of it is new, and has none of their steps: `s.items().agent(id)` is an
agent's own conversation. An item of role `User` is always a person's prompt; what
agents, or other sessions, send is a `Message`, which says from whom.

## Labels

A spawn may carry up to 16 labels, `key = value`, to match a session to the app's own
work: a job, a ticket, a run. Keys are 1 to 64 letters, digits or `_.-/`; values up to
256 characters. They come back on every `Session` as `labels`, a resume keeps them, and
a session a resume forks takes them too. Labels are the app's; who launched a session is
the hub's alone (`Session.launched_by`), and no request can set it.

## Its sessions' requests

A permission request or question held for an app's session reaches the owner's phone
and may be answered by the owner or the app (`hub.allow`, `hub.deny`, `hub.answer`), unless the hub's policies say
otherwise: per app, the owner can leave the answering to the app and keep its requests
off the phone. The app hears of its own sessions on its `Notifications` stream either
way. See [An app's requests](../setup/hub.md#an-apps-requests). An app that decides by the tool reads
`tool_name`, which has an MCP tool's server in it (`mcp__mail__send`); `tool.name` is for showing and
has only `send`. A hub of 0.30 leaves `tool_name` empty.
**Show a person all of what they allow.** `call.what` is what it is about, every line of it, `call.others` all that it is
given besides and nothing else says, and `call.sandbox_off` that it is made outside the agent's own sandbox; `background`,
`timeout_ms` and `everywhere` (an edit of each place that has the text) are said there too. `call.change` has what an edit or a
write would change, whole, where `tool.detail` is cut when it is long. `call.about` is the agent's
word of it, and no more than that. A hub of 0.30 has no `call`: `input_json` has everything there.

An app can put a question of its own to people, on a session of its own. It shows on the
phone like any other, with the app's name, and the agent hears nothing of it:

```rust
let asked = s.ask([question("Which lesson next?", ["Loops", "Traits"])]).await?;
let next = asked.answered().await?; // `asked.withdraw()` takes it back
```

## Finding your sessions

`hub.sessions`, `hub.requests` and `hub.watch` take the same `Filter`, whose parts must all
hold:

- `launched_by`: one launcher exactly (`app:reports.3f9c21ab`), every launcher of a kind, ending
  in `:` (`app:`, `client:`, `node:` for sessions started by hand at a machine), or `me`, which is what `mine()` gives.
- `labels`, with every one of these, and `without`, with none of these.
- `life`: live, ended or both; `node`; `cwd`, a directory and all under it.
- `text`, for `hub.sessions` and `hub.count` alone: every word of it was said in the session.
- `remote`, for the same two: the repository that it began in, as `github.com/some/app`.

```rust
let job = Filter { labels: [("job".into(), "1234".into())].into(), ..mine() };
for s in hub.sessions(job).await? {
    println!("{} {:?} {}", s.id, s.state(), s.title);
}
```

To offer a choice with its numbers, ask `hub.count(filter, &["job"])`. Beside the `total` it says for each machine, launcher, person,
repository and value of the label how many sessions there would be with that one chosen instead, as the rest of the filter stands. It gives
`None` at a hub before 0.32: show no number then.

From a shell, `saarthi start` and `saarthi ls` do the same. `saarthi ctl` speaks an older interface, which is not for apps.

```console
$ saarthi start ci /srv/reports/1234 "go" --create --label job=1234
$ saarthi ls --all --by me --label job=1234
```

## Running sessions where the app runs

To run sessions on a machine of the app's own, without a saarthi daemon there, or apart
from the daemon's, the app can [embed a node](embedded-node.md).
