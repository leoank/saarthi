# ADR-0103: Control v2: a session by one id, one way to fail, one watch, and a node that can answer it

Status: proposed; amended by ADR-0104, ADR-0109, ADR-0110, ADR-0111
Date: 2026-12-25
Amends: ADR-0005, ADR-0021, ADR-0039

## Context
`control.v1` grew to 50 calls in one service, a call for each thing a client came to need. What its users do
about it today:

- **Everybody** names a session by two ids, looks the node's up by its name first, and reads two kinds of
  failure: a gRPC status, and `ok`/`error` in an answer of eight optional fields.
- **yajna's driver** is 534 lines without its tests: it opens a watch, then asks three lists, in that order
  so that nothing falls between; marks a session busy by itself; reads the last 20 lines of a session a
  second after each turn for the error it ended on, asking for a page that ends at the largest number there
  is, since a stream cannot be told to stop; and looks for a label after a start whose answer was lost.
- **The app and the TUI** each fold the same watch, and each has its own table of modes.
- **An agent or a script** cannot tell "not allowed", "not possible", "not now" and "ask again" apart but by
  English words.

Phases A and B added four things to answer for: a fork may take its machine four minutes; a node that does
not answer "may have done it all the same"; a prompt is refused while a dialog waits; and a session's end is
told ahead of its last events. And a node is to answer for its own sessions while the hub is away
(`docs/cleanup-plan.md`, 5.7), which is a second server of the same calls.

## Decision
`saarthi.control.v2` (`crates/proto/proto/saarthi/control/v2/`), in ten services: `Hub`, `Sessions`, `Requests`,
`Watch`, `Nodes`, `Accounts`, `Stats`, `Labels`, `Notifications` and `Admin`. 41 calls take the place of v1's 45
that are not an admin's. `Admin` has 14: v1's five, and what only the admin page's own HTTP calls do today.
The table at the end has every v1 call. Phase D adds `Hub.Redeem`, the other invites and sharing, in its own ADR.

**1. A session is its id.** No request has a node beside it. A request to decide is its id too. A node is named
by its id or its name, and by nothing for the caller's own machine.

**2. A call fails in one way**: a gRPC status, whose message is for the person as it is, with a `Failure` in
its details, in the envelope of `google.rpc.Status` that every gRPC library reads.

| `Failure` | A program then |
|---|---|
| `Refused {action, resource, reason}` | stops: the policies do not give it |
| `Unsupported {what}` | stops: this harness cannot, or not for a session started so |
| `WrongState {is}` | resumes one that ENDED; answers one that is WAITING, or queues the prompt |
| `Away {hub, node}` | tries later: nothing was done, as its node is not there, or has lines of a session to be forked that have not come |
| `Again` | opens the stream again from where it is |
| `Unsure` | makes the same call again if it had a `request_id`, else looks |
| `closed` (a `RequestClosed`) | shows who answered it first |

**3. A start is made once.** `Start`, `Resume`, `Send` and `Ask` take a `request_id`. The hub keeps it for a
day with what came of it, and the node keeps the command's id with its answer as long. That id is a hash of the caller
(`client:<name>`, the machine's client at the machine's own socket), the call's kind and the `request_id`, made alike by
the hub and by a node that is asked itself (`saarthi_proto::asked`); so one asked of the hub, and again of the node when
the hub went, or the other way round, is one, and the node's answer says which session came of it. The node has them on
disk (`asked` in its state directory: ids and what the answers said, no prompt, nothing lent; 5000 at most) and reads them
before it takes anything, so a restart in between changes nothing. Of what was under way when it was stopped, or what it is
told is a repeat and does not know, it says `Unsure` and does not do it twice.
Once it may have been done only its node can say that it was not: until that is linked again, as after a restart of the
hub, or when the session is over since, the answer is `Unsure` and never `Away`, and the id is kept.
The same id with something else asked is `INVALID_ARGUMENT`, and nothing is done: answered as the first was, a prompt that
never went would be said to be sent. The hub keeps a hash of what was asked for that (`asked_hash`); of what a session is
lent it goes by the names alone, as a token may be a new one each time.
What was refused is not kept, as nothing was done: the refusal is told once, and the same call again is a new try, as
after the dialog that stood in its way was answered. An id is its client's and its call's: another client's same one is
another.

