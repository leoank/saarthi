# saarthi architecture

The system as it is in the code today. A change that makes a sentence here false changes the
sentence in the same commit. Why something is so is in the decision record it names
(`decisions/`), what was measured in the experiment (`[[EXP-…]]`, under `notes/`), and how to
use it in the guide (`guide/`). What is planned is in `cleanup-plan.md`; what is missing or
known to be wrong is the last section here.

## 1. What it is

saarthi watches and steers coding-agent sessions on many machines. A daemon on each machine
reports to one hub; the hub records every session, passes a person's decisions back to the
machine that holds the session, and is all that clients talk to.

It is a layer for others to build on: **machines, sessions, events, requests, identity,
credentials**. It does not know what a task, a worktree or a review is. What a session
changed, for one, is yajna's to show (ADR-0095).

Scope: Claude Code is the only harness, Android the only phone. One person owns the hub;
others can be onboarded, in roles.

## 2. Topology and trust

```
 clients                          hub                               machines
┌───────────────────┐  gRPC   ┌──────────────────────┐   gRPC   ┌───────────────────────────┐
│ app (Compose)     │◄───────►│ saarthi-hub          │◄─────────│ saarthi-node serve        │
│ saarthi tui, ctl, │ control │  control service     │   node   │  hooks, transcripts,      │
│  connect, cp      │ service │  node service        │  service │  registry, spawner        │
│ apps (client      │         │  SQLite, Cedar       │ (one     │ saarthi-node shells serve │
│  crate or protos) │         │  Claude API relay ───┼─► api.   │ claude, claude, …         │
└───────────────────┘         │  admin page (HTTPS)  │ anthropic├───────────────────────────┤
                              └──────────────────────┘ .com     │ an app embedding a node   │
                                                                └───────────────────────────┘
```

| Part | Crate | What it is |
|---|---|---|
| Hub | `hub` | One binary, `saarthi-hub`: both gRPC services, the record, policy, the relay, notifications, the admin page |
| Node | `node` | `saarthi-node`: the daemon (`serve`), the shell holder (`shells serve`), `hooks`; and a library an app embeds |
| Command line | `cli` | `saarthi`: `tui`, `ctl`, `run`, `connect`, `cp`, `agent` |
| Harness | `harness` | What one coding agent is, with no IO: how it is started, what is said to it and what it says, its records and what they mean (ADR-0100). Claude Code is the only one |
| Shared client logic | `core` | Used by the app through UniFFI and by the TUI directly |
| Client | `client` | The library for apps, on control v2; beside it v1's client, which `saarthi ctl` and `connect` still use |
| Wire | `proto` | The `.proto` files and the Rust generated from them, committed so that no build needs `protoc`; a test holds the two together |
| Tailnet | `tailnet` | One tailnet identity in the process, through libtailscale |
| Chores | `xtask`, `uniffi-bindgen` | `cargo xtask bump` and `cargo xtask tokens`; the Kotlin bindings |
| App | `android/` | Compose; a Gradle module per part (section 9) |

`saarthi` and `saarthi-node` ship in one package, since `saarthi run` and the daemon speak a
protocol of their own to each other.

**Nodes dial the hub**, never the other way (ADR-0003). A node holds one bidirectional `Link`
stream and needs no open port. It registers its name, version, live sessions, held requests,
spawn roots, launch profiles, services and whether it offers a terminal; then events,
sessions and health go up, and acks and commands come down. Answers that are streams of their
own (a service's body, a terminal, a command's output, an API request) are calls the node
dials beside the link, on one other connection (`hub_client.rs`).

**Two kinds of node** (ADR-0080), built by the same `saarthi_node::Node`:

- *The machine's*, one per user per machine: `saarthi-node serve`, with
  `~/.local/state/saarthi` as its state directory. It alone watches the user's `~/.claude`,
  serves `saarthi run` and offers the terminal.
- *Embedded* in an app, any number to a process. It sees only the sessions it starts, in a
  Claude config directory of its own. Everything it writes or binds is under its state
  directory, which one node locks (`node.lock`, by a lock that no child inherits, so that one which was
  killed leaves none behind); nothing else in the library is the process's.
  libtailscale, mxc and libghostty-vt are cargo features, on by default for the daemon; an app
  turns them off and names what it wants (ADR-0094, [[EXP-20261222-rr5m5s]]).

**Who trusts whom.** The hub knows a caller by its bearer token and takes nothing a caller
says of itself: a node's name, its app, and who launched a session are the hub's own record
(ADR-0082). A node trusts the hub completely: whoever controls the hub can start sessions
under its spawn roots, prompt any session and, with `--terminal`, run anything as the node's
user. The hub trusts a node for its own sessions only. An app is a client of a person's and may
do what the person may. A session is given no credential of saarthi's. gRPC is plain HTTP/2
without TLS, so the hub's port belongs on a tailnet or on loopback.

**What a node tells besides sessions.** Every 30 s it samples the machine: CPU, load, memory,
disk, network, claude processes, battery, and the GPU on macOS ([[EXP-20261016-rq1409]]). The
hub keeps the series (ADR-0007); a sample taken while the link is down is lost. When keep-awake
is on, the node holds the machine out of idle sleep while a session is busy, with `caffeinate`
or a logind lock (ADR-0031, 0045); one that only waits for a person does so for an hour, each its own. `--ignore-cwd` leaves a directory's sessions out altogether
(ADR-0028).

**What survives what.**

- *The hub restarts*: nodes reconnect with backoff (1 to 30 s) and resend what was not acked.
  Sessions and requests are rows, so the hub loses neither. A session under a hub account
  retries its API request; an outage over about two minutes ends the turn
  ([[EXP-20261114-d82rcz]]).
- *The node restarts*: the sessions it spawned end, as it owns their input; a session at a
  terminal runs on and is found again. Queued prompts are lost; what the hub had not
  acked goes again. Shells are the holder's and stay.
- *The link drops*: events wait in the node's buffer (200,000 by default; beyond it the oldest that is
  in no transcript is dropped).

## 3. A session's life, by how it was started

`Session.launch` says how a session came to be, and with its profile and node that decides
what can be done with it.

| | Bare | Wrapped | Spawned | Sandboxed | Embedded |
|---|---|---|---|---|---|
| Started by | `claude` in a terminal | `saarthi run` in a terminal | a client, on a node | a client, naming a sandboxed profile | a client, on an app's node |
| Process | the person's | under a PTY `saarthi run` owns | `claude -p`, stream-json on stdin and stdout, through the login shell | the same, under seatbelt, with no login shell | as spawned, or under a profile |
| Claude's config directory | the user's | the user's | the user's | `<profile's state>/s/<id>/claude` | `<node's state>/claude` |
| Credential | the machine's login | the node's default account, a named one, or the machine's login | the account picked, else the node's default, else the machine's login | a hub account, or the profile's token file | a hub account only, or under a sandboxed profile its token file |
| Permission request held | 120 s | up to 540 s, let go by a keystroke | up to 540 s, then denied | as spawned | as spawned |
| Question answered from a client | while it is held | while held, then by keys typed into the dialog | a tool the node serves, up to 24 h | no question tool | as spawned |
| Prompt | the messaging socket: arrives as a peer's message | typed at the terminal | a `user` line | a `user` line | as spawned |
| Interrupt | no | Escape, typed | control request | control request | as spawned |
| Kill | SIGTERM | SIGTERM, then SIGKILL after 5 s | interrupt, input closed, then killed after 5 s with its tools' process groups | as spawned | as spawned |
| Model, effort | no | `/model`, `/effort`, typed | control request | control request | as spawned |
| Permission mode | shown | Shift+Tab, typed; not to bypass | control request; bypass only if started in it | control request | as spawned |
| Account switched while it runs | no | under a hub account | under a hub account | under a hub account | under a hub account |
| Stop a background shell | by asking Claude | by asking Claude | control request | control request | as spawned |

Refusals say why, and clients show the reason as it is. In the node the table's columns are three
kinds of one trait (`SessionControl`, `control.rs`): spawned, wrapped and bare.

