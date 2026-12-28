# ADR-0110: An app and a session are callers of their own, each held to no more than whom it acts for

Status: proposed; amended by ADR-0113
Date: 2026-12-25
Amends: ADR-0080, ADR-0081, ADR-0082, ADR-0094, ADR-0103

## Context
ADR-0081 wrote policies for apps and ADR-0082 a prefix, `sa_`, for their credentials. Neither was built: an app has a client's credential and may do all that its person may, and the policies match nothing. An agent that is to start another session has no way but its person's own.

`docs/cleanup-plan.md`, 5.4 and 5.5: an app acts within a grant, and an agent calls as its session, may start sessions, and sees and steers those alone.

[[EXP-20261225-fwr6fy]] put both into the hub's schema and policies. A session can be principal and resource, and stand *in* the one that started it, so that `resource in principal` is itself and all below it. None of 7,839 requests of today's principals is decided otherwise. **One request does not hold an app to its person**: a
`forbid` made for ana did not touch her app, and the app went on spending an account that ana had lost. Asked of each in turn it held. A decision costs 24 µs on a busy Mac.

## Decision
**1. A caller is allowed what everybody it acts for is allowed.** Each call is asked of a chain, and one refusal refuses it:

| Caller | Asked of |
|---|---|
| a person, or their client | itself, as now |
| an app | the app, then its owner |
| a session | the session, then the app that it is of, if any, then the person it is for |

So a grant cannot give what its owner has not, on the day of the call and not only when it was made; an offboarded person's apps and sessions stop with them; and whoever writes a rule for a person has written it for what acts for them. A refusal names the one in the chain that did not have it.

**2. An app** is a row of its own with an owner, a grant and an `sa_` credential, which an invite makes (ADR-0109).

```
Grant { nodes, profiles, accounts, terminal: Bool, bounds: Bool, extras: Bool }
```