**4. Every call answers within 20 seconds**, but for the streams and the two that say how long they wait. A start
whose machine is still at it answers `starting` with the session's id, and the same call again waits on. So a
phone holds no call for four minutes, and a client has one time limit.

**5. `Start` is one call**: new, or `from` a session at an item (a fork, ADR-0099). An empty field is the
parent's for a fork and the usual one else. `host` and `local` name the machine itself, as a profile and as
an account, where v1 had an empty string mean one thing and an absent one another; no profile and no account
may be called so.

**6. What a start may add** is of two kinds, each part of it a right of its own in the policies.
- `Bounds`: a system prompt after the harness's own, tools allowed, tools forbidden. They are **kept with
  the session** and hold through every resume, by any client, and in a fork that is not given others. Else a
  teacher resumed from the phone would be free of what it was held to.
- `Extras`: environment and MCP servers. They may hold secrets, so they are **neither kept nor logged**, and
  are given again at a resume; the answer's note says what a session goes on without.
- What a harness cannot do of it is refused as `Unsupported`, never dropped in silence.
- **What Claude Code does with them** ([[EXP-20261225-5g9x6m]]): it keeps none of the tool limits, so the node gives them
  again at each start, and then the forbidden hold in every mode. Allowed tools are no limit in `auto` and
  `bypassPermissions`; only the mode `dontAsk`, which has to be offered, runs those and nothing else. It keeps the
  first added prompt and ignores another, so a fork given one of its own has the recorded prompt left out.

- **As built**: the five rights are `AddSystemPrompt`, `AllowTools`, `ForbidTools`, `LendVariables` and `LendServers`, on the
  node where the session starts, in a group `beside` and not in `operate`, so that no policy written before gives them; the
  default policies give them to whoever may start one there, and an app none of them. A
  fork or a resume asks for one only where it is given another than the session has. Of `Extras` the names are kept. A mode of
  `Harness.modes` that is none of `Caps.modes`, as `dontAsk`, is one to start in and not to switch to, and is kept over a
  resume. To take a session out of it, or to fork it in another, asks for `AllowTools`: its bounds hold little
  without. A sandboxed session is lent nothing yet.
  *Mended 2026-12-28, by a review*: a fork or a resume that named no mode was asked about as if it had none, so one that had come to
  `bypassPermissions` or `dontAsk` when more was allowed went on in it past a policy that forbids a start in it. The mode is worked out
  first, and `Spawn` is asked with it, for a resume beside `Resume`. In the usual mode a resume asks for `Resume` alone, as ever, and so does
  one of a session that only plans, by whomever: a session goes on with one below it that does less than itself. A refusal names the mode and what
  goes instead.

**7. One `Filter`** for `Sessions.List`, `Requests.List`, `Watch` and `Stats`: alive or ended, words, node,
launcher (`me` for the caller), labels, labels it lacks, a directory with all under it, repository, one session. `List` is v1's
`ListSessions`, `History` and `Search`; its pages go by an opaque `next`, and only an empty one is the end.
What a caller may not see takes no place in a page and is in no `next`, which would tell of it to whoever asks for its
words, a label or a directory. What an answerer cannot judge is refused and not passed over.

**8. `Watch` is the whole of now, then what changes**: every node, the live sessions of the filter, their open
requests and drafts, `ready`, and from there each change. Whoever loses it opens it again; what was not named by `ready`
is over. A session deleted, or labelled out of the filter, is said to have `left`, which v1 never tells, and so is a node
that the caller may not see any more (`node_left`). A session that comes into the filter brings what is open on it.

**9. Each is told what it may do.** `Session.can`, `Node.can` and `OpenRequest.can_resolve` hold what this caller
would not be refused now: the policies allow it, the harness can (`caps`), and the state is one for it. A client
offers what is there and asks nothing else, neither how the session was started nor who launched it. A
decision takes about 14 µs ([[EXP-20261126-f3e5a9]]), so a page of 50 sessions with 13 acts each about 9 ms.

