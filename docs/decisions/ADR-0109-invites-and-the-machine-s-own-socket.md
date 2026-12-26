# ADR-0109: An invite makes every credential, a machine keeps its two in one file, and its node answers on a socket of the user's, with or without the hub

Status: proposed
Date: 2026-12-25
Amends: ADR-0004, ADR-0064, ADR-0082, ADR-0085, ADR-0103

## Context
Today a credential is a line that somebody writes into two files, one at the hub and one where it is used, or a token copied off the admin page. A phone is paired by a code with its long-lived token on
the screen. The command line needs a token of its own on every machine, and reaches the hub by a second device on the tailnet. With the hub away nothing answers anybody, on the machine that runs the session either.

The owner has settled (`docs/cleanup-plan.md`, 0.2 and section 5): a machine of the fleet takes its identity from one secret file, `saarthi join` with an invite is for people and machines that are onboarded, invites are made from the admin page too, any process of
the node's user may act as the owner over the machine's socket for now, and sessions run, and are answered, while the hub is away: on a manual login, or on a setup token that the machine holds.

What was not known was tried first:
- [[EXP-20261225-fwr5m5]]: the uid of a socket's peer holds on macOS and Linux, from inside a sandbox and a user namespace too. **Nothing else about the peer does**: a session's process that forks twice cannot be told from a person's. A socket whose path is denied to a sandbox is reached
  by moving its directory; a denied directory is not.
- [[EXP-20261225-fwr5vj]]: on a real node with a prototype of the socket, the hub stopped in the middle of a held call, the call was allowed at the socket, another session was started, held, allowed and answered, and the hub had both under the same ids afterwards with nothing missing. Four
  things are not there for it yet (8 below).
- [[EXP-20261225-fwr6am]]: a session on a setup token sends that alone and leaves a login beside it unread. Refused, it ends, and does not fall back.

## Decision
### Invites

**1. One link, one way in.** A new table, `invites`, beside `enrolments`, which stays for the passkeys of the page so that a hub of 0.30 can be put back on the record: the code's hash, its kind, for whom, by whom, until when, what it yields, and what came of it.

| Kind | Yields | Good for | Who may make it |
|---|---|---|---|
| `person` | a passkey on the admin page, as today | 24 hours | who has `ManagePeople` |
| `client` | a phone's or a laptop's credential, `sc_` | 10 minutes | the person themselves, or an admin (`ManageClients` on the person) |
| `machine` | a node's, `sn_`, and its owner's client there, `sc_`, together | 10 minutes | the same; a member's own machine is theirs to add, where today it takes an admin |
| `app` | an app's, `sa_` (ADR-0110) | 10 minutes | the same. Not built before there are apps with a grant: until then an `sa_` would be a client with all that its person may |

`--for 24h` is the longest. The link is `saarthi://join?v=2&hub=<address>&kind=<kind>&code=<code>`, as text and as a QR, shown once; `saarthi://pair` goes with the token files. A `person`'s stays the page's `https://…/enrol#<code>`, since a browser opens it. The code is 128 random
bits, `si_…`: too long to guess, short enough for a QR that a camera takes off a terminal.

**2. Whoever joins makes its own secret.** `Hub.Invited(code)` says what the invite is, without spending it: kind, person, name, the hub's name. The person confirms. `Hub.Redeem` then carries the code, a name for the device, and the **SHA-256** of each credential, which the device
has made: 32 random bytes behind the prefix, as ADR-0082 has them. So
- the hub never has the secret, neither to send nor to log;
- the same `Redeem` made again within the invite's time is answered as the first was. A phone whose answer was lost on the way does not hold a spent code and nothing else;
- another device with the same code is refused: "this invite was used, or is over". So is one that never was, in the same words.

Both calls are the only ones of `control.v2` that take no credential.