**What a start adds** (ADR-0103; v2's `Bounds` and `Extras`). A prompt after the harness's own, tools allowed and
tools forbidden are kept on the session's row, as Claude Code keeps no tool's limit, and given to the node at every
start: a resume by anybody, and a fork that is not given others. A session started in a mode that nothing
switches to, `dontAsk`, goes on in it, since only there an allowed list is a limit; to take it out of that asks for
`AllowTools`. Pi and Codex know no setting of their person's for it (`Harness::usual_mode`): theirs go on in the mode that they were in, and a switch to one that asks less than the usual is judged as a start in it would be. Codex takes other rules between two turns (`thread/settings/update`), and refuses while one is at work; one that says it goes by rules we do not know is ended. Variables and MCP servers may hold secrets: the hub keeps their names, to say what a resume goes on
without; the node writes the servers to a file of the user's alone (`lent/` in its state directory), which is gone when
the session ends, or when the next node starts after one that was killed, and refuses both for a sandbox. Each part is
an action of the policies.

**Starting one from a client** (`Spawn`). The hub checks the caller, picks the account and the
model, chooses the session's id, refuses it where a quota of the account is used up, writes a `launches` row (who, labels, what it runs under) and sends the command.
The node takes a directory under one of its spawn roots, by canonical path, and makes a
missing one when asked. A spawned session gets the node's hooks with `--settings`, which goes before a project's own
settings: `disableAllHooks` and `allowedHttpHookUrls` of a project do not keep them from being called (`claude/held.rs`), and the person's own `disableAllHooks`
is left as it is and told in the session. So its
requests reach the node whatever the user's settings say ([[EXP-20261106-qt94y4]], ADR-0037).

**Whose settings it goes by** (ADR-0114, `trust.rs`). Claude Code asks at a terminal whether a folder is trusted, and without one follows the repository's hooks,
servers and variables unasked ([[EXP-20261226-pd5shb]]). So at each start, resume and fork the node looks at what the folder has run, by its harness's `Follows`: every file of each `.claude` in it and each `.mcp.json`
(`found.rs`, a walk by names in four threads, on a thread of its own and with a budget for all that a look may take), but for a text that is shown to run nothing ([[EXP-20261227-b85b7e]]), and the files of the folder that any word in those names. Where a person trusted all of it, it follows; else Claude Code is started with `--setting-sources user`, and `--add-dir` for
`CLAUDE.md` and the rules ([[EXP-20261227-5gr038]]), and the session has `State.unfollowed` and a notice. The trust is the machine's, `trusted.json` in the state directory: a folder, a harness, who and when, and of
each file up to 32 hashes, so that branches ask nothing. A folder that Claude Code has as trusted (`.claude.json`, read and never written) is taken in as it is at its first start, unless its settings name where the requests go or a key. `Nodes.LookAtFolder` shows what a folder would run, with the text of its programs from the read that is hashed, and
`Nodes.TrustFolder` trusts what was `seen` there, or takes it back; both ask for `TrustFolder`, which is a person's and is in the schema for no app and no session. A harness that goes by nothing of a folder, as Pi, has no `Follows`.

**Whether the model answers** (`unanswered.rs`, [[EXP-20261228-0230a4]]). Each driver says from its stream whether the model was asked, is heard, refused, or has nothing to do (`Signal::Model`); for that Claude Code is started with `--include-partial-messages`. The reader of the stream keeps the time, and after one, two or five minutes tells `State.unanswered`, once, and once that it is over. What a request waits at the hub for its turn at a quota is not the model's time: the session's proxy hears of the wait (`Proxy::waiting`), and the time begins anew when it is over. It belongs to the turn at work: the hub drops it at each beginning and end of one, so that nothing stays of a node that died, tells its age by its own clock, and leaves it out unless the session is busy and none of its requests waits at a quota.

**Requests** (ADR-0013). A PermissionRequest hook blocks Claude Code until it is answered, and
the dialog is on the terminal at the same time. The node holds the hook, reports a
`PendingRequest`, and answers with the resolution a client sends. What is held is a call for a
decision, whatever asked, and the harness puts the decision in its own words. Everything else that
ends a hold leaves the dialog to the terminal: the hold running out, the session ending, or a
keystroke at a wrapped terminal. Claude Code queues that keystroke until the hook returns, so
it then answers the dialog, and no idle timer is needed ([[EXP-20261016-rq1401]]). A
terminal's own replies to queries do not count as keystrokes (ADR-0023). Ten seconds after the
node finds the hub gone, a session with a terminal is let go and not held again until the hub
is back; a spawned one waits, having nowhere else to ask. A hub that closes the link is found
gone at once, one that vanishes by the link's pings, within 25 s. The hub tells the clients and the phone
of a request once, whether it hears of it as the node registers, by itself, or both.

**At a dialog** nothing is typed but its answer: a prompt, a mode or a model switched is
refused, since claude takes the keys for the answer ([[EXP-20261224-rb1yjt]]): `1` lets a call
run, and an Enter picks a question's first option. An answer is typed once, and each of its keys
only while its own question waits: a question alone takes its pick at once, and the next dialog
would take what follows. A terminal is typed at in turns, one after the other: the node keeps
the time a wrapper needs for what it was given, looks at the requests it holds and at claude's
registry entry, and types. A dialog that opens in the milliseconds after cannot be seen. A
queued prompt waits, and an interrupt refuses the dialog before the prompt that comes with it.

**Prompts that wait** (ADR-0062). A prompt sent with `queue` to a busy session stays in the
node's memory and goes when the session is next idle, one per turn. The app queues; the TUI
and `ctl` send at once, and the TUI shows the queue and can send or drop its first. What a harness cannot take yet
(`Driver::takes`), as a prompt while Pi compacts, waits there too though nobody asked for it; the hub then gives the place
after the turn that runs to wait from. A command that is over before the node looks holds up nothing: the turn that ended
since says that it was taken. A prompt that comes while one waits there that was to go at once goes behind it. The place to
wait from is after the first turn since the last one that was over when the prompt came: what runs has none yet when it is a
command. What a line holds when its session ends, or the node, is said in the conversation. **What is typed at a terminal**
is text and no keys (`Terminal::typed`, which the hub asks too, for a node of before 0.33): a control character is refused, line ends and tabs are made plain, and what nobody
sees is left out, as Claude Code would keep such a prompt in its box and take the next one behind it ([[RUN-20261229-4d9kmr]]).

**Resume** (`Resume`, ADR-0036, 0099) continues an ended session under its own id, always
headless, on the node it ran on, in the directory its transcript belongs to, whatever directory
it changed to since; claude looks for it nowhere else. The hub names the last line it holds of
the session's own thread. A node whose transcript has it writes nothing; one whose transcript
lacks it adds the hub's later lines; one with no transcript writes the hub's copy. Where that
cannot be, as the two copies went different ways or the transcript's directory is gone, the
node leaves its own alone and says so, and the hub forks what it has. Two copies are never
merged.

**Fork** (`Fork`, ADR-0099, 0096, [[EXP-20261224-g67txn]]) makes a new session on any node from
another's conversation up to a point, through the same choice of account, model, profile and
policy as any start. It stays in its parent's profile unless told, and is refused where there
is none of that name.

1. The hub asks the parent's node for the project's memory files, how its directory stands
   (branch, commit, uncommitted changes) and the id of the transcript's last line, and waits up
   to five seconds to hold that line: a turn's end is reported before its last lines are
   written.
2. It finds the point (`hub/src/fork.rs`): the item `at` names, else the parent's end, or,
   while the parent works, the end of its last finished turn. The answer's note says which turn
   was left out or cut.
3. It writes the fork down before the target is asked: the parent, the point, who forked it and
   from which node. The fork reads the parent's events through it from then on (section 7).
4. The target writes the transcript, from the parent's own file where it has it and else from
   the hub, which gives a node what its own sessions inherit and nothing else of another's. The
   old directory (the one the session belongs to, by its transcript's path, whatever directory
   it has changed to since), home and config directory, and the names claude makes of them,
   become the target's in every string of every line but signed thinking and encoded data; each
   stretch of a fork of a fork moves from where it was said. The system prompt and the
   environment claude recorded, which name the old place, stay behind. Into the session's own
   directory on its own machine the lines go as they are, but for the session's id.
5. A line of the node's own ends it, for the model and shown to people: where the conversation
   took place and where it goes on, each with its branch, commit and changes, and nothing else.
   Before it goes a result for each call the fork is cut off from, that its outcome is unknown:
   claude writes one only for a call that comes last, and would leave this one out
   ([[EXP-20261225-1brvhb]]).
   Git is not asked for the changes of a sandboxed session's directory, as it would run what
   the repository's configuration names.
6. The memory is added to the project's there, overwriting nothing, unless the fork is to leave
   it; the answer lists the files. Then it resumes.

**One way to write a conversation** (`restore.rs` in the node, ADR-0099), for a resume and a
fork alike: a line at a time, so that the largest transcript takes the memory of its longest
line; into a file beside the one meant, which takes its place once its last line is the one
that should be there. An id that has a transcript here already gets no second one. A file that
is added to is hashed before the hub is asked and again before it is replaced, and stays beside
the new one as `<id>.jsonl.before`. What was written the node marks as held by the hub, and
never sends.

The hub waits four minutes for a fork or a resume, as the node may have the whole conversation
to fetch; the node gives the fetch up after three, before it starts anything, so the hub's
answer is what happened.

**Names.** A session has one id, `s_` and 24 random hex digits, unique across nodes and kept for
good: made by the hub for a start that goes through it, by the node for a session it finds, the hub
away included. The harness's own id is an attribute (`Session.harness_session`). Inside the node a
session goes by its harness's id, as its files and hooks do, and the link translates both ways
(`ids.rs`, which keeps them in `session-ids` in the state directory). The hub takes a node's id as
it is, unless it knows the harness's session under another: then the node lost its state, and is told
the right one as it registers or as it reports the session. An id that the record has as another node's it
takes from no message (`Db::may_name`; the table in ADR-0110 has each): a node speaks of its own sessions alone.

**Ending.** The node sees a spawned process exit, a pid leave the registry, or a SessionEnd
hook. When a node registers, the hub ends every session it has as live that the node does not
report. What an older link of the node still held is dropped first: it is older than the registration, and
the node sends its events again.

## 4. The harness

`crates/harness` is the one place that knows Claude Code's words (ADR-0100). Each session is of the harness named for it when it started
(`Session.harness`), of those its node offers: `claude-code`, and `pi` and `codex` where there are such. It says so as it registers, and by `Harnesses` on the link that there is when one is found after that.

### Events

A node sends facts, in no harness's words, and beside them the harness's own lines as records
(`saarthi.event.v2`, ADR-0101). An `Event` is one arrival: `{session, seq, time_ms, from_record, facts}`,
all the facts read from one record, or what the node alone knows. `seq` is the hub's, per session.

| Fact | Known by | What |
|---|---|---|
| `Item` | its id | what a person reads; said again, it adds what it has: a call, its result, what a hook knew of it. A USER one is a person's prompt; what else is sent to a model is a MESSAGE, with who sent it |
| `Turn` | its id | it started, or how it ended with its reply whole |
| `Usage` | its message | tokens by kind, those written to the cache for an hour told apart, the largest output counting |
| `Agent` | its id | an agent within the session: what for, its kind and model, who started it, how it stands |
| `AtWork` | the latest | which agents work, as a hook lists them; no client is sent one |
| `State` | what it sets | title, branch, parent, context, queue, quota windows, a model switched to, up to which end of it all is said |
| `Request`, `RequestClosed` | its id | a tool call held for a person, and how that ended |
| `Before` | first on a client's stream, stored nowhere | what the messages before it cost, by model, and the hub's reading (section 7) |

| Record | Its id | What |
|---|---|---|
| `LINE` | the line's own | the lines a conversation is chained through |
| `HOOK` | the node's | the bodies of Stop, StopFailure, UserPromptSubmit, SessionEnd and Notification |
| `BEFORE` | the call's | a file before an edit, where the call's line lacks it |
| `AGENT` | the agent's | the small file Claude Code keeps beside an agent's lines, which says who it is |

The bodies of the tool hooks are neither sent nor stored: the lines have them, but for how long a call
took and in which mode, which go on the call's item.

- **Once, in order.** A node numbers what it sends from the clock in microseconds, so a restart
  never reuses a number (ADR-0019), and above what the hub or its own state has when the clock went back;
  that number is for acks alone and no client sees it. A record is
  known by its kind and id. The node keeps how far the hub has acked each file
  (`transcripts.json`) and after a restart sends only the lines past it (ADR-0090,
  [[EXP-20261216-jbnhg2]]); and what is not acked, for a restart to send, in `unacked`, which begins with the last number acked
  before it, at most 64 MB,
  from which lines are left out first as they can be read again. A transcript is read no more than
  20,000 lines and 1 MB ahead of the acks, so a hub that is away for long costs none of them, and
  little memory; and while a node sends everything again, a line of a session that runs waits behind that one
  megabyte and no more, but for its own session's earlier lines, which go first.
- **Requests are said twice.** At once, beside the events, for whoever is to answer; and with their end as facts
  among the events, which wait for a hub that is away. So one that was asked and answered at the machine meanwhile is
  on the record too, with who answered and how. The hub takes in what it lacks, and for one that it had closed as gone
  when the node came back it takes how it ended.
- **A second reader** (`heard.rs`), for whoever answers at the machine while the hub is away: each event as it is said,
  and of each session its last record and its latest eight turns, as a cursor names them. `Outbox::hub` says how the
  hub stands: here, once it has what waited for it when the node linked (or 30 s after); or away, since when, and
  whether it refuses the node.
- **A hub that has less than it had**, by the last number the node kept, is an earlier one put back or a new
  one: every transcript the node had sent goes again, those of ended sessions too, and the hub keeps the
  lines it lacks. That file is also the list of what is still to be sent: it names each transcript the
  node has begun to read, and once a node has met its hub it reads those that are longer than what is acked
  of them and that nobody follows, one after the other, so neither a restart nor a session's end cuts one
  short. With them go the transcripts that were written while no node ran, and on a node's first start after one
  of 0.29 those of an hour before that one's last word, as what it had not sent was in its memory alone. Of a
  session what goes is in the order it was written: lines that waited for the hub are
  dropped and read again, and what no transcript has, such as a turn's end, waits until its session's lines
  are on their way. What only a hook had said to the hub that is gone is lost.
  Marks that cannot be read are taken for no marks at all, and the transcripts looked for that were written since
  a node first ran there. A transcript that got shorter, or does not go on from what was read last, was rewritten and is sent from its
  start: Claude Code only appends, but for a line it can take out ([[EXP-20261225-aahh6q]]).
  A node of 0.29 and before kept its marks in `transcripts-acked.json`, which is taken over once and removed:
  when it is there again such a node has run since, for an older record, and everything goes again.
- **Nothing stops a node's record.** A message holds up to 64 MB (`MESSAGE_MOST`), as a picture or a
  document is in its line whole. What is larger the node leaves out: a notice in the conversation says so,
  and the line stays in the transcript on its machine. What the hub cannot store it sets aside whole
  (`set_aside`, listed by `saarthi-hub set-aside`), says so once in its log and in the conversation, and
  goes on; a report beside the events it logs and passes over. So it does only where it is known that what was sent is at fault
  (`is_its_own_fault`: a constraint, a size, something that cannot be read, a panic of the hub's code). Every other error, a full disk
  or one that nobody thought of, breaks the link: what came before the event is stored, and the event and all after it wait at the node, for ever if
  need be, as what is acknowledged is gone. `set-aside --again` takes in what an older hub could not. A connection on which SQLite
  ended a transaction by itself, as it does on a full disk, is not used again (`before_acquire`).
- **Everything but events goes ahead of them** on the link: a command's answer, a session's
  state, a request.
- **Commands run beside the link** (`commands.rs`), those of one session one at a time and in
  order, and no session's behind another's; a usage probe runs apart. A kill, an interrupt and
  an answer do not wait in that line, as what is ahead may be what the session does not answer;
  an interrupt may so pass a prompt that waits there. Only a session that is being started is
  not stopped before it is there. The hub waits 15 s for an answer, longer for a fork or a
  resume. A command that waits 9 s for something outside the node, such as a session that
  answers nothing or a silent shell holder, is given up, and one whose turn comes 13 s after it
  did is not started, since the person is told that it failed. One of several steps is finished
  once begun: starting a session, a question's keys, a model or account switch, an interrupt
  with a prompt, a queued prompt sent. An answer of the last minute goes again on a new link.
  An answer that is a refusal says which of the failures of control v2 it is, beside its words
  (`refusal.rs`). What a start and a prompt came to is remembered for a day by the command's id: asked
  again by the same id, the node says it again and does nothing twice, and one restarted in between says
  that it may have been done. A session that takes a prompt is reported busy before the prompt is answered.
  What stays possible: a command delayed on its way to the node, whose time there starts late,
  and an answer that comes back after the 15 s. Both are carried out though the hub could not
  say so.
- **State is not an event.** A `Session` message carries what changes: status, permission mode,
  account, background shells, the suggested next prompt; and what a client may offer for it (`caps`,
  by its harness and how it was started). The hub fills in the rest: who
  launched it, labels and the last reply, and the title, branch and parent from `meta`.
- **A turn's end** is found in one place, the session's tailer (`harness/turns.rs`, ADR-0101): hooks, the
  registry and the stream are told to it, so that what they say falls in order with the lines they
  outrun. An end carries the reply whole, or the API's error, and is stored after every item of the
  turn's own thread, so whoever `AwaitTurn` answers can read all of it. A session's end is state and goes
  ahead of its last events, a whole short turn's at worst, so the tailer says when it has read to the end
  (`State.ended_ms`): until then, or for five seconds when no such word comes, neither a wait nor a fork
  takes the session for over. One said for want of a sure word
  is marked, and said again if the word comes. The hub ends the turns of a session whose node no longer
  has it. A compaction fires no Stop and is no end ([[EXP-20261128-rjdjkt]]). A command that Claude Code does itself, `/compact`
  or `/model`, asks the model for no turn, and is told as one that begins and ends at once, so that a wait for it ends: at a
  terminal by the line that it prints (`Mark::Did`), headless by a `result` with `num_turns: 0` ([[EXP-20261229-26appq]]).

### Claude Code

What there is to read, and what each cost to learn. The hooks, the lines, the registry, the stream
and the moving of a transcript are read by `crates/harness/claude`; the node opens the files.

- **Who may post** (`caller.rs`, ADR-0115). A program of the node's own user, by what the system
  says of the other end when a connection is taken, and nothing with a browser's `Origin`. For `/hook` and `/mcp` alike; a
  sandboxed session has a socket of its own instead.
- **Hooks** (`hooks.rs`). Ten events posted to `127.0.0.1:7777/hook`: SessionStart,
  UserPromptSubmit, PreToolUse, PermissionRequest, PostToolUse, Notification, Stop, StopFailure,
  SubagentStop, SessionEnd. All are recorded, and all but PermissionRequest answered `{}` at
  once. The block belongs in the config directory's `settings.json`, as
  SessionStart does not fire from `--settings`; and since 2.1.302 HTTP hooks are skipped for
  SessionStart, so a session is first heard of from the registry or its next hook. The
  Notification for a dialog comes 6 s after it ([[EXP-20261224-n6p7bs]]), so the PermissionRequest
  itself is what a push is sent for.
- **The transcript** (`transcript.rs`, [[EXP-20261016-rq1402]]). The JSONL file under
  `projects/`, and the subagents' beside it, are tailed twice a second. The `user`,
  `assistant`, `system` and `attachment` lines that have a uuid go to the hub, since a
  conversation is chained through all four; the rest are state. Usage counts once per
  `message.id`, as one message is written as several lines. A title given by hand outranks
  Claude Code's own. A fork made at a terminal is told by its first line, which is its
  parent's; of one the hub made, the hub knows. A file is read four megabytes at a time.
- **The session registry**, `sessions/<pid>.json` ([[EXP-20261016-rq1405]]), read every two
  seconds: sessions that predate the node, pid, idle, busy or, at a dialog, waiting, which is busy to
  clients and to the queue ([[EXP-20261224-n6p7bs]]), and the messaging socket. An
  entry outlives its process, so the pid is checked. A `-p` session stays `busy` there; its
  state comes from its stream's `result` ([[EXP-20261106-37f79k]]).
- **The messaging socket**. One JSON line from the same user becomes a user turn,
  but Claude is told it is from another session, of limited trust ([[RUN-20261025-166zqd]]); a
  session in bypass mode holds it for approval at the terminal, and the client is told
  (ADR-0014, 0022).
- **The PTY** (`run.rs`, `wrapper.rs`). `saarthi run` mirrors `claude` to the person's terminal
  and reaches the node over a per-user socket: keystrokes up; prompts, keys, interrupts and
  kills down. It says hello again to a restarted node. An interrupt is Escape, a pause, Ctrl-U,
  as Claude Code refills the box with the interrupted prompt ([[EXP-20261016-rq1403]]). The
  screen is never read for meaning: the TUI places text with cursor moves. The trust dialog
  cannot be driven this way.
- **stream-json** (`harness/claude/stream.rs`; the process is `spawner/`'s). One process serves many
  turns. Control requests interrupt
  it, set its mode, model and effort, stop a background shell, read its output and tell how
  full the context is ([[EXP-20261118-298ryc]], [[EXP-20261209-m72qhj]]). They are not
  documented by Anthropic. A prompt that is a slash command is read as one there too. `/clear`, `/reset` and `/new` are refused: they
  go on in the same process as another session, with its own id and file ([[EXP-20261229-26appq]]).
- **Which commands a session takes** (ADR-0119, [[EXP-20261229-3jbtdk]]). `Sessions.Commands` asks the running process as a menu opens, and
  nobody keeps the answer: Claude Code by `initialize`, which it answers at any time, Pi by `get_commands`, to whose list the driver puts
  those of Pi's own that it does. What is refused is left out, and Claude Code's few that are for elsewhere (`harness/claude/commands.rs`).
  **Under `saarthi run`** the first cannot be asked, so its wrapper starts a second one for a moment (`ToWrapper::Commands`, `node/beside.rs`; [[EXP-20261229-7p3mmd]]), as it has the first one's directory, environment and arguments, of which it repeats those that say which commands there are.
  The second cannot start a process (`node/alone.rs`: a limit on macOS, a seccomp filter on Linux; [[EXP-20261229-92dmrt]]), and where that cannot be set none is started. Beside it our settings switch off hooks, servers and helpers, as a hook may be a web request; it has a login that is none. Its id in Claude Code's registry is one that `discover` leaves out. If a hook shows on its stream all the same it is killed, and that wrapper asks no more.
  A list is asked for outside of the session's line (`node/commands.rs`), and once for all who ask meanwhile (`Controls::commands`), as whoever may read the session may ask.
  A session that was started by hand, one of Codex, one that has ended and one of an older node say in `unlisted` why there is none. The texts are of
  whoever wrote the files, so hub and node bring them to one form (`saarthi_proto::commands`). When the menu is there, its order and what
  picking puts into the box is one piece of code for both clients (`commands.rs` in the core).
  In the app (`session/Slash.kt`) the list stands in the prompt's pane, over the line. The pane is laid with the list's room in it at all times, and the talk
  as without it: as the menu opens both are only drawn higher (`Raises`), so nothing is made or measured anew but the lines that come. It opens once, when the
  session has answered; what comes later than the slash is there finds what was typed meanwhile.
- **The end of a background shell** ([[EXP-20261228-39sbs7]]). Its exit code stands at the end of the words of its notification, and
  in a last line that Claude Code writes into the shell's file; one that was stopped has none, and where nobody says one it is
  absent. How each goes on (`Sessions.Tasks`: when it last wrote, its last line, the first that begins as an error) the node reads
  as it is asked, by 8 KB at the end of each file (`tasks::look`), and of one that failed by the whole when that is a MiB or less.
  Its output is read from a place on (`TaskOutput.from`): the file's own number and how far it was read, so that a file that began
  anew says so. A program's text is read as a terminal would show it by one reader for the node and the clients
  (`saarthi_proto::written`; `written.rs` in the core).
- **Questions.** `AskUserQuestion` is held like a permission and answered with `updatedInput`
  ([[EXP-20261016-rq1404]]). Once the hold has ended, a client finds it open in the transcript,
  and at a wrapped terminal the node types the answer (ADR-0091). `-p` has no such tool, so the
  node serves its sessions one over MCP on the hook port, with a bearer for each session
  (ADR-0061), and tells them of it in a prompt after Claude's own. Claude goes on with the prompt it
  recorded at a session's start, whatever it is told later, so where that lacks what the node tells now, as in a
  session begun at a terminal, the node leaves it out of the transcript before it goes on, and keeps the file as it
  was beside it ([[EXP-20261225-e3a6d1]]).
- **What is typed** at a wrapped terminal is keys and pauses the harness gives (`keys.rs`). One
  thing is typed at a time: a prompt sent during a switch of model waits for its last key. A typed
  `/model` or `/effort` is saved by Claude Code as the user's default, so the node puts the old one
  back (ADR-0093), or what the user has set since. One switch is typed at a time, over all
  sessions, so that none takes another's model for the user's own.
- **Background shells** ([[EXP-20261209-m72qv9]]): from a spawned session's stream, any session's
  Stop hook, and the transcript in mid-turn, kept as one list by the node (`tasks.rs`); the last word
  on a shell's end holds, and a shell a list leaves out has ended. Some ends leave no line, so every
  30 s a shell whose output file no process holds open has ended.
- **Agents within a session** (`harness/claude/agents.rs`, ADR-0104, [[EXP-20261225-8eskt4]]). Who sent a
  line is in its `origin`, which came to each kind at a version of its own; before that, in the sentence it
  begins with. An agent is named by the call that starts it, that call's result, its notifications, the
  first error in its own lines and `agent-<id>.meta.json`. Each says a part and none all. A notification is
  no item: it is the agent's state, and its report only when no message brought it. One started in the
  foreground is over with its call. Its hooks, and those of the helper that suggests a prompt, have the session's id and
  an `agent_id` ([[EXP-20261225-qemdsq]]): they say nothing of the session's turn, its mode or its directory. An API
  error that is a rate limit or a 402 leaves it at its limit, any other failed.
- **The suggested next prompt**: a message of a spawned session's stream; at a terminal, a
  subagent of no type whose transcript has the suggestion's instruction.
- **A project's memory** is under its repository's main directory, for a worktree too.
- A session started from inside another must not inherit its `CLAUDE*` variables.

### Pi

`crates/harness/src/pi` (ADR-0100, amended; [[EXP-20261225-eza01j]]). The machine's node asks the login shell for `pi --version` and for `PI_CODING_AGENT_DIR` beside all else that it does at its start (`Sessions::ask_all`), as that takes seconds on a machine that is busy or has just started, and a login shell may hang. Whether there is a Claude Code it asks then too, and takes it to be there meanwhile; a start that comes before the answer waits for it, five seconds at the most (`Sessions::first_look`).
With 1.11 or later it offers Pi, however late the answer comes, and looks in its directory for sessions of ours that it did not hear the end of. Until the answer those files are left as they are, and what is held for their sessions with them (`Outbox::have_looked`, `unseen`):
they are known for Pi's by the directory that it had the last time (`pi-directory` in the state directory). Where there is none it is asked for again every five minutes, as nobody asks to start what is not offered, and by each start that wants it (`harness_wanted`). Claude Code is asked for at the node's start, and again when a session's program ended with 126 or 127, by which a shell says that it could start none. Where neither the shell nor a profile's `path` has it, it is not offered, though its records are read as before, and is asked for as the others are. A start that names no agent means Claude Code always, and is refused there: no other agent is started in its place. Such a start waits five seconds for the answer and is `Away` then; the asking goes on. An embedded node offers none.

- **The stream** (`stream.rs`): `pi --mode rpc`, a command a line, each answered by its id. A turn is over at `agent_settled` and at nothing before. A prompt is a `prompt` that steers when a turn runs; an interrupt is `clear_queue` and then `abort`.
  Over RPC Pi knows none of its terminal's own commands and would give them to the model as words, nor does `get_commands` name them, so the driver has their list ([[EXP-20261229-26appq]]): `/compact`, `/model` and `/thinking` go as the requests `compact`, `set_model` and `set_thinking_level`, and the others are refused (`Driver::takes`), queued or not. A skill, a template, a path and an unknown word stay prompts. A `compact` would break off the turn that runs, and Pi refuses prompts meanwhile, so each waits in the node's queue. What an extension's command waits for no `abort` ends: an interrupt lets it go, and its late answer is of nothing. Until then the session is at work, also after a turn beside it. What is no turn of the model's, a compaction or an extension's command (`disposition: "handled"`), is told as a turn that begins and ends, for whoever waits.
- **The gate** (`gate.js`): an extension that the node writes for each start, with what the session is given in its first line. It asks through a dialog of Pi's (`extension_ui_request`), and runs the call on an answer that begins with this start's secret alone. The mode is told and changed by a second dialog that stays open for as long as the session runs ([[EXP-20261228-2d5kb5]]): its first answer, before any turn, is that secret, which is in no file, no argument and no variable; each after it is the secret and a mode, from the next call on, and what the extension then says is what the session tells. A call that is held goes by itself when the new mode would have asked nobody (`Signal::Free`). A prompt goes out once it has said that word. Pi
  itself does not start with an extension that it cannot load, and refuses a call whose handler throws.
- **The records** (`records.rs`, `facts.rs`): `sessions/--<directory>--/<id>.jsonl`, named by us. The lines are a tree, and what is last in the file is where it goes on. At the end of each turn the extension writes a line of its own, for a node that did not hear the stream. A fork and a resume take the lines as they are, under a first line with
  the new id and directory.
  Pi writes a template or a skill down as the text that it stands for. So the extension writes what was typed in a line right before it (`saarthi:typed`), with the time of that message, by which the two belong together, and the conversation has the prompt as it was typed, as of Claude Code ([[EXP-20261229-26appq]]). One without that line, from an older machine or Pi's own terminal, has the text.
- **Its account** is the machine's own login or key: the hub has none for it (ADR-0108, not built). What it used is counted by its tokens, and by no window.
- What it lacks: a session that is started by hand is not seen, as that takes an extension in the person's own `~/.pi`; there are no background tasks, no agents and no suggestions.

### Codex

`crates/harness/src/codex` (ADR-0116; [[EXP-20261227-47majk]]). It is looked for as Pi is, by `codex --version` (0.180 or later) and `CODEX_HOME`. It is run in a sandbox alone (`Harness::only_boxed`): a start on the host is refused with what to do.

- **The stream** (`stream.rs`): `codex app-server`, JSON-RPC a line each, both ways. A start shakes hands: its version, the login, whether there is an account, and the thread, which has to say that its policy is the one that was asked for before a prompt goes out. A turn is over at `turn/completed`; a prompt meanwhile is `turn/steer`.
- **How it asks**: the directory is said to be untrusted, with no project's top looked for, so that no trust of the person's own in a directory above it or in a main checkout counts. The policy is `untrusted`, under which every command and every patch is a request to us, an agent's too. `Codex::invocation` has what else is off, as it would go unasked. Any other request of Codex's is refused. Nothing of this is ours to hold: they are Codex's rules, so
  `crates/hub/tests/codex.rs` tries the real one (in `nix develop .#codex` and `checks.boxes`; elsewhere it says that it skips), and of a version that it did not try the session says so (`Signal::Note`).
- **The records** (`records.rs`): `sessions/saarthi/<id>.jsonl`, begun by the node with a first line that has the id; the thread is resumed from it by its path. The lines have no names of their own, so each is known by a hash of it. All else in its directory is cleared at each start (`Harness::lasting`), as a rule or a server that the session wrote there would count.
- **Its login** is an API key in the person's `auth.json`, which the node reads (`Harness::login`) and says on the stream; Codex keeps it in memory. No box has that file. A ChatGPT login is refused. The hub has no accounts for it.
- What it lacks: `acceptEdits`, a switch of mode, the node's question tool (as every session in a sandbox), agents as such, quota windows, web search, and sessions that are started by hand.

## 5. Accounts and the API relay

An account is a named `claude setup-token` token that the hub holds (ADR-0039). Such a token
lasts a year and never refreshes, so any number of sessions can run on it
([[EXP-20261110-g5mh7g]]). An ordinary login does refresh, and its first refresh revokes every
copy; saarthi never copies one ([[RUN-20261017-dssg3d]]).

**No token leaves the hub** (ADR-0051, [[EXP-20261114-d82rcz]]).

```
claude ──HTTP over a unix socket──► node's proxy ──ClaudeApi──► hub ──TLS + token──► api.anthropic.com
 (dummy token)                       (names the account,        (checks node, account
                                      the session)               and session)
```

- claude holds a dummy `CLAUDE_CODE_OAUTH_TOKEN`, which wins over the machine's login, with
  `ANTHROPIC_UNIX_SOCKET` and an `http://` base URL.
- The proxy is the session's own. It reads the account's name at each request, so a running
  session changes account between two requests without a restart (ADR-0086); a wrapped
  session's switch outlives a node restart (`switched-accounts.json`).
- The proxy also says whose request it is: the session it was started for, or the one a program at a terminal
  is in at that moment, by its process. Nothing in the request's own headers counts for that, and the hub refuses
  a session of another node's.
- Only `/v1/` is relayed, on both sides, with bodies up to 64 MB. Claude Code's other calls
  fail with the dummy, so these sessions have no remote settings and cannot read the account's
  default mode or model. They start in `auto` unless a mode is picked, and on the account's
  default model that the hub keeps (ADR-0079, [[EXP-20261124-1pg2cq]]).
- Revoking a node's token on the admin page cuts it off at once, running turns included.

**Whose provider an account is** (ADR-0108): Anthropic's, or a server of the hub's owner's own that speaks OpenAI's completions, which a
file of the hub's names with its address and its models (`--model-servers`, `servers.rs`); no page and no call can say where a
key is sent. Of such a server the relay lets one call through, `POST /v1/chat/completions` for a model of the file's, with nothing
of the session's headers but how the body is written; it answers in the hub's words where the server's are about the key, and
covers the key elsewhere. It writes the body anew from what it read: its use asked for, no address for the server to fetch.
An account's secret is read with where it goes, as one (`accounts::Credential`), after any wait at a quota. A harness says what it takes (`Harness::takes`, by what a provider speaks): Claude Code Anthropic's, Pi a
server's. The node hears the server's name and models with the start and Pi from our extension, which sends each request of a
model over the session's socket whatever Pi's own `models.json` says ([[EXP-20261228-058fy4]]). A secret is sealed beside its
provider's name, so a hub from before this, which would send it to Anthropic, cannot open it. The usual account of a machine
is each harness's own: Claude Code's on the machine's row, others in `node_accounts`.

**Which account.** A spawn's own choice, else the node's default, which clients set. A resume
or fork without a choice keeps the session's last. `saarthi run` follows the node's default,
or `--account` or `--own-login`; when the default cannot be had it says so and uses the
machine's login (ADR-0046).

**What the hub knows of an account**: a fingerprint, when it was first seen, its expiry (a year,
or set by hand) with one reminder a month before, its default model, its models from the
Models API, kept an hour (ADR-0093); those of an agent under a machine's own login its node asks the agent for (`spawner/models.rs`), and where nobody can say, that is said (`control/v2/models.rs`). And of its 5-hour and 7-day windows what was heard last. The usage endpoint
refuses a setup-token ([[EXP-20261110-g5mht5]]), so the windows come from the rate-limit
headers of the answers the hub relays, and from `rate_limit` events (ADR-0042). With
`--usage-probe-node`, one node runs a throwaway Haiku turn for each idle account about every
half hour (ADR-0043). Beside the latest, every reading that says another whole percent, or another window,
is kept in `readings` with its time to the millisecond and the session whose answer brought it, as long as
the usage is: a quota is to give each rise of a window to the sessions that worked meanwhile
([[EXP-20261225-q7x22b]]). An answer's headers tell of the window as it was when the answer began, so of two
answers at once the later to be told of may say less.

**Which account paid**: the relay notes the account behind each answer, and the session it was for, by its
request id, which the transcript names too (ADR-0092); switch times are the fallback.

**Quotas** (`quotas.rs`, `spent.rs`, ADR-0111). A quota gives a label's value, the sessions without a label (as they stand or as an admin has them, ADR-0117), or what a
client launched so many points of an account's window, or so many fresh tokens a day, week or month. Of an account that has
one, and of no other, the relay reads a copy of each answer: it undoes its gzip, takes the usage out of its events and
writes it to `spent` before the piece goes on. A rise of the window goes to the sessions whose answers ended since the
last one, by their worth at list prices, and with none beside it to nobody (`Window`). Less than before is an answer that was
overtaken, unless its request was sent after the higher number was heard: when two such answers in a row say less, the
provider gave some back, and every share falls by the same part. All that asks at once is let in one
after the other, each with what may still come of those under way; one that has room only without them waits for one to
end: sessions take turns, first the one that was let in the longest ago, and one that waits says so in
`Session.waits`, read off the tickets as it is asked for (`Quotas::waits`, `News::Waits`), after five seconds in its conversation, and in the title of its terminal: the hub says it on the request (`ClaudeApiResponse.waits`), the node tells
the wrapper, and that puts it before the words of the titles that claude sets. What an answer did not say itself, as it hung or could not be read, is taken once from its transcript
(`settle`). One that is refused gets a 402 with `billing_error`, which ends claude's turn at once
([[EXP-20261225-qemdsq]]). The first quota of an account takes what the transcripts told of the last 32 days.
`Quotas.List` also says whose each window was (`Quotas::windows`, `windows_for`): the same points put together by project, with what was used
elsewhere, what no session that the hub knows has used, and, for a caller who does not set quotas there, what sessions used that it may not see.
The windows of such an account are told as the relay counted them wherever they are told (`accounts_now`), and not as the last reading that a node handed on.

**A shared account** (ADR-0113). At each request the relay asks the policies whether the machine may use the account and whether the person whom its session is for may, before it waits at a
quota and after (`Whose::may_spend`). If not, the turn ends with the 402 of a used up quota and words of its own, and its `at_quota` names the account and no quota.
The app and the terminal UI then offer another account to go on under, and not to send the same again. Clients of 0.30 know no `at_quota`: they show the words. A session that is not known is the machine's owner's.
A quota of a person counts by `Authz::person_for`, a request without a session as `node:<name>`. Whoever is neither the owner of an account nor reads everything
(`Authz::knows_all`) is told of the quotas that hold them (`quotas_for`), of a window what was theirs and one number for the rest (`windows_for`), and of the alerts of those, and of a window that is used up. Its owner and an admin are told whose the window was too (`UsedBy.people`). That it is shared, and that it is no more, is said to that one person (`for_shared`,
`say_shared_no_more`): a push with a `to` is nobody else's to hear. The second is said only to whom a session is live under it, also as the account is revoked or its owner leaves.

**A machine's own login** is used by bare sessions, and by host sessions with no account. Its
windows are node health: polled from the usage endpoint every five minutes with
`--claude-usage` (the login is read, never written; the endpoint answers 429 to more), else
the copy Claude Code cached, with its age (ADR-0030). A sandboxed profile's `token_file` is the one
token a node can hold; the node's proxy adds it.

## 6. Identity and authorization

**Tokens** (`tokens.rs`, `people.rs`, ADR-0082). A client or a node presents a bearer. The hub
keeps SHA-256 hashes, of the lines of two token files (`<name> <token>`, read at start) and of
tokens made on the admin page, which are shown once. Whoever shows one that is revoked hears that it is over and whom to ask (`Hub::let_out`), by its hash; any other gets the words of a made-up one. A node's line may say `app=<client>`: the
node is that app's, and lists show it apart from machines. Revoking a token ends what it has
open.

**People.** The hub always knows the `owner`, an admin, who holds every line of the token
files. The admin page onboards others as `admin`, `member` or `monitor`. Offboarding revokes a
person's tokens and accounts and removes their passkeys and sign-ins; their sessions stay.

**The owner's name** (`owner.rs`). The first person is `owner` until the hub is started with `--owner`. Another name is written into every row of theirs in one transaction before
anything is read, stored policies and what was refused among them; the columns are in one list, and a test fails when a migration adds one that the list lacks.

**Policy** (`authz/`, ADR-0081, [[EXP-20261126-f3e5a9]]). Each control call, and what a node
asks for itself, is a Cedar request against a schema (`saarthi.cedarschema`), a policy set and
an entity set that follows nodes, sessions, accounts and people.
A prompt that is a command of its harness's own is asked for what that switches too, wherever a prompt comes in:
`Harness::switches` says whether it is the model (`SetModel`) or the mode (`SetPermissionMode`, and what the switch to that
mode asks), so the hub has no names of commands. One that is done as
the person themselves, `!` at a terminal and every command of Claude Code's own that is not known to be harmless there or, without a terminal, one of the few that do something (`claude/own.rs`), takes `ActAsPerson`, which the default gives to the session's own person alone (ADR-0120).
A start or a fork that begins with one is refused ([[RUN-20261229-393mam]]).

- What a node calls a session, a request or a shell is an id (`saarthi_proto::ids`: letters, digits, `_` and `-`,
  no `-` first) or none, since people paste ids into a terminal. The hub gives a session another, leaves a request
  or a shell out, and shows a session that an older hub took under such a name to nobody.
- Who calls is found once, by a layer before every call: `activity.rs` from the credential, of a call of either
  control service, and `signed_in` in `admin/` from the page's cookie. Nobody that the hub does not know comes past it. It
  hands on a `Who` (`who.rs`), and `Authz` asks that for everybody whom the call is made for: each has to be allowed
  (ADR-0110). A client is in its person and asked alone; for an app its owner is asked after it, and for a
  session its app and its person (`Who::chain`), so a grant
  gives nothing that its owner has not on the day. A refusal is recorded as the caller's and says whose right it lacked.
- Principals: `Person` (the admin page), `Client` (a device, in its person, so it has the
  person's rights), `App`, `Session` and `Node`.
- An app (`apps.rs`) is a row with an owner and a grant, which an invite makes with its `sa_` credential. Its principal is its id, its name and
  random digits, which no other ever has (`app:notes.3f9c21ab`), so neither its sessions nor its record pass to one of the same name. It has the
  calls of control v2 and not v1. What a person types and has not sent is told to no app.
- An app's own node links by the app's credential, if its grant has `own_node`, with its name in the header `saarthi-node`; the layer makes `<app id>/<name>` of
  it (`Layer::node`), and it is the app's in the entities (`Node.app`), whose policies let the app start there. `Register.instance` tells a start of a node from
  another: a machine that links again takes its older link's place, but another start of an app's node is refused with `ALREADY_EXISTS` while the first is served.
  `Node::linked` gives that to the app, and `Node::client` is a `saarthi-client` by the same credential.
- A session is the caller when its node says so: `saarthi-session: <id>` beside the node's own credential (`activity.rs`). Beside any other credential the call is refused, as that may more, and it is taken only for a session
  that runs on that node; the answer ends when the session does. What is refused it is refused with what it may instead (`line.rs`), as an agent reads it.
- What an app or a session starts has a `Line` (`line.rs`), written before the node is asked: the person, the app, the sessions above and who launched the first. Its entity
  is *in* all above it, so the policies say `resource in principal`, and a deleted one between them breaks nothing. The line is what quotas and numbers count by.
- A session starts another as it is itself (`Hub::like_itself`): what it does not say is filled in with its own, and what it says otherwise the policies refuse. How deep
  that is and how many live is asked of them with each start and resume; those on their way are counted too (`line::Starting`). Where, the node judges, which is told who
  asks (`Command.for_session`): from a sandbox only in the directory that the session was started in, or below (`Spawner::keeps_to`).
- What a session never may, `Resolve` among it, is no action of a session's in the schema: no policy can give it.
- Whoever is in no role, as the offboarded are, and an app without a credential may nothing (`authz/always.cedar`): what acts for them may run on.
- The policies are a bootstrap set, built in (`default.cedar`) or from `--policies` and read
  again when that file changes, and stored ones, set by an admin. A change is validated with
  the whole set and applies at once. A stored policy that no longer fits keeps the hub from
  starting, rather than drop a `forbid`.
- By default an admin may do anything, a member what concerns their own sessions, nodes and
  accounts, and a monitor may read. A node may use its owner's accounts and read its own
  sessions' transcripts.
- Lists, search, history, statistics and the watch leave out what the caller may not see. Who
  is notified of a session (`Notify`) and who may answer for it (`Resolve`) are policy too.
- What somebody may not see is not there for them: the same words as for what nobody has, and no count or mark that others move (`Ready.mark` is the newest session that the
  caller sees). `tests/member.rs` makes every call of control v2 as a member and holds it to that, and a call that comes new has to be added there. A push is heard by who may see what it is about: an account; and of a session and a machine's health by the person alone whom it is for (`notify-own`).
  Of a node only what is its own is believed: an account that it may not use is taken out of what it says.
- A refusal names the action and the kind of thing, and is recorded (the last 10,000).
- What goes on for long ends with the right that it was begun by: a session's events, a wait and a tunnel are
  asked for again when the policies change, and when the session's labels do, and a `Watch` looks at all it shows.

**The admin page** (`admin/`, the cargo feature `admin`, on unless left out: it alone needs openssl) is a page and a JSON API on a listener of its own, over HTTPS, or
plain on `localhost`. People sign in with passkeys, enrolled by a one-time link good for 24
hours; a sign-in lasts 12. A call that changes something must carry the page's own origin. It
shows people, clients, nodes, accounts, policies (with a trial of any request), refusals, and
who calls the hub: an activity layer around both services notes each caller's last call,
address, open streams and calls per hour ([[EXP-20261127-1gz93p]]). Projects (`control/projects.rs`) are read off the labels of the sessions that the person may see, each time they are asked for:
the list with what is of no project by where it began, and the sessions of one, whose name goes as a parameter and in the page's address encoded, as it can be any text. Its numbers (`control/numbers.rs`) are the
statistics' own rows, added up once for accounts, people, machines and clients (`stats::uses`), over the sessions
the person may see; the page asks for them once it stands and every ten minutes, and for a machine's day when its
row opens. Its look is `design/web`'s, shapes
and fonts built into the hub: the page's content policy takes only files of the hub's own, nothing
inline.

**Invites** (`invites.rs`, ADR-0109). Whoever may manage a person's clients makes an invite: a link with a code, good once
and for ten minutes unless longer is asked for. Whoever joins makes their own secrets and sends the hashes (`Hub.Redeem`),
so the hub never has one. `Hub.Invited` and `Hub.Redeem` are the only calls without a credential: the layer lets them by,
sixteen at once and ten bad codes a minute from an address, and a code that is not good is answered in the same words
and time whatever it was. The same hashes again are answered as before, so a lost answer costs nothing. All of it is done
under the one lock of who may what, in one transaction, and to its end though the caller hangs up. A credential knows its
invite, and an invite the credential that made it: with that it ends, and what came of it can be revoked along. In place of
a machine that is there the new credentials wait (`Holder::waits`), and the first call with one ends the old
(`takes_over`). A machine's client is of the kind `machine`, which `authz/always.cedar` holds to no admin work and no
invite, beside whatever the policies are. A name that was another person's is given to nobody.

**Who a machine is** (`crates/node/src/identity.rs`, ADR-0109, 7) is one file, `identity.toml`: the hub, the name, the person, and
the secrets of its node and its command line. `saarthi join` (`crates/cli/src/join.rs`) makes the secrets, keeps them in `joining.toml` until
the hub has answered, and writes it into the state directory; or a secrets manager has it elsewhere (`--identity-file`). A node
without `--hub` waits for it, reads it again before each attempt and every three seconds while linked (`HubClient::look`), and moves to
another identity without a restart. What it hears until it has one goes to stdout and waits in the link's buffer. A file that cannot be read changes nothing. No sandbox may read either file.

**The machine's own socket** (`crates/node/src/own_socket.rs`, ADR-0109, 8) is `<state>/run/control.sock`, of a node that goes by an
identity. A call on it is carried whole, as HTTP/2, over a connection to the hub that is for these calls alone, with the machine's client as
its bearer unless it brings one. Only the calls of a list are carried (`CARRIED`; a test holds it against the protos), none of an admin's and none of
invites, and only from the node's own uid. The directory is 0700 and made anew when something else was in its place, and is kept from every
sandbox with the state directory (`containment/kept.rs`; `tests/boxes.rs` tries it from inside).

**A session's own socket** (the same file, ADR-0110, 4) is served for as long as its process is there (`OfSession`): of a sandboxed one `control.sock` in its directory, of one on the host `session-<random>.sock` in the directory
of the API proxies' sockets, which is this user's alone and no sandbox's. `SAARTHI_SOCKET` names it to the session, over whatever its profile or its starter said, and is there also when the socket could not be made: then nobody
answers. What comes over it is carried with the node's own credential and `saarthi-session: <id>`, by the id that the node knows the session by, in place of both as the caller sent them; the calls are those of `CARRIED`, of control v2 alone, over a
connection to the hub that is this session's alone. The first call as a session is preceded by a `Hello` as it, tried again for eight seconds: a program in it, an MCP server above all, may be up before the hub has heard of the session.
While the hub is away all is `Away`. Under `saarthi run` the wrapper picks the path before there is a session and tells it with its hello (`FromWrapper::Hello.control_socket`); a call there is of whichever session the program is in at that moment,
as after `/clear`. `crates/cli/tests/session.rs` holds this together, `boxed.rs` and `boxes.rs` from inside the sandboxes.

**While the hub is away** (`crates/node/src/local/`) the node serves on it the part of control v2 that is a machine's to answer, for its own sessions; the rest is `Away`. What is done goes through
`Commands`, as the hub's commands do, in the same lines and by the same ids (`asked.rs`, which also keeps a hash of what was asked and where the session stood), so that what is asked at both ends is done once. What is
read comes out of the harness's records (`read.rs`), of the latest turns and of what a list shows (`heard.rs`), and `crates/hub/tests/away.rs` holds it against what the hub says of the same session. The side changes with the link: *up* once
the hub has what waited. What is followed ends with `Again` then and is opened again at the other side. A request is decided by whoever is first, and the node tells the other, and the hub as it registers (`Register.closed`), whose that was.

**How a session was begun** is in none of its harness's records: its bounds, mode, profile, account and labels. The node writes it down before the start (`begun.rs`), for a resume without the hub and for one that a killed node finds again by its
transcript. Of one started without the hub it tells the hub (`Arrival.begun`), which has it launched by the client that came with the machine.

**Who launched what.** `Session.launched_by` is the hub's: `client:<name>` or `node:<name>`,
kept through a resume, and `app:<id>` or `session:<id>`. With it goes what the session that started it is called (`launcher_title`), to whoever may see that one, and
who launched the first of its line (`launched_first`), so that a filter by whoever began it all keeps what was started further down. Labels are anyone's who may operate the session, at most 16, set on a
spawn or later (ADR-0088).

**Labels and rules** (`labels.rs`, ADR-0117). `sessions.labels` is what stands, and every query reads that. `label_sources` has for each who set it, in two layers: what those have who may set a rule for everybody
(`Authz::decides`), and over it what the session's own person, their apps and their rules changed who may not. A quota counts a session that either puts under it (`Spenders::counts`), but on an account of that person's own. A rule
goes by a directory, `~` for the home that the node says of itself (`Register.home`), or by a repository, which the node reads out of git's files once a session
(`crates/node/src/repository.rs`, `State.checkout`; the name is made by `saarthi_proto::repository`, without what may be a credential, and asked of again at the hub). Eight folders are looked at at once, each on a thread that nothing waits for, as a dead mount never gives one back; after five seconds such a one lets the next go, up to 64 threads. A session is filed by where it began (`session_places`). As a rule is set or goes, each session that it gave
something or would is filed anew in one transaction, which is also the dry run, taken back. A row in `label_sources` that does not say what `sessions.labels` does was overtaken, by a hub of 0.31 on the way back, and is left out.

## 7. The hub's data

One SQLite file in WAL mode. The tables are those of `crates/hub/migrations/`; the flake's
`tables` check fails when this list and the migrations disagree.

| Table | What it holds |
|---|---|
| `nodes` | Each node: id, name, version, last seen, how far its link was stored, default account, the tailnet it came over, its app |
| `sessions` | Each session as last reported, with its account, launcher and labels; what is kept of its facts: title, first prompt, last reply, token totals, state; and its lineage |
| `events` | What sessions did, as facts (`saarthi.event.v2`), by session and seq |
| `given` | Where the lines were written that a fork was given when its parent went |
| `records` | The harness's own lines and hooks those facts were read from, for a restore and for reading again |
| `agents` | The agents within a session, each as the latest of every kind of word on it |
| `turns` | Where each turn began and ended, by seq |
| `set_aside` | Events that could not be stored, whole, and why |
| `asked` | What clients asked for under ids of their own, for a day, and what came of it |
| `asked_hash` | A hash of what was asked under each such id, so that the same id with something else is refused |
| `requests` | Permission requests and questions, how each ended, and who decided it |
| `sent_prompts` | Prompts on their way to a session that takes them as another session's message |
| `health` | Node health, a row per sample and metric |
| `launches` | Who launched a session, its labels, what it is held to and the account, profile and mode it is to run under, written before the node is asked: one killed before it reported the session finds it by its transcript, which says none of that |
| `deleted_sessions` | Ids of deleted sessions, the harness's too, so that a node cannot bring one back |
| `drafts` | The prompt being typed for each session, and each person's new-session form |
| `rules` | What labels the sessions that began in a directory or a repository: whose, or everybody's (ADR-0117) |
| `label_rules` | Those of them that a hub of 0.31 can hold, for the way back |
| `label_sources` | Who set each label of a session: a rule, a person or an app |
| `session_places` | The directory and the repository that a session began in |
| `node_homes` | The home directory of each node's user |
| `node_accounts` | The usual account of each node's harnesses but Claude Code, whose is on the node's own row |
| `usage_messages` | Tokens and tool calls of each API message, and the account that served it; a copy is marked |
| `session_prompts` | Each prompt that starts a turn in the statistics; an agent's or another session's message is marked |
| `session_accounts` | Which account a session ran under, from when |
| `answer_accounts` | Which account served each API answer, of which session, for a week, until it is on the answer's row |
| `search_text` | Full-text index of prompts and replies |
| `search_title` | Full-text index of titles and directories |
| `accounts` | Each account: provider and kind, its token's fingerprint and dates, default model, latest windows, whether it is revoked; and the token, sealed, of one added on the admin page |
| `readings` | What each account's windows said over time: a row for each whole percent and each new window |
| `quotas` | Who may use how much of an account in what period, set by whom (ADR-0111) |
| `spent` | An answer a row, of accounts that have a quota alone: its tokens as the relay read them and what its headers said of the windows, or, marked `told`, what the transcripts and readings had of the time before the first quota. What a quota has used is worked out of it alone, so a restart changes nothing |
| `refused` | The words that the hub refused a session with at a quota, and which quota that was: a turn or an agent that fails with them says it (`at_quota`), also when the hub began anew in between |
| `spenders` | The labels and the launcher of a deleted session with rows in `spent`: what it used stays used |
| `usage_alerts` | Rate-limit alerts already sent |
| `owner` | What the hub's first person is called, and was before |
| `people` | People besides the owner, with their role |
| `shares` | With whom an account is shared beside its owner (ADR-0113) |
| `apps` | Apps: name, owner, grant, and who said it last (ADR-0110). None is ever deleted, as its id is given once |
| `begun` | Whose a session is that an app or a session started: person, app and the sessions above it; ids alone, kept when it is deleted |
| `app_invites` | The grant that an invite of an app gives it |
| `tokens` | Client, node and app tokens, as hashes; what kind of thing a client is, when somebody said it |
| `passkeys` | Passkeys for the admin page |
| `enrolments` | One-time enrolment links, as hashes |
| `invites` | Invites of devices and machines, their codes as hashes: for whom, by whom, until when, and what came of each (ADR-0109) |
| `invited` | Which credentials an invite made, whether a machine's, and whether one waits to take the place of another |
| `admin_sessions` | Sign-ins to the admin page, as hashes |
| `policies` | Stored Cedar policies |
| `refusals` | The last calls the policies refused |
| `activity` | Each caller's last call |
| `calls` | Calls per caller and hour, for 30 days |
| `push_endpoints` | UnifiedPush endpoints, by client; gone with its credential, a rotated one too |

- **Secrets.** The tokens of the `--accounts` file are in no table. Those of accounts added on the admin
  page are sealed with XChaCha20-Poly1305 under `--secrets-key-file`. Lines are stored as they
  came: a secret in a transcript is in the record.
- **Ingest** (`record.rs`) is the one place that writes events, and nothing else reads a payload:
  what queries ask of them, from the search index to a session's first prompt, is kept as they
  arrive. What a node has sent by then is stored in one transaction, up to 500 events, and acked
  once it is. An event is stored once: by the node's number on its link, by its record's name, and a
  fact with no record by its own key.
- **From before.** `saarthi-hub migrate-v1` (`migrate.rs`) reads a database of 0.28.8 to 0.29, whose
  migrations are kept in `migrations-v1/`, into a new file, by the same code that stores a node's events.
  A session's turns are found with the whole of it in view (`harness/claude/past.rs`), and a fork
  inherits its first lines as far as its parent has them. The old file is only read, and the way there
  and back is tried by a test that runs the guide's own commands
  ([[EXP-20261224-k2gsd2]]).
- **From release to release.** `0001_record.sql` is as 0.30.0 has it, and a test holds it to that; what changes is a
  migration more. A hub does not start on a record that a newer one wrote, and says so. A node and a hub of two
  releases next to each other talk: what the older does not know is passed over or, when it is asked for something,
  refused as unsupported, and it never ends the link. Each says its version as they link, and the log on both
  sides which is to be upgraded (`proto/release.rs`).
- **A prompt typed during a turn** joins it, and Claude Code writes it in a `queued_command` attachment and
  in no user line; one still queued when the turn ends is a user line and in no attachment
  ([[EXP-20261225-8eskt4]]). Either is a prompt here, and only the second begins a turn: the first is
  `joined`, an item within the turn, for the statistics and for the rows of the core too. The same holds
  for a message of an agent's or another session's.
- **Agents** (`agents.rs`, ADR-0104). An agent's lines, its parent's and the file beside them are read one
  beside the other and arrive in any order. So its row keeps the latest of each kind of word, its last end,
  its last own line, when it was last woken, and what it is follows from the row: the same words give the
  same agent whichever came first, live or read again. The opening of its latest report is kept with it, from the
message that brought it or, for one its call waited for, from the call's result, and told of until it is woken. One that a session took with it is LOST, and one a
  Stop hook no longer lists is done. An end can be lost all the same: 20
  minutes after its last word, or two hours in the middle of a call, the hub calls an agent `silent` and tells of
  that (only time in which it could hear the node counts; once kept, in `agents.silent_ms`, nothing but its next word takes it back), and nothing waits for it: neither a push, nor the count `AwaitTurn` gives, nor the node's keep-awake. An
  agent of which there is nothing but the lines that started it is another session's, of which this is a fork. Its steps and tokens are its own calls and usage. An event is in the
  conversation of one agent or of the session (`events.agent`), and a stream is of one of them.
- **Deleted stays deleted** as long as the hub's own file knows it. One put back from before does not, and
  the nodes send such a session again: `saarthi-hub delete-again` (`keep.rs`) takes over what another file of the
  same hub had deleted.
- **Reading again.** `saarthi-hub reindex` (`reindex.rs`) reads the records it keeps with the harness
  crate, puts the facts of each event in the place of the old at its seq, and makes what is kept of them
  anew. What had no record, turns above all, stays as it was said. A session whose events say something
  else then is of another `reading`, a count a client's stream begins with: a client that goes on from
  what it kept of an earlier one is sent the last page instead, and drops what it had.
- **Lineage** (ADR-0099). `parent_id` is what History shows. A session with `inherits` reads
  its first events and records through that session, up to the seq `upto`, and numbers its own
  after it. What it reads there is the conversation: not what its parent waited for, had queued
  or was called. Search finds a line in the session that wrote it, and statistics count what
  each session added itself. `forked_at` and `forked_from` say how the hub made it, and outlive
  the parent; a session without them has the parent its node read out of its lines. Before a
  parent is deleted or thinned, its fork with the furthest point takes the lines, at the seqs
  they have, with where they were written (`given`), and the others read them there. A fork is
  written down before its node is asked: one that is refused is taken back, one never heard of
  again after a day.
- **Statistics** come from `usage_messages` and `session_prompts`, so a query reads small rows
  (ADR-0088, [[EXP-20261214-rkr6pb]]). A prompt is what was asked: not a compaction's summary, nor a
  fork's copy, nor one that joined a turn; a turn that an agent's or another session's message began is
  counted apart. A prompt the hub sent
  to a session that takes it as such a message counts as asked.
- **Search** is SQLite's FTS5, storing no text. Sessions rank by their best match, titles over
  text, older ones lower (ADR-0063).
- **Keeping.** Everything stays unless a session is deleted, or `--retain-days` drops the lines of
  ended ones, and the facts read from them, but for the first prompt: their rows and what was counted
  stay (ADR-0065). Health is kept seven days, and closed requests and rate-limit alerts thirty.

Only live state is in memory: linked nodes, commands waiting for an answer, streams waiting to
be joined, and the policy engine's entities.

## 8. Relays and notifications

Three things a client opens on a machine go through one tunnel (`tunnel.rs` at the hub and at the node):
the client opens a stream at the hub, the hub asks the node over its link with `OpenTunnel`, the node starts
on it and dials `Tunnel` back with its id within 20 s, and the hub joins the two. Why something could not be
opened is one message, `failed`, whatever it was.

- **Services** (`ServiceRequest`, ADR-0052, 0057). An HTTP request to a named unix socket on the
  node, from its services file; the node can start the service and stop it when idle. yajna's
  notebooks are one. A service named `changes` gives the app its *Changes* entry (ADR-0095).
- **Terminal** (`Terminal`, ADR-0054, 0078). A shell on the node, only with `--terminal`. The
  shells belong to `saarthi-node shells serve`, a process of its own, which keeps each one's
  screen in libghostty-vt with 10,000 lines of scrollback. A client that attaches gets the
  screen, then the output; several may be attached; hanging up only detaches.
- **Exec** (`Exec`, ADR-0084). `ssh host command` through the hub: stdin down, stdout, stderr
  and the exit status up. The client leaving kills it. It needs `--terminal` too, and is what
  `saarthi connect host command` and `saarthi cp` use, so rsync and git work over it.

**Notifications** (`notify.rs`). A request still open after 10 s, a turn of a minute or more
that finished, once for each thing asked and when its agents are done too (`finished.rs`, by the table in ADR-0104:
an account on the session's row, `work`, that each stored event moves on, and every 10 s time does for those marked `waits`), a session that ended, a rate-limit window nearly used, used up or going too
fast (once per window), and an account about to expire. Each goes to three places: the
clients that hold the `Notifications` stream (ADR-0075), the UnifiedPush endpoints of those
that do not (ADR-0026), and an optional ntfy topic. A kind can be switched off at the hub. The phone answers a request from its
notification (`Push.kt`): *Deny* always, *Allow* where all of the call fits in it, once the phone is unlocked, which only Android 12 and later can ask for.

**Drafts** (ADR-0089): what is typed and not sent is kept at the hub and shown on every client;
the last write wins. In the app a session's line belongs to the model and not to a screen (`Draft.kt`): it knows what the hub and it
last both had, so a word of the hub's takes the place of nothing that is not saved, an older one of nothing at all, and a
prompt whose answer was lost leaves the line when the session shows it. The TUI has the same rules from the core (`draft.rs`), which the app could
take over; its prompts go beside the event loop, and one that was not taken comes back to where it was typed, with the reason.

## 9. Clients and the shared core

All clients use the control service (`control.proto`, 50 calls) with their own token.
What takes its place, `saarthi.control.v2`, is served beside it (ADR-0103). What the hub does for a client is in `control/`, a file a
concern; `v1.rs` and `v2/` put what they are asked to those functions and answer in their own words, and the
admin page's handlers call the same. A failure is a status with a `Failure` in its details, which says to a
program what its message says to a person.

A start, a resume and a prompt that a client asked for under an id of its own (`request_id`) are done once
(`control/once.rs`): the call goes on when its client hangs up or the 18 s are over that it is waited for, and
asked again within the day by the same id it is waited for again, or answered as it was (`asked`); by the same id with
something else it is refused, which a hash of what was asked tells (`asked_hash`); a refusal is told
once and not kept, as nothing was done. After a restart
of the hub its node is asked by the same command, which knows whether it has done it, also when it was restarted
(`asked.rs` in the node, `asked` in its state directory); as long as that cannot be asked, the answer is that it may have
been done. A node that links anew while it is waited for is asked again as well, as it may have been restarted and know
nothing of it: a fork or a resume would be waited for four minutes else. The command's id is made of the caller, the call and the client's id, so a call that the node was asked for by
itself, or that a hub lost its record of, is known too, and answered with the session that it made. Where the session stood
before is written down first, so that whoever asks again waits from there (`asked.cursor`). A session that was lost with its node before the
hub heard of it is written down as one that is over (`Hub::lost`); what an earlier run of the node left unsaid has it tell
of that session too, from its transcript. In v2 a session is one record
with its state (idle, busy, waiting for a person, ended), how its last turn ended, its model, and what this
caller may do with it now, which the policies, the harness and the state are asked for together.
`Ask` puts an app's question to people on a session it launched (`control/ask.rs`): a request of the hub's own, in the
session's events as any other, answered or turned down as an agent's is, which its asker alone withdraws; it is over
with its time, a day or as long as was said, and with its session.
`Sessions.Count` says how many sessions `List` has for a filter, and by each value of its parts (machine, launcher, person,
repository, live or ended, and the label keys that are asked for) how many it would have with that value chosen instead:
each part is left out while it is counted by (`control/v2/count.rs`). The record is read once, for what a session is counted
by and no more, and who may not see a session has it in no number.
`Watch` begins with all there is and goes on with what changes: each watcher keeps what it was told of a session
last, looks at it again whenever something is said of it, and says what is new, or that it has left. A change of
the policies has it look at everything again. A watch opened anew names the sessions its client knew (`known`), of which it says
what became, and hands back the mark of its last `ready` (`since`), after which it is told of those that began and ended unheard. A prompt is answered for once every watcher has heard that its
session works (`Live::heard`), or after a second; one that took longer is not waited for until it has caught up.
`ListNodes`, `ListSessions` and `ListPending` give the state and `Watch` its changes; a
client that falls behind is told to list again. `StreamSession` sends a session's events, as nodes sent
their facts, after a seq, or its last lines and older pages, then live; and first where they begin. It has
the usage of the session's agents and each of them whole when something of it is new, and none of their
items: those are streamed by naming the agent. What
a client may offer for a session, an interrupt, another mode or model, a fork, is what `Session.caps`
says, and never how the session was started; a session `migrate-v1` moved has them by the harness too.

Any other call of a client's, and of the admin page, is done to its end too when its caller hangs up (`activity.rs`,
`to_its_end`): what it writes down it then tells of and holds the hub to. Those that only wait, `Wait`, `AwaitTurn` and `Ask`,
end with who waits, and a node's own calls with the node.

**The core** (`crates/core`, ADR-0009, 0083) turns facts into what a person reads, once for
the app and the TUI:

- `conversation.rs`: what events add up to: the tokens by model, each message counted once however many
  lines it is written as, what each turn took and cost, the model, the context, the queue. How a turn
  ended is an item, once, whoever ended it: its time and tokens, *Interrupted*, *Killed*, or *Failed*
  with the API's words. A message is priced by itself, from the table in `crates/proto/src/prices.rs` that the hub uses
  too: some models ask more for a long prompt, so sums of tokens keep those messages apart (`Spent.long`).
- `rows.rs`: the items, put together by their ids, and the rows to draw. A call and its result are one
  item; one of which only the later part is known is not shown until the call comes, with an older page
  or behind its hook. A turn folds under a summary
  or, for the app, the steps between two things Claude said fold under a count, like ones that
  follow each other as one row; the whole talk can also be asked for as its steps, sifted and searched. An event that comes again replaces what it said.
  Rows are asked for by range, as passing the whole list to Kotlin costs about 150 ms at 5,000
  items ([[EXP-20261209-gmkec8]]).
- `opened.rs`: a session a client has open: its stream, which goes on by itself after a link that broke, older pages, prompts sent and not yet back in
  its events, and a cache on disk of the last 2,000 items, with the seq to go on from and the hub's
  reading they are of. What a stream begins with, as a session is opened or its link comes back, is told in one piece, once it has come, or after 1.5 s; the app lets what
  comes later into its talk ten times a second at most.
- `hub.rs`, `types.rs`, `streams.rs`, `error.rs`: the calls, what they answer, what stays open, what goes wrong. They are
  control v2's, through `saarthi-client`, so a call whose answer was lost is made again by itself where that is safe, and a
  prompt or a start by its `request_id`. A hub before 0.30 has no v2, and is said to be too old at the first call.
- `live.rs`: everything that is, for both clients. `HubState` follows the hub's `Watch` and tells each change, the link's too,
  with the accounts and their models when they are asked for; `Live` is what the changes come to, which the TUI draws. The
  app puts them into Compose's lists. Neither lists, connects again or waits by itself any more.
- `agents.rs`: a session's agents, their order in a list and the words for how each stands. An agent's own conversation is
  an `OpenedSession` too, of which the app draws the same rows; where one was started stands by itself between the
  stretches of steps, in the app and in the TUI.
- `quotas.rs`: the quotas as people read them, which of them a session is nearest to the end of, and to what one can be raised. They come with the accounts
  (`HubState::load_quotas`), as no change tells of them. `Hub::send_again` moves what stands in the way of a refused turn, the quota or the account, and only then sends its prompt,
  by an id made of the session and of when that turn ended: asked for again it is the same prompt.
- `sharing.rs`: an account that is shared: whose it is and with whom, one's own part of another's, full at one's limit, and one number for what others used. `Change::Quotas` brings the weeks that it
  goes by (`WeekInfo`), and `QuotaInfo.mine` says which quota is one's own; it is said as *you*.
- `folders.rs`: what a folder would have a session run (ADR-0114), as lines that the app, the TUI and `saarthi trust` draw alike: by the file it stands in, what changed first, nothing in it that does not show; the words of what trust gives away;
  and `Trusted.moved`, when a folder was another by the time it was to be trusted, which is told by its `seen` and not by the refusal.
- `harnesses.rs`: the agents that a machine says it has, as `Node.harnesses` lists them, each with the modes that it can be started in and whether it runs on the machine's own login alone (`own_login`, from `Harness::takes_accounts`) or under a sandboxed profile alone (`only_boxed`): then `profile_for` picks the machine's one, and `needs_sandbox` has the words where there is none to pick. The forms
  offer whatever is listed; one that the core has never heard of goes by its name. A machine with Claude alone has no such line.
- `join.rs`: an invite's link, what the hub says it is, and taking it with a secret made here of which the hub gets the hash (ADR-0109), for the app and
  `saarthi join`. An answer that is lost is asked for again for half a minute with the same secret. The app keeps that secret sealed until the hub has
  answered, so the same link opened again, by an app that was killed too, joins once. Opening a link only asks what it is, over
  the phone's own network: it goes on the link's tailnet when the person has said so, and `leave_tailnet` ends that identity, in the middle of a join too, and removes its directory.
- `asked.rs`: what is to be allowed, line by line and written out, and in one line with what that lacks, so that the app and the TUI show the same
  of a call and neither lets it be allowed before its end was in view. From a hub before revision 3 it takes the inputs as they are.
- `lists.rs`, `markdown.rs`, `models.rs`: the order of the live sessions (`arrange`: what needs a person, the longest waiting first, then families under the one that
  began them), the session filter and history by day, Markdown (CommonMark and
  GitHub's tables, by `pulldown-cmark`) as blocks and runs, how wide a table's columns are or that it has no room for them, the model picker's choices.
- `code.rs`, `shell.rs`: what the parts of code are, to be coloured: commands by a reader of our own, other languages by `syntect`. All letters stay, in their
  order. Not for where a screen is drawn: the text is plain until it is there.
- `projects.rs`: the project a session is of (its `project` label), the likely one for a folder and the ones to
  pick from, told from the last 200 sessions and the hub's statistics by project. The TUI asks by it.
- `format.rs`, `vocabulary.rs`: amounts, spans, ages and paths as a person reads them; the words and
  signs of a session's state, a shell's, a permission mode and a tool's kind, as the design has them. The
  command line, the TUI and the app have none of their own; an age in a few letters (`26m`) and the time of day
  are the app's.

**The app** (`android/`, ADR-0077): `:core` has the bindings, the native libraries and the one
connection to the active hub; `:ui` the theme and shared pieces; `:agents`, `:yajna` and
`:machines` are a workspace each and depend on those two only; `:app` is the shell around them.
A session open on the phone keeps its own stream. What the app was told while its link was down it asks for as it comes to the
front (`HubState.lookAgain`). Notifications come over a stream held by a
foreground service, with UnifiedPush as the fallback. Notebooks are web pages in a web view
whose requests are answered from the relay; it cannot stream and never sees a request's body,
so a bridge carries event streams and bodies (ADR-0056, 0058). What decides whom a touch or a prompt is for is in `:agents`' `Rules.kt`,
apart from the screens and tested without one (`gradle test`), and what is begun for a request is kept by
its id in the model. A pane's screen moves with it when the phone is folded and is not built again. The core is
loaded in `SaarthiApp`, on one thread, before the screen and the service call it. The terminal draws
libghostty-vt's cells on a canvas ([[EXP-20261114-raqjf0]]). A photo sent with a prompt is
saved on the node, and the session may read it without asking (ADR-0071). The page of earlier sessions (`Earlier`) asks
`history`, or `search` where there are words, and `Sessions.Count` with the same filter at the same moment, so that its rows and its
numbers agree; a project is one of its filters, by the label `project`, and those of none are asked for *without* it. A start and a fork carry the project as a label of their own. What
is done once keeps its request id while nobody has said what came of it, so the same asked again is answered as the
first and not done twice: a prompt for as long as it stands on its line (`Draft.goes`), a start or a resume for ten
minutes (`Connection.once`).

**The command line.** `saarthi tui` does everything through the core, over one connection. The verbs
(`saarthi start`, `send`, `wait`, `ls`, …; `crates/cli/src/verbs/`, ADR-0112) are calls of control v2 by `saarthi-client`, with JSON in forms of their own (`forms.rs`, held to the guide's page by a test) and an exit code
for each way to fail. `saarthi mcp` offers some of them to an agent over stdin and stdout, for the sessions that it started. What is printed for a person goes through `plain.rs`, which leaves a terminal nothing to obey in what a session wrote. `saarthi ctl` is a
command per call of v1, as scripts have had it. `saarthi connect` and `saarthi cp` are ssh and scp through the
hub. Each goes by the first of these that is there (`to_the_hub`): flags and their variables, `SAARTHI_SOCKET`, the token file that `~/.config/saarthi/ctl.toml` names,
the machine's own socket, and who the machine joined as.

What the TUI looks like is in one file, `tui/theme.rs` (ADR-0106): a style for each meaning over the generated
`tokens.rs`, in 24-bit colours, 256, 16 or none, the mark of what is chosen, the headings, the bar of keys. No screen
names a colour. `tui/ask.rs` asks the terminal once, before the first drawing and before anything reads the keys, for
its ground (OSC 11) and whether it draws a word larger than a line (OSC 66); `CSI c`, which every terminal answers,
ends the wait. An answer that comes later is swallowed by the reader of the keys, for ten seconds. A Hindi word is one cell
of the buffer that is as wide as the word, put in after all else is drawn, where nothing lies under it.

**Colours, type and space** are written once, in `design/tokens.json` (DTCG format, ADR-0097): the design's
four themes, the seals' stones, its type, its distances (ADR-0102, `docs/design/README.md`), and beside them
today's roles, each naming what takes its place. `cargo xtask tokens` writes from it `Tokens.kt` and `tokens.xml`
for the app, `tokens.rs` for the TUI and `design/tokens.css` for the admin page and the guide
(whose other shapes and fonts `docs/guide/drawn.py` takes from `design/tools`). The
copies are committed. Tests in the workspace's suite fail where a copy is not what the file says, or a theme
leaves the design's limits. `design/tools` draws the design from the same file and checks the drawings
(`nix run .#design -- check`). In the app `:ui` has the design's ground (`Look.kt`: the theme and the Hindi, chosen in
Settings and read through one CompositionLocal; `Guides.kt`: the lines everything stands on) and its parts, a composable
each, with their previews in `Previews.kt`. The drawn shapes are the design's own: `nix run .#design -- paths` writes them to
`:ui`'s `res/raw/shapes.json`. A screen not rebuilt yet reads the old names in `Flame`, which are the new roles by what
`tokens.json` says each becomes. The TUI, the admin page and the guide read the themes when they are rebuilt.

**Apps** use `saarthi-client` or the protos, and may embed a node.
`crates/node/examples/app.rs` does both, and a hub test runs it.

**The library** (`crates/client`) is control v2 with what each app got wrong by itself. `hub.rs` makes every call: again when
no answer came, for as long as its patience, if that changes nothing or has a `request_id`, and else it says that it may
have been done (`failure.rs`, which tells what never left this machine from what was sent). `session.rs` keeps where its holder is
in a session's turns, the cursor that a start or a prompt gave, for the next `Wait`. `follow.rs` and `watch.rs` run on tasks of
their own, which open a stream again from where they were, after a wait that grows to 15 s, until nobody holds them or the right to it is
lost. A `Watch` opened again names the sessions it knew, holds what comes against what it had, and tells the difference as changes. `v1.rs` is the
older API's client, for `saarthi ctl`. `crates/hub/tests/never_lost.rs` kills a hub and its node at random under apps on it and compares what
they were told with what claude read and with what the record says; `apps.rs` cuts the way between them.

## 10. Confinement

A launch profile (`--profiles`, ADR-0038) is a named way to start a session: `host`, `seatbelt` on macOS, through mxc with a profile of ours, or
`bubblewrap` on Linux, by `bwrap` alone (ADR-0105). What a session may do is worked out once, as a list of rules on paths, an environment and
a kind of network (`containment/rules.rs`), and each backend behind the `Containment` trait makes it its own. On Linux a session's stdin and stdout are sockets, on
the host too: a pipe can be opened by whatever runs as the same user (ADR-0110, [[EXP-20261228-4pekn0]]). The node registers its profiles, and a client names one in a
spawn. One that asks for what the node cannot do is refused by its name, at a resume too, and never started with less.

What holds everywhere: **no account's token of the hub's is in a session's reach**, only the dummy, for every
session under a hub account (section 5). The machine's own login is in reach on the host, and in no sandbox.

What a sandbox adds:

- Files: the working directory, the session's own directory and the profile's `readwrite` paths can be
  written; `/nix/store`, its `readonly` paths and the linked Claude files read; the rest of the
  home directory is closed ([[EXP-20261016-rq1407]]).
- Network: `network = "open"`, the default, has every host but the machine itself; `"none"` has nothing but the session's own
  sockets; `"allowlist"` has what its `allow` names, see below. Inbound and loopback TCP are closed in all. On macOS it is IPv4 alone,
  since `::ffff:127.0.0.1` is no `localhost` to seatbelt ([[EXP-20261225-rwyvtp]]). Allowing loopback in seatbelt
  allows every inbound connection, so hooks leave as `curl` to a unix socket of the
  session's own ([[EXP-20261107-413q82]]). What comes there is that session's, and one that names another is refused.
- A list of hosts (`egress/`): the node carries each connection itself. `Way` decides by the rules (`egress/rules.rs`), looks the name up, dials the address that it checked, reads the
  host that a TLS connection asks for (`egress/hello.rs`) and tells what it refused, as a notice of the session's and in `<state>/egress/<id>.json`, which `saarthi why` reads.
  How a connection comes to it is the system's: on macOS a proxy a session on loopback (`egress/proxy.rs`), the one port that seatbelt lets it dial, with a password; on Linux
  sockets of the node's in the box's network namespace (`egress/inside.rs`, [[EXP-20261226-7bbc2e]]), made by a process that enters it before anything runs there: every address is the box's own, the node listens at all of them on
  each port of the list, its resolver gives a listed name an address that stands for it, and a packet socket sees what is tried besides. This machine's and link-local
  addresses are closed always, private ones unless the list has the address. With `audit` the network is open, on Linux by `pasta`, and what the list would refuse is told.
- Sockets: on macOS open egress covers unix sockets too, so all are refused but those under what may be written, and with `open` the
  resolver's, the Nix daemon's and those that the profile's `env` names ([[EXP-20261225-n6ffnc]]). With `none` the daemon needs
  `nix = true`, as it fetches from any host for whoever asks; the node tells clients of both (`LaunchProfile`).
- What is saarthi's own is kept from every box whatever its profile grants (`containment/kept.rs`): the node's state
  directory, `~/.config/saarthi`, where the wrappers, the API proxies and the shell holder listen, every profile's state
  directory but one's own, the token files. So are the harnesses' own directories in the home (`~/.claude`, `~/.pi/agent`, `~/.codex`), but for what a profile names in it, and
  whatever it names the files with the user's login (`Harness::secrets`). On Linux a session whose grants show the directory of a *file* of these is
  refused, as a mount over a file goes when the file is replaced ([[EXP-20261225-rwyvtp]]). No directory above these can be renamed from inside, on macOS by
  a rule, on Linux as it is mounted on itself: moved, what is denied would be in the open under another name.
- Terminals: only one that was made inside can be opened.
- Environment: only the profile's, not the node's. On the host, with no box, a session has a list of the node's own (`containment/host.rs`, `KEPT`) and what the login
  shell sets.
- A directory per session, `<state_dir>/s/<id>/` (`containment/own.rs`): its Claude config directory, scratch and home, its
  hook socket, its API proxy's (ADR-0050, [[EXP-20261110-g5mh89]]) and the one by which it calls the hub. A project's memory is the profile's, in
  `<state_dir>/claude/`, where all sessions of a profile were until 0.29; one of those is moved to its own directory when
  it is resumed. Where a session was started is written beside its directory, `s/<id>.cwd`, as what is in it is the session's to
  write. Once a day the node deletes `home/` and `tmp/` of those that were last there 30 days ago (`containment/sweep.rs`): moved by descriptors to
  `s/gone/`, where no session writes, and emptied there, no link followed. The node reads every session's transcript there and no registry: a session in a box is its own child.

What is different on Linux: what is not granted is not there. The box has its own user, mount, pid and network namespaces. The node starts `bwrap` with
nothing between, from a thread that lasts as long as the process, since `--die-with-parent` means a thread
([[EXP-20261225-n6fpkk]]); its arguments, with the environment in them, go by a descriptor, as `ps` shows the others to everybody. It gets a session keyring of its
own, as no namespace keeps the node's from it. With an open network
`pasta` joins the namespace from beside while the box waits, and forwards names to the machine's resolver. A kill ends all that is in the box. A machine that allows no user
namespace has the profile refused at the node's start, with what to set.

**Against what.** Either is a guard rail against accidents and stray writes. It does not keep
data in while egress is open. One session of a profile does not see another, but for what they write into the same
project and its memory. A host session, however started, has the user's whole account.

## 11. Network

Every connection is TCP on the host's network or on a tailnet identity of the process's own,
through libtailscale (ADR-0004, 0015, 0048, [[EXP-20261112-rq8kgc]]).

- **The hub** serves on `--listen` and on each `--tailnet`, with an identity and a state
  directory per tailnet. It records which tailnet a node came over and who the tailnet says it
  is; the token alone admits it.
- **A node** with `--tailnet` reaches the hub only through its own identity. If the tailnet logs
  it out, it closes the identity and joins again with the auth key
  ([[EXP-20261224-hd4vct]]). Started while logged out, tsnet waits without a word, so the crate
  looks every 5 s, says in the log what is missing and joins again once another key is there;
  so for the hub.
- **The app** has an identity per hub that has an auth key, kept encrypted under the Android
  Keystore as the hub's client token is, and out of the phone's backups; without one it uses the phone's network (ADR-0049, [[EXP-20261113-1h4ztf]]).
- **The command line** goes by the machine's node where that has a socket of its own; else through `saarthi agent`, a process per user that holds one
  identity and carries bytes from a private socket. It starts on demand and leaves after ten
  idle minutes (ADR-0085): two processes on one tsnet state knock each other off
  ([[EXP-20261211-j444nn]]). `--direct` uses the machine's network.

An auth key is needed for the first join and after a logout. A start from saved state returns
before the hub's name resolves, so the first dial may fail and is tried again. HTTP/2 pings
from both ends find a dead link within half a minute.

libtailscale is built by Nix: a static archive, and for Android a shared library with a Go file
of ours that lists the interfaces, as the app's sandbox denies netlink.

## 12. Deployment

- **Nix modules** (`nix/`, ADR-0041), exported by the flake and imported by neusis:
  `nixosModules.saarthi-hub`, a hardened systemd service, and `homeModules.saarthi-node`, a
  launchd agent or a systemd user service. The node's module writes the hooks into Claude
  Code's settings, and with `terminal` runs the shell holder as a service of its own, so an
  upgrade does not end the shells.
- **A bad optional setting costs that setting, not the process** (ADR-0044): a spawn root that
  cannot be made, a profiles or services file that does not parse, a tailnet that cannot be
  joined.
- **One version**, in `Cargo.toml`, for the hub, the node, the command line and the app;
  `cargo xtask bump` raises it. They are released together. Between two releases it is the next one's with `-dev`
  (`cargo xtask bump 0.31.0-dev`), of which no release is made.
- **A release** (ADR-0107, proposed) is made by a tag `v<version>` on `main`: `.github/workflows/release.yml` makes a draft
  with an archive of the three programs for each system, the app when the owner's key is there, checksums and
  attestations, and the owner publishes it. The archives are `nix build .#portable` (`nix/portable.nix`): on Linux static on musl,
  linked by zig, with a constructor of ours that starts Go's runtime (`nix/portable/start.c`, [[EXP-20261225-cyez13]]); on
  macOS signed ad hoc. `nix/portable/smoke.sh` tries them where there is no Nix. No release has been made this way yet;
  `docs/releasing.md` says what the owner does.
- **`THIRD-PARTY-NOTICES`** is made by `nix build .#notices` from what is built with (`nix/notices.nix`): the crates, the Go
  modules, the app's libraries, and the rest by hand.
- **Checks**: `nix flake check` runs rustfmt, clippy, every test, the node without its features,
  the modules, the notebook, the table list, the version, the third-party notices and their licences, the protos against the last
  release's (`buf breaking`, `nix/protos.nix`) and the guide. CI runs it on Linux and
  macOS at each push and publishes the guide from `main`.
- **The app** is built in `nix develop .#android` (ADR-0024).

## 13. Known gaps

Harness and events:

- A node watches the hooks and the registry of its first harness alone. It still speaks of Claude Code where the account does (the usage endpoint, the
  cached usage, the API proxy) and in what a profile or a command line names.
- A held request comes to clients with the tool's input as the harness has it, and the core finds what to
  show of it, and a question's options, by Claude Code's names (`lists.rs`); so are an answered question's
  picks read back from the words of its result.

Identity:

- There is no page for apps yet: `saarthi invite app` makes one, and `Admin.SetGrant` changes its grant.
- Nodes cannot be shared (`shared_with` is always empty), and the `History` and
  `ReportSession` actions are never checked.
- Policy is decided row by row over every session ever recorded, all of them in memory.

Confinement:

- No limits on CPU, memory or time.
- On Linux a box with a list cannot listen on a port of the list, has no UDP, and an IPv6 address that it dials is refused without a word of it.
- On Linux an open box dials the machine by its other addresses, as a tailnet's, as any host of that network does.
- On macOS no box runs a TCP server, as `listen` is refused: no rule tells its own from another's ([[EXP-20261226-7c7rvj]]).
- On macOS a box reads the arguments and the environment of the user's other processes, which the system gives to all of
  them and no profile can keep back.
- The hook endpoint for sessions on the host takes events for any session id from any local process.
- PreToolUse is recorded only; no rule can allow or refuse a tool (ADR-0011).

The hub:

- While it is away nothing answers clients, on the session's own machine either, and sessions
  under its accounts stop.
- It does not rejoin a tailnet that logged it out until it is restarted; nor does the agent.
- A fork made at a terminal (`claude --fork-session`) is stored whole, beside its parent; only
  what the hub forks inherits, and what `migrate-v1` moved.
- A fork needs the hub, on the parent's machine too, though the node could write it from its
  own file.

Clients and releases:

- A session on the host is held to its own socket by its environment alone (ADR-0109, 12): it can go by the machine's, and is then the machine's user.
- An agent that uses `saarthi mcp` outside a session is to the hub the client whose token it has: what it is kept from there is the server's own doing.
- No licence, tagged release or published binary; the APK is built by hand, for arm64 only.
- yajna does not serve `changes` yet, so the app shows no *Changes*.
- saarthi, sandhi and nitya each have a copy of the tailnet crate (ADR-0098, proposed).