**10. A session says more of itself**: one `state` (idle, busy, waiting for a person, ended) for v1's status,
end and pending requests put together; how its last turn ended and the error; its model; its repository; each
label with who set it, a rule, a person or an app (4.1 of the plan). A session prompted has been told of as
BUSY by the time the call answers.

**11. Where a client is, is a cursor** that it hands back unread: `{seq, reading, record, turn}`. For
events the hub goes by the first two (ADR-0101) and a node by the third. **`Wait` goes by the turn**, the last that was
over, by the id that its node gave it, so that a cursor of the one is good at the other ([[EXP-20261225-fwr5vj]]): it has
the first end of a turn that began after that one, whether that one's own end has been told of yet or not. `Started` and
`SendResponse` give one from before the prompt, and `Wait` after it has that prompt's turn; without, a wait right after a
send could meet the turn before. For a prompt after an interrupt it names the turn that is broken off; for one that a
session at work takes, and for a queued one, the turn before the one at work, whose end is then the first. The hub writes it
down before it asks the node, so a call that is made again has the same. A cursor without a
turn, as a client makes of an event, waits from its place on.

**12. Changing sides.** When the hub goes or comes, every stream and `Wait` on a machine's socket ends with
`Again`, and the client opens it from its cursor. `Events` begins with an event of the answerer's own that
carries the part of the cursor it went on by; when it carries another, the client drops what it had. What is
sent twice changes nothing, as every fact is an upsert.

**13. `Sessions.Ask`**: an app puts a question to people on a live session that it launched. It is an open
request like any other, marked with who asked; the agent hears nothing. The call waits as `Wait` does and is made
again with its `request_id`. The question stays for a day, or as long as the app says, and the asker
withdraws it with `Resolve`, as when it was answered in the app. The hub holds it, and no node hears of it. A notification
says which app asks, and a session has at most 10 open. Of two who answer at once the first is taken, and the other is
told whose it was, as with an agent's request. Only the client that launched the session asks on it, beside the action `Ask` of the policies; the TUI and the app of v1 show and
answer it as they do an agent's question.

**14. Versions.** The package's name is the version that breaks; within it, only additions, each release with
one raising `revision` by one (2, with 0.31: `OpenRequest.tool_name`). `Hello` gives the hub's, the oldest client's it serves, and who the caller is. A
client asks for what came with a later revision only after it has said that the hub is too old for it. The
hub answers any call of `saarthi.control.v1` with "the hub is newer than this app: update the app", which an
old app shows. The hub serves v1 beside v2 until the last client here has moved (C7), and never in a release.

**15. Accounts** are one table with a provider and a kind, and one loader; `account` in every proto, flag, option
and file. A node's usual account is the node's to set (`Nodes.Set`).

## What the sketches changed
[[EXP-20261225-4b44z6]] wrote the SDK's example (21 lines), yajna's driver (162 lines, or 239 as yajna's formatter
breaks them) and a node answering for itself (22 kinds of call answered, 10 refused) against the generated types, and ran
them over gRPC. Changed by it:

- A driver has to know its ended sessions too, so a `Watch` can be asked to begin with them (`LIFE_BOTH`).
- Marking a session busy by the client overwrote the end of a short turn, and yajna's does it today. The promise in
  10 took its place.
- `Await` is a keyword in Rust; the call is `Wait`.
- A client that began at a node has no `seq`, so the first event names the record it went on from, at the hub too.
- A filter by launcher or label at a node would have shown everything: hence "refused and not passed over".
- `Kill` and `Unqueue` say in a field that there was nothing left to do, where v1 had a sentence.

And it showed three things the servers lack, for C2 and D3: a node gives its refusals to the hub as words
(`CommandResult.error`), and has to say which `Failure` it is; its outbox has one reader, and needs a second for a
`Watch` of its own; and it forgets a turn's end once the hub has it, which a stream, a `Wait` or a fork at the node needs.

## What the client library changed
`saarthi-client` was written on it (C3), and before anybody else spoke it these were changed:

- `Watch` had no word for a node that a caller lost sight of: its client went on showing it, with what it might do there.
- A `Watch` began without the drafts, so one typed while a client was not connected never came to it. And a session labelled
  into a filter was told of as WAITING, and its request never.