**3. An invite and what it made hang on whoever made it.** Each credential keeps `invited_by`. An invite not yet used dies with the credential or the person that made it. Revoking a credential lists what it invited and offers to revoke that too: a stolen laptop may have made itself a phone. (A machine's own client invites nobody: 10.)

**4. A new one in place of an old.** `saarthi invite machine ghost002 --replace` is for a name that is held. The machine keeps its id and its history, which go by the name. **The old credential ends when the new one is first used**, not when it is made, so a machine that is off while the
fleet is deployed is not locked out. The page shows it as waiting until then.

**5. The tailnet's key is in a link only when asked for** (`--tailnet`), from the one file that the hub is given to hand out (`--invite-authkey-file`). The code dies in ten minutes and **this key does not**: it has to be one whose tag lets its holder reach the hub's port and nothing else. The page says so
beside the box. Without it whoever joins is on a network that has the hub already. The app joins no tailnet of a link's by itself: any page can open a link, and with a stranger's the phone would stand on the stranger's network. It says so and waits for a touch.

**6. The first credential comes from the hub's own machine.** The hub listens on `hub.sock` beside its database: mode 0600, the peer's uid the hub's own or root's. **It carries one call, `Admin.Invite`**, for any kind.
`sudo -u saarthi-hub saarthi-hub invite client --person ank` prints the link; `invite person ank` gives the first passkey at once. A hub with neither token file starts, with nobody in it but its owner. It is also the way back in for an owner who has lost everything. What it makes is recorded as
invited by `hub:socket`. Whoever is that user or root could write the database as well, so the socket gives away nothing new.

**The two token files** are read until the owner says otherwise, and nothing in 0.31 rests on their going. A machine or a client that never joins goes on with its token.

### A machine's identity

**7. One file, wherever it comes from.** `identity.toml`, mode 0600:

```toml
hub = "http://saarthi-hub:7700"
name = "ghost001"
person = "ank"
node = "sn_…"
client = "sc_…"
tailnet_key = "tskey-…"      # when the hub is reached over a tailnet identity of the node's own
```

- `saarthi join <link>` writes it into the state directory. A node without one runs and waits for it, looking every five seconds, so that no service has to be restarted.
- A machine of the fleet has it from `identityFile`, an agenix secret, and it is **read where it lies and never copied**. When the hub refuses what it holds, the node reads it again, so a changed secret needs no restart either. With both, `identityFile` wins, and the node says so.
- `saarthi invite machine ghost001 --identity` makes an invite, redeems it itself and prints the file, for `agenix edit`. There is no second way to make a credential in it.
- On a machine without a node (`client` alone) the file has no `node`, and the command line reads it in place of `ctl.toml`'s token and address. `ctl.toml` keeps how things look, and `direct`.
- The client is called as its machine is, `client:ghost001`, of the kind `machine`. The policies see the kind, and hold it to less than a phone from the start (10). A client from the token file or added on the page is not of that kind, also on the same machine.

**Two credentials and not one**: the hub takes from a node's what nodes say, and from a client's what a person may do. Each is revoked by itself, and a machine whose socket is to carry nothing keeps its node.

### The machine's socket

**8. The node serves `control.v2` on `<state>/run/control.sock`.** The directory is 0700 and has nothing in it but sockets that a sandbox may not have. Every caller's uid is asked of the kernel and has to be the node's own.

*While the link is up* a call is carried whole, as raw HTTP/2, to the hub's control service with the machine's client credential put in. One that brings a credential, an app's, is carried with that. What only a node may say (ADR-0110's `saarthi-session`) is taken off. The calls go on
the node's second connection, not on the link's, so a client that reads slowly holds up no event.

*While it is down* the node answers by itself (`LocalControl`), for its own sessions.

| Answered | Refused with `Away {hub}` |
|---|---|
| `Hello`, with `hub_away` and why | everything of `Accounts`, `Stats`, `Labels`, `Notifications`, `Admin`; `Nodes.Set`; `Invited`, `Redeem` |
| `Sessions`: `Start` (new, or a fork of one that is here), `Resume` where the records are here, `Send`, `Unqueue`, `Interrupt`, `Kill`, `SetModel`, `SetMode`, `TaskOutput`, `StopTask`, `Get`, `List`, `Events`, `Wait`; `SetAccount` to `local` | another machine; an account of the hub's; labels, drafts, `Delete`, `Ask`; a filter by words, label or launcher |
| `Requests`: `List`, `Resolve` | |
| `Watch`, of this machine; `Nodes.List` and `Health`, of itself | `Terminal`, `Exec`, `Service`, shells: whoever is at this machine has them |

A `Start`'s labels are kept, and given to the hub with the session.

*What it takes*, beside ADR-0103's list, all found by the experiment:
- **A cursor also names the last turn that was over** (`Cursor.turn`, field 4). A turn's end has no record of its own and follows its last one, so by the record alone a `Wait` right after a `Send` has the end of the turn before. The hub's part is built, and what a node says of a turn has one id from its beginning to its end.
- **Requests and their ends are facts of the outbox**, with the decision and who made it (`client:<machine>`), so that they reach the record of a hub that was away. That is built: they are said at every end and not only while it is away, as the word of one may be lost with the link that carried it.
- **A `request_id` means the same at both ends.** A command's id is made from the caller, the call's kind and its `request_id` alone, by the hub and the node alike (`saarthi_proto::asked`); the node remembers it over a restart, and says with its answer which session came of it. That is built. The socket gives the caller as the hub knows it, `client:<name>` of the machine's client, or the two ids are not one.
- The link's state is there to be asked for, and a second reader of the outbox, and the ends of turns kept. That is built (`Outbox::hub`, `heard.rs`): the latest eight turns of a session, and those that the hub had not acknowledged over a restart.