- It sees and steers the sessions that it launched, and all that those started. It answers their requests, and puts questions on them (`Ask`).
- It starts sessions on the granted nodes, in the granted profiles, under a granted account and never under the machine's own login.
- `terminal`, `bounds` (ADR-0103's prompt and tools) and `extras` (variables and servers) are off unless given.
- **Whoever may answer for an app's session may let it run anything.** So a grant of the profile `host` is a grant of the machine's user, and the page says so where it is ticked. Without a terminal it is one step further and no wall.
- A grant is changed on the page or with `saarthi admin app`, by whoever may invite it, and holds from the next call. Without `--nodes` an invite is refused: there is no grant of everything.

**3. An app's own node.** A node that links with an `sa_` credential is that app's, called `<app>/<name>` by the name that the app gives it. There is no node's credential and no `app=` line. On it the app starts what it likes, in any profile and under the machine's own way too, as the machine is where the app runs. Two under one name
at the same time are refused, the second one, so that an app started twice hears of it.
- `Node::start` returns once the node is registered, with its id and a client: `node.client().start(…)`.
- `Options` loses `user_claude`, `shell` and the daemon's tuning. The machine's parts go into `machine.rs`, behind `daemon` (ADR-0094).
- A session on the host starts from a cleared environment, on every node: `HOME`, `USER`, `LANG`, `TERM`, `SHELL` and what the login shell sets. What the node was started with, its own secrets among it, stays behind.

**4. A session has no credential.** The node gives each that it starts, and each under `saarthi run`, a socket of its own, named by `SAARTHI_SOCKET`: `<state>/sessions/<id>/control.sock`, where a sandbox has it granted (ADR-0105). A call on it the node carries to the hub with its **own** credential and `saarthi-session: <id>`.
- The hub takes that header from a node's or an app's credential alone, refuses a call that has it beside a client's (2026-12-26), and only for a session that is live and on that node. A node's credential without it opens nothing of `control.v2`.
- One that a caller sent is taken off, on every socket.
- Under `saarthi run` the socket is there before the session is known. Until it is, a call on it says to ask again.
- A session that somebody started by hand, without `saarthi run`, has none: what it calls, it calls as the machine's owner.
- With the hub away it is refused.

**5. What a session may do, unless a policy says otherwise.**

| | To itself | To those below it | To others |
|---|---|---|---|
| read: events, `Wait`, `List` | yes | yes | no |
| label, but by none that a quota goes by | yes | yes | no |
| interrupt, kill, stop a task, unqueue | no | yes | no |
| prompt | no | yes; one in `plan` only those in `plan` | no |
| resume, fork | fork | as a prompt, on the account it has | no |
| **answer a request** | **no** | **no** | no |
| change the mode, the model, the account; delete | no | no | no |

It starts another **as it is itself**: on its own machine, in its own profile, its own mode and its own account, and with its own `Bounds`; from a sandbox in its own directory or below. It may add a prompt and forbid tools, and not allow tools or lend anything. At most 8 below the same first session live at once, 3 deep.

The reason is one: **a session must not get by another's hand what it is refused itself.** A child in a looser mode, or outside the box, or whose held call its parent allows, would each be a way round the person. And so would a child that the person let do more, once its parent is held to `plan`: such a parent gives work to those in `plan` alone, and stops and reads the others as before. The harness says which mode changes nothing (`Harness::only_plans`). So a request of a child is a person's to answer, and shows on the phone as any other, with the session that asked for the child.

Its machine it sees by name, and no other. No account, policy, person or invite is within its reach.

**6. `launched_by` is `app:<name>` or `session:<id>`**, the hub's word as ever. What a session starts has its owner and its app. The filter `me` is, for a session, what it started itself; without a filter it is shown itself and all below.

**7. `can` is by the caller**, as ADR-0103's rule 9 has it, asked of the whole chain. A list is narrowed by the hub's query first: an app's sessions by its id, a session's by those below it, a member's by owner and node. A page of 50 with 13 acts takes 16 ms for a client, 34 for an app and at worst 51 for a session, on that same Mac.

**8. In the schema**: `Session` is a principal of what the table has, is in its parent, and gains `profile`, `account` and `mode`; `Grant` gains `bounds` and `extras`; a `Spawn`'s context gains `mode`, `depth` and `live`. The texts tried are in `spikes/37-identity/cedar/`. A policy that somebody stored goes on to hold as it is.

**9. An agent uses it** through `saarthi start … --wait` and `saarthi mcp`, which find `SAARTHI_SOCKET` by themselves. saarthi writes neither into a session's settings: whoever wants it, adds it.

## Who holds what

For the guide. "Ends" is what is done when it leaks.

| Holder | What, and where it lies | What it opens | When it leaks | How it ends |
|---|---|---|---|---|
| **A person** | a passkey, in their device or its keychain; a cookie of 12 hours in that browser | the admin page as that person: for an admin everything | the passkey does not leave its device; a cookie that is taken opens the page until it is over | remove the passkey, or sign out; offboard the person, which ends all they hold at once |
| **A phone, a laptop** | `sc_…`, in the Android Keystore or a file of mode 0600; perhaps a tailnet identity | what its person may, from any network that has the hub: for the owner all machines, and a shell where there is a terminal | everything of that person's, until somebody sees it. The page has each one's last call and address | revoke it on the page: its next call fails, its streams close, and it is sent no push any more (since 2026-12-27; a hub that starts forgets the endpoints of those let out before). Take the device off the tailnet. Look at what it invited |
| **A machine** | `sn_…` and `sc_…`, in `identity.toml` or its secret | `sn_…`: to say what its sessions did, to spend its owner's accounts, to read its own sessions' transcripts, to call as one of its sessions. `sc_…`: as a phone's, but for every admin call and every invite | with `sn_…` a stranger can take the machine's place and spend quota; with `sc_…` they are the owner but for admin calls. The accounts' tokens are not there | revoke both; `saarthi invite machine <name> --replace`, by hand or as a new secret. Its sessions go on by themselves on the machine's own way |
| **An app** | `sa_…`, where the app keeps it | its grant, and of that no more than its owner has: its own sessions on the granted nodes. With the profile `host` that is the machine's user | sessions on those nodes, at the cost of those accounts | revoke it, or take from its grant, which holds from the next call; its sessions are listed and can be ended |
| **A session** | nothing: a socket that the node knows it by | itself and what it started, on its own machine. **On the host, whatever its user may, the machine's socket included** | there is nothing to leak. An agent that is talked into something has this much | end it, and those below it. The node ends the socket with the session |
| **The hub's own socket** | nothing: a file that the hub's user and root can open | one call, an invite of any kind, and so the owner's place | who has it is root at the hub, and has the database and the secrets' key | an invite not used is withdrawn on the page; each is recorded as `hub:socket`'s |
| **The machine's socket** | nothing: a directory of the user's | the owner at the hub, but for admin calls and invites; with the hub away the machine's own sessions | whoever runs as that user, an agent on the host too | revoke the machine's client: the node goes on, and the socket has its own sessions alone |
| **An invite** | a code, on a screen for a while | one credential of its kind, once, within ten minutes | whoever is first has it, and the other is told that it was used | withdraw it; revoke what it made, which the page shows with its name and address |
| **The tailnet's key in an invite** | in the link, when asked for | the network, as far as its tag goes, **after the code is dead too** | a stranger's device that reaches the hub's port and has no credential there | revoke the key at the tailnet, and give the hub another |
| **A setup token at a machine** | a file of mode 0600, named by the node's configuration | that Claude account's quota, for a year | the quota, from anywhere | revoke it at Anthropic |

What none of this holds against: root on a machine, root at the hub, and an agent on the host that wants to be its user. For the last there is the sandbox.

## Alternatives considered
- **A grant checked once, when it is given**: cheaper, and it goes stale with the first account taken back.
- **The app *in* its person, with `forbid`s for what it may not**: what is forgotten is allowed.
- **A credential in the session's environment**: every tool of its sees it and can take it along. A socket cannot be taken along.
- **A session as its person, but for a list of what it may not**: the same as for apps.
- **A child may be stricter than its parent**, as in `plan`: harmless, and needs an order among a harness's modes that no harness tells. It can be a policy once one does.
- **A parent answers for its children**: convenient for an agent that runs many. It is the way round the person that 5 is there to close, unless the parent runs in a mode that asks for nothing, and then its children do not ask either.
- **No limit on children, as each costs a call that the person allowed**: in `auto` nobody is asked.
- **The hub asks by the whole line of sessions above**, not of the first alone: each is as its parent, so the answer is the same.
- **The credential of an app's node apart from the app's**, as today's `app=` line: two secrets to give one program.

## Consequences
- Three questions for a session's call and two for an app's. For an app with long lists this is what to look at first.
- A session's mode and account are attributes now, so the live set follows each switch.
- `Authz` takes a chain where it took a client's name, in some fifty places. That is the layer of D7 (5.6 of the plan), which should come first for this alone. It is built (`who.rs`), with a chain of one.
- **Sessions that an app started before it was one** are its person's and stay so. yajna's older lessons are not shown to its new credential.
- An app that used what its person has (all nodes, a terminal) is refused until its grant says so: yajna and nitya need theirs written at the cut-over.
- A guard for the sandbox, a habit on the host: said in the guide in these words.
- Not tried: two nodes of one app.

**As built in the hub (2026-12-26)**, for 1, 2 and 5 to 8. The app's own node (3) and the session's socket (4) are below.
- An app goes by an id, its name and eight random digits, `notes.3f9c21ab`: `launched_by` is `app:notes.3f9c21ab`. Another of the same name has nothing of the first.
- The owner is asked for `Notify` and `Resolve` as well. A policy that forbids everybody but the app binds the app: it has to name the clients.
- A person in no role may nothing, by a rule of the hub's own (`the-offboarded`). Without it a session of theirs on another's machine went on, as its owner is its owner still.
- An app and a session have control v2 alone, and not what a person types and has not sent; what they send does not empty that box.
- `Resolve`, `Ask`, `SetModel`, `SetPermissionMode` and `DeleteSession` are no actions of a session's in the schema, so that no policy gives them.
- The eight are counted at a resume too: else eight ended ones could be gone on with beside eight new.
- What a parent in `plan` may not is the policy `session-plans` (the coordinator, 2026-12-26). Any other mode is not compared: no harness says which of two is the stricter.
- A session that goes on with one below it does so in the mode which that had, and not in the person's own as a person would.
- Lists are decided row by row, as a member's are, and not narrowed by the query first (7): that is for 5.6 of the plan.

**The app's own node, as built (2026-12-26)**, for 3:
- It is in the grant, `own_node`, off unless given. An app whose grant names machines alone would else bring one more, unasked.
- It is called by the app's id, `notes.3f9c21ab/worker`, as another app of the same name has nothing of the first.
- Under a hub's account only one of the grant. `bounds` and `extras` are asked for there too.
- `Node::start` does not wait for the hub: an app starts with the hub away as a machine does. `Node::linked` waits, and gives the id or the hub's refusal; `Node::client` is the client.
- A second start is told from a link that came back by `Register.instance`.
- The environment keeps more than the ADR listed: `PATH`, `LOGNAME`, `TZ`, `LC_*`, `TMPDIR`, the ssh agent, the display, the session bus, the XDG directories, and where the harnesses' directories are.
  A login shell sets none of these, and without them git over ssh and a moved `~/.claude` stop working.
- What is the machine's is in `machine.rs`, behind `daemon`: `Options.machine` has with it the identity, Pi, the usage and what no sandbox may read. An app has no such field without the feature. The shell, the user's
  Claude directory and the times are in `Options.tuning`, hidden from the documentation, as the tests set them on an app's node too.

**As built in the node (2026-12-26)**, for 4 and 9, after [[EXP-20261226-ktshq6]]:
- A sandboxed session's socket is `control.sock` in its directory. One on the host has it in the directory of the API proxies' sockets, by a random name, and not in `<state>/sessions/<id>/`: its path has to be short, and under
  `saarthi run` it is there before the session is.
- What a caller says of itself is not refused but passed over, a good credential too: whatever comes over the socket is the session.
- It is not told to ask again at once: the node waits up to eight seconds until the hub has heard of the session. Claude Code starts its MCP servers before that, and one that ends is not started again.
- `SAARTHI_SOCKET` is set for a session on the host also when its socket could not be made, so that it calls as nobody and not as the machine's owner. It cannot be lent, nor set by a profile, nor by the `env` of a project's settings, before which it goes for Claude Code ([[EXP-20261226-phcx0z]]).
- What goes before it (ADR-0109, 11), `SAARTHI_HUB` and its like, is taken out of a session's environment. What a file of the shell's exports each time stays before it.
- Each has a connection to the hub of its own: one that reads slowly holds up nobody else, the machine's user least of all.
- A session's `claude` started by hand, or by `saarthi run` within `saarthi run`, is that session. One by `saarthi run` in a session that the node started is a session of its own that nobody started: on the host, where nothing holds it anyway.
- `saarthi mcp` in a session leaves the mode to the hub, as `manual` for all that did not say one was refused to a session in another mode.
- An agent that was told no more than `not allowed: Spawn on this node` took it for a matter of accounts, and asked its person for another login. The refusals say now what a session may, and how many live.
- A hub of 0.30 knows no session as a caller: the node says so, and nothing is done by the machine's client instead. A session of a node of 0.30, or under a `saarthi run` of that time, has no socket and calls as before.

**A session in a sandbox starts others in its own directory alone (2026-12-27).** The working directory is what a sandbox lets a session write, so a child in another directory was a way out: a review had a boxed session read and write a project beside its own by starting one there, with nobody asked. By 5's reason it now starts, forks and goes on with sessions only in the directory that it was itself started in, or below, and `create` makes one only below.
- **The node judges**, by the real path, as it knows the disk and has written down where the session was started, where that cannot say otherwise (`Own::began`). The hub says who asks (`Command.for_session`). What is not there and what is not allowed is refused in the same words.
- On another machine it starts none, whatever policy somebody stores (`a-boxed-session`, a rule of the hub's own).
- What else a profile lets it write, a cache, or the main checkout of its worktree's repository, is not its directory: a child there would have the whole of it as its own. Nor is a worktree that it adds beside its own. Such a one its person starts.
- A session on the host is its person already (4), and nothing changes there.
- The directory is looked at again just before the sandbox is made, as the session can put a link in its place. Between that and the start of bubblewrap, which follows links, a moment is left; seatbelt goes by the real path.

**What a machine may say (2026-12-27).** A machine's node is a program that its person can change, and people beside the owner have machines. So **a node speaks of its own sessions alone**: of one that the record has as that node's (a session, one that it was asked to start, one deleted), or as nobody's yet. That is one question, `may_name` in `db.rs`, asked with the message at hand and not once for a link. A review found that a node which reported a session by its bare id took over another person's, and read it.

| Where a node names a session | What holds it |
|---|---|
| `Session`, and `Register.sessions` | `Db::session_id` asks `may_name`. One with its harness's id is given another id, as where a state directory was copied to a second machine; one without cannot be told of that and is refused. The upsert has the node in its condition |
| what the policies know of a session | `publish_session` takes an id and reads the record by node and id. What the node says of a session (its launcher too) makes no entity |
| `Arrival`: events, records | `Batch::open` asks `may_name`; left out, and the link goes on |
| `Arrival.begun`: who started it, labels, bounds | `Db::begun_there` asks `may_name` |
| `PendingRequest`, `Register.pending` | a fact of its session, so as an event; who listens is told of what was stored alone |
| `PendingClosed`, `Register.closed` | found by node and id; nobody is told that another node's is closed |
| `State.parent` | looked for among the node's own sessions. Of any other the harness's id stays as it was said, so that no `s_…` is learned by it |
| `CommandResult.command_id` | taken from the node that was asked alone |
| `CommandResult.session_id`: made for this call before | `may_name`; the start fails |
| `ClaudeApiHead.session`: whom an answer is counted for | `may_name`, or none |
| `SessionTranscript` | the entity, which is there by the record alone. A fork is its node's before that is asked for it, and what it inherits is all that a node reads of another's |
| `TunnelUp.id` | the node that was asked to dial it (ADR-0057) |
| `saarthi-session`, beside a machine's credential | a session that lives, on the machine whose credential it is (4) |
| `Session.account`, `AccountRequest` | an account that the node may use (ADR-0113) |
| `State.windows`: how much of an account is used | believed of the account's owner's machines; of any other's the hub has it by what it relays (ADR-0051) |
| shells, services, memory, uploads | named within one node, by which they are asked for; a file of a fork's memory is a plain name to the node that takes it (ADR-0087) |

Between nodes a session still moves as it did: a fork has an id of its own and is written down for its node first; a copied state directory gets ids of its own; one deleted stays deleted. A transcript that somebody copied by hand to another machine and forks there no longer shows which session it came from, though both be the same person's.

**Decided by the owner on 2026-12-25**: a session does not answer the requests of those it started, as that goes round the person (5); at most 8 live at once, 3 deep (5).

**What the owner might decide otherwise**, and was not asked: that a session has its socket only when its start asks for it, and not always; that an app's sessions may be prompted by its owner, which they may here.

**Amended 2026-12-28**, by [[EXP-20261228-4pekn0]]: on Linux the stdin and stdout that the node holds of a session are sockets, on the host and in a sandbox. By `/proc/<pid>/fd` a command of the session's could open the pipes that they were, read the node's answers and write its own: Pi was put back into `bypassPermissions`, Claude Code into `acceptEdits`, by a command that had been allowed once.
Where `kernel.yama.ptrace_scope` is 0 a program of the same user may still take them. macOS has no such way, and pipes.