- "Not named by `ready`" says of a session that it has ended *or* has left, and a client that waits for its end has to know which.
  So it says which sessions it knows of (`known`), and each is named as it is, ended or not, or has `left`. One that began and ended while nobody
  listened it knows nothing of: it hands back the mark that came with the last `ready` (`since`), and those that began after it are named too. By `Sessions.List` it would be a call for
  each, with the changes since coming in between.
- A prompt asked for again after the hub had lost its answer came without a cursor, "and `Wait` goes by the latest prompt": which was the one
  before, as long as the node had not told of the new one. A test that kills both at random was given another prompt's answer.
- A start that was made, and lost with its node before the hub heard of the session, gave an id by which there was nothing. It is written
  down as one that is over.
- `timeout_s` of `Wait` and `Ask` could not say *now*: 0 meant five minutes. An app that puts a question needs its id at once, to take the
  question back when it was answered in the app. Absent is five minutes now, and 0 is how it is.
- `RequestClosed.by` was a bare name where every other `by` is a launcher (`client:phone`), so a client could not tell its own answer
  from another's by comparing it with what `Hello` calls it.
- A request that a client had just decided was open for a moment more, until its node said that it was closed: a program that decides what
  waits, and asks again, was given the same one and then told that it had answered it. Decided is closed now, in `Requests.List`, in
  `Wait` and in the session's state, as it was already for whoever decided second.

## Alternatives considered
- **v1 with fields added**: no break, and every awkwardness above stays, as the old way has to be served too. The
  owner allowed one cut-over.
- **One service of 55 calls**: a node would have to be its own judge of each; now the services it does not serve
  are refused whole.
- **What only the hub has in a service apart** (labels, drafts, `Ask`), so that a node serves whole services:
  neat for the node, and puts a session's labels where nobody looks. Five one-line refusals are cheaper.
- **Set calls folded into one `Sessions.Set`**: fewer calls, and one that half succeeds, since each is a right of its own and
  may be refused at a terminal.
- **A fork that answers at once and fails later as an ended session**: no call to repeat, but every client must
  tell a session that never was from one that ended.
- **A list of features in `Hello`**: one number says the same as long as a hub cannot be built without a part.
- **`can` as the policies' answer alone**, with `caps` beside: each client would put the two and the state together, as
  each did with `is_spawned`.
- **Secrets of `Extras` sealed at the hub**, to be there at a resume: a second store of other people's secrets for
  a convenience.
- **The bare `Failure` in the details**: ten lines less, and unreadable to any other gRPC library.

## Consequences
- Until C7 the hub serves two services from the same functions; those are what C2 splits first.
- `can` is per caller, so a watch computes it per client. A change of policies sends each watcher its sessions
  again.
- The policies' schema gains an action for each part of `Bounds` and `Extras` and one for `Ask`, and its names lose
  `ClaudeToken` for `Account`: the entity `ClaudeAccount` is `Account`, `UseClaudeApi` is `UseAccount`. A stored policy that has an
  old name is rewritten at the migration, and one that a person keeps in a file is read by today's names, as a `forbid` that
  stopped to match would allow what it forbade.
- An app that filters by itself (`me`) hears nothing while the hub is away, and is told that the hub is needed.
- `account_label` and `title_source` go from a session: nothing reads them. `killed` and `stopped` of a background task are one.
- Until C8 the hub files by a directory alone, for everybody, and knows neither who set a label nor a session's
  repository: a rule or a filter that asks for more is refused as `Unsupported`, and `Label.set` is not said.
- Since C8 `Sessions.List` finds by repository, and `Sessions.Count` (2026-12-27) says how many sessions a filter has and would have
  with another value in one part of it. A client had only what it had loaded to count by. It is one call and not a field of `List`, as a
  page further on needs no numbers; `Watch`, `Requests.List` and `Stats` refuse the repository still.
- Not in it: effort at a start, structured output (phase PHS-20261126-f3e51h item 12), a page of history from a chosen
  date. Each is a field to add when somebody needs it.

## Every call of v1
`node_id` beside a session goes everywhere; `ok` and `error` become the status; `claude_token` is `account`.