**9. Changing sides.** *Down*: as soon as the link is. A hub that stops is known at once, one that vanishes within 25 s, in which a call meets its own time limit. *Up*: when the node has registered, and the hub has what was waiting at that moment, or 30 s have passed. Either way every
stream and `Wait` ends with `Again`, and any other call that was cut with `Unsure`. A hub that is there and **refuses the machine's credential** counts as away: the machine goes on with its own sessions, and `Hello` says that it was refused.

**10. Who may use it.** The user of the machine, who is then its owner at the hub, **but for admin calls: the socket carries none** (decided by the owner, 2026-12-25). The machine's own client has no such right, by a rule of the hub's own on its kind, which holds beside any policies file and every stored policy (`authz/always.cedar`), as the promise of the socket rests on it: not people, credentials, policies, refusals, everybody's label rules, nor an invite of any kind, a phone's either, as that would have what the machine has not. An admin's work is done on the hub's page behind a passkey, which no agent has. An admin's own client credential, given by `--hub` and its token, is a client's as before, and the hub's own `hub.sock` stays as 6 has it. While the hub is away an app's credential and a session's own socket (ADR-0110) are refused: only the hub knows the one
and holds the policies for the other.

**11. How a client finds its way.** The first of these that is there, and **if that one fails the next is not tried**:
1. `--hub`, or its variable;
2. `SAARTHI_SOCKET`, a session's own. A session whose socket is gone must not become the machine's owner by falling through;
3. the machine's socket, when a node answers on it;
4. the file's `hub`, over this machine's network when it says `direct`, else through `saarthi agent`, as ADR-0085 has it. The agent is then for a machine without a node alone.

`saarthi whoami` says which it was, and as whom.

**12. What a sandboxed session may not reach**: `<state>/run/`, the shell holder's, the wrappers' and the other sessions' sockets, and the identity file. **It is directories that are denied**, and the directories above them that a profile may write in cannot be moved ([[EXP-20261225-n6ffnc]], ADR-0105, 4). This lands with the
socket and does not wait for phase F's register (ADR-0105), with a test from inside a seatbelt session. Under `bubblewrap` they are not there.

**A session on the host can reach the machine's socket**, and with it allow its own held call. Its environment leads it to its own; nothing holds it there. Who wants that held uses a profile with a sandbox.

### What a session runs on while the hub is away

**13. `local` is the machine's own way**: a setup token in the node's `token_file` when there is one, else the `claude` login. The token goes through the node's own proxy, straight to the provider, so the session holds a dummy and a sandboxed profile may have it too. The login is offered to sessions on the
host alone, as Claude Code goes to the API by itself on it.
- The clients say which of the two it is. When the provider refuses the token the session ends with that, and the node says that the token was refused: nothing falls back to the login.
- A session under one of the hub's accounts stops when the hub goes, as its account is only there. **It moves to the token while it runs** (`saarthi set <session> --account local`). **To the login it does not**: it has to be ended and resumed, and the refusal says so.
- A held call of a session at a terminal goes back to its dialog after ten seconds, as now. One of a spawned session stays, for the socket.

### As built