| v1 | v2 |
|---|---|
| `ListNodes` | `Nodes.List`; `tailnet` and `you` in `Hub.Hello`. `terminal` is `can` SHELL |
| `ListSessions`, `History`, `Search` | `Sessions.List`: `include_ended` is `life`, `query` is `text`, `before_ms` is `page`; `first_prompt` on the session; `spent`, `snippet`, and `seq` as `at`, on `Found` |
| `ListPending` | `Requests.List`: `tool_name` in `tool`, which is as an item shows it; `tool_input_json` is `input_json` |
| `Watch` | `Watch.Watch`; the lists before it are its beginning |
| `StreamSession` | `Sessions.Events`: `after_seq` and `reading` in `after`, `before_seq` is `before`; `follow` is new |
| `AwaitTurn` | `Sessions.Wait`: `done: false` is no `what`; `end`, `reply`, `error` in the turn's `Ended`; `seq` in `cursor` |
| `GetHealth` | `Nodes.Health` |
| `Resolve`, `AnswerQuestion` | `Requests.Resolve`, by the request, or by the session for a question left at its terminal |
| `Prompt` | `Sessions.Send`: `queue` is `when: QUEUED`; `queued` is the id in the queue |
| `Interrupt` | `Sessions.Interrupt`; `then_prompt` is `Send` with `when: INTERRUPT` |
| `Unqueue`, `Kill`, `DeleteSession` | `Sessions.Unqueue`, `Kill`, `Delete` |
| `SessionAbout` | `Sessions.Get`: `held` and `lineage`; `pid` and `transcript_path` of a session are here too |
| `SetModel`, `SetPermissionMode`, `SwitchAccount` | `Sessions.SetModel`, `SetMode`, `SetAccount` |
| `TaskOutput`, `StopTask` | the same |
| `Spawn`, `Fork` | `Sessions.Start`: `permission_mode` is `mode`, `to_node_id` is `node`, `at` and `skip_memory` in `from`; `memory_added` and `memory_kept` in `Started` |
| `Resume` | `Sessions.Resume`; `session_id` of a resume that forked in `Started.session` |
| `SetLabels` | `Sessions.SetLabels`, on several at once, all or none; the labels after, which were in `note`, are the answer |
| `GetDraft`, `SetDraft` | `Sessions.GetDraft`, `SetDraft` |
| `ListLabelRules`, `SetLabelRule`, `DeleteLabelRule` | `Labels.Rules`, `SetRule`, `DeleteRule`: `cwd_prefix` is `cwd`, `applied` is `filed`; the list is asked for |
| `Stats` | `Stats.Query`: `labels`, `node_id`, `session_id` in `filter`; `group_by` an enum and a `label`; the turns' numbers in `Turns`; the answer no longer repeats what it was asked |
| `SetKeepAwake`, `SetDefaultClaudeToken` | `Nodes.Set` |
| `ListClaudeTokens` | `Accounts.List`: the four window fields are `windows`, `usage_ms` is `windows_ms` |
| `SetClaudeTokenExpiry`, `SetClaudeTokenModel` | `Accounts.Set`, which answers the account |
| `ListModels` | `Accounts.Models` |
| `RegisterPush`, `Notifications` | `Notifications.RegisterPush`, `Subscribe` |
| `ServiceRequest`, `Terminal`, `Exec` | `Nodes.Service`, `Terminal`, `Exec`: one kind of thing a message; why it could not be opened or run is the call's failure |
| `ListShells`, `KillShell` | `Nodes.Shells`, `KillShell` |
| `ListPolicies`, `SetPolicy`, `DeletePolicy` | `Admin.Policies`, `SetPolicy`, `DeletePolicy`; the list is asked for |
| `ListRefusals` | `Admin.Refusals` |
| `EnrolAdmin` | `Admin.Invite` with `person` |

New: `Hub.Hello`, `Sessions.Ask`, `Labels.Values` (what a label is set to, so the projects there are, with those whose
sessions were never answered, which `Stats` leaves out), and the admin page's own: `People`, `Onboard`, `Offboard`, `Credentials`,
`RevokeCredential`, `AddAccount`, `RevokeAccount`, `TryPolicy`, `Activity`.