What the text above does not say, or said otherwise (2026-12-26):
- A code that is not good is answered in the same words and after the same time, whatever became of it; ten of them in a minute from one address, and that address waits.
- An invite ends with the credential that made it, and one made on the page also when a passkey of its maker is removed, as that is how a lost one is ended.
- `--replace` is a machine's alone. Until the new credentials are first used the name stands for the old ones, with all that those may.
- A name that was another person's is refused, held now or not. A machine passes from one person to another in no way yet (D7).
- A person may revoke a machine of their own, as they may add it.
- `saarthi join` takes the link from the terminal or its input and not as an argument, where `ps` and the shell's history have it. Until the hub has answered the secrets are in `joining.toml`, so that the same link goes on where it was, also after a crash.
- `ctl.toml` goes before the identity where it names a token file, so that a machine that has both goes on as it did. A `tailnet_key` is in the identity only when `saarthi join` needed it to reach the hub; without one the machine's own network has it. The command line's agent reads the key from the same file.
- With an `identityFile` the one in the state directory is not looked at, also while the first is missing: a secrets manager takes a file away for a moment, and the machine must not be another for that long.
- The socket (8) carries the calls of a list, by name, of v2 and of v1, which `ctl` and `connect` still speak. Whatever is not on it is refused whoever's credential comes with it: all of `Admin`, `Invited` and `Redeem`, and what sets quotas and label rules, which are an admin's alone. So it does not rest on the hub's rule for the machine's client only.
- Its calls go on a connection of their own and not on the one that the sessions' requests to the model take: a client that reads slowly would hold those up.
- Root is refused as any other uid is. A node goes on without its socket when it cannot be made, and says so.
- Only a node that goes by an identity has it. One with `--hub` and a node's token has no client to be: a socket comes with an identity.
- What a caller names (11) is any of `--hub`, `--token-file` and `--direct`, and a token file in `ctl.toml` comes before the machine's socket. So a machine with a configuration goes on as it did, and a token that is not good is never made up for by the machine's. A session's `SAARTHI_SOCKET` comes before the file. Each session has it since D5 (ADR-0110, *As built in the node*).
- *The node by itself* (8) makes no fork, which goes on with what the hub has inherited, and starts nothing without an account named: which is usual here is the hub's to know, and the machine's own login is a person's own quota. It refuses to go on with a session of which it does not know what it is held to, and to take one out of a mode that it is kept in, as that needs a policy's word. It answers no credential, which only the hub can check.
- **No policy is asked without the hub.** The node does what one would have refused the machine's client there; that is what the machine's user can do without saarthi, on the machine's own login. It gives none of what the hub guards: its accounts, and with them the quotas, and other machines.
- A session begun without the hub is `client:<machine>`'s on the record, and not `node:<machine>`'s as the consequences below have it: it was asked for by the machine's client over the machine's socket, as with the hub there. The hub says so only where that client came with that node.
- A call that is not followed is finished where it was begun, also when the side changes meanwhile; it is `Unsure` when its connection breaks. An id with something else asked by it is refused, at the node as at the hub.
- `Hello` does not say that the hub refuses this machine; a call that needs the hub does not either. The node's log does.
- Built with the socket alone is `local` as the machine's login. The node's own `token_file` (13) comes with the sessions' environment.
- **Two nodes on one machine**: each keeps its own state directory and the usual one from its sandboxes, and does not know of another elsewhere. The guide says to deny that by hand.
- A node that has not joined goes on printing what it hears to stdout, as one without a hub did, and keeps it for the hub too.

## Alternatives considered
- **The hub makes the credential and sends it**, as the plan had it: one hash less to send, a secret on the wire and in the hub's hands, and a lost answer spends the invite.
- **A key pair a device**, with a challenge: nothing that leaks could be used again. Every call and the node's link would have to be signed or bound to a session; on a tailnet it buys little. The `Redeem` above could take a public key later.
- **A short code to type** in place of the camera: it can be guessed, so it needs a limit on tries at a call that takes no credential. The link can be copied.
- **One credential for a machine**, from which the hub derives the owner's client: one line less in the file. A node taken over would be the owner by what it is, and could not be held to less.
- **Admin calls over the machine's socket**, as the owner had accepted for the time being: any process of the machine's user, an agent on the host too, could then make itself a credential that outlives it.
- **Telling a session's process from a person's** by its parents or its cgroup: two forks undo the first, `systemd-run --user` the second, and macOS does not even name the process that connected. It would look like a wall.
- **A secret beside the socket**: whoever can open the one can read the other.
- **The command line speaks to the node in a protocol of its own while the hub is away**: two sets of commands, and each client with an offline mode.
- **Sessions moved to `local` by themselves** when the hub goes: a person's own quota spent without being asked.
- **Waiting some seconds before the node answers**, so that a hub's restart is not seen: every call would hang for as long. A restart shows as one line for 3 to 15 seconds, by where the link's waiting is.

## Consequences
- `hub.proto` gains `Invited` and `Redeem`, `admin.proto`'s `InviteRequest` the other kinds, `sessions.proto` the cursor's turn, `node.proto` the session of a repeated start. All are additions.
- A machine has one device on the tailnet, not two, once its command line goes by the node.
- **Whoever is the machine's user is the owner at the hub, but for admin calls**, and now without a file to find. `saarthi invite` and `saarthi admin` are refused at a machine without a credential of one's own, and say where they are done. The threat table is in ADR-0110.
- The state directory's path on macOS leaves 103 bytes for a socket's: `run/control.sock` is checked at start with the rest.
- Sessions begun while the hub was away are the machine's client's there, so a filter by `me` shows them (*As built*).
- An old phone's pairing goes on until the token files go. Then it is paired again.
- Not tried: a hub that vanishes in the middle; a node restarted while the hub is away; thousands of events at the change of sides; the real login of a machine; `saarthi join` of a node whose service manager has given up on it.

**Decided by the owner on 2026-12-25**: the machine's socket carries no admin call (10); a member adds their own machine without an admin (1); a machine's invite is good for ten minutes, longer when it is asked for (1); there is no short code to type, as the link can be copied. The rest is proposed.
