# The hub

The hub should run on a machine that is always on and reachable from your nodes and your
phone over Tailscale: a small cloud VM, a home server, a Raspberry Pi. It needs little:
one process, a SQLite file, a few tens of MB of memory.

## What it needs

- `saarthi-hub` from this repository's flake (`packages.<system>.saarthi-hub`). It builds on
  Linux and macOS; the NixOS module below is for Linux. Without Nix, see
  [Install](../install.md#the-hub-as-a-service).
- A directory on persistent storage for `hub.db`, created on first start.
- For who may connect, **invites**: a link, good once, by which a machine, a phone or a person joins ([below](#the-first-invite)). They need nothing
  prepared. [Token files](#token-files) are the older way, and go on beside them.
- Optionally, a file of **Claude accounts**, kept secret: `<name> <token>` lines of tokens
  from `claude setup-token`, one per Claude account sessions should be able to run under
  (see [Claude accounts](#claude-accounts)).
- Optionally, an [ntfy](https://ntfy.sh) topic URL for notifications. The phone's push
  works without it; see [Notifications](notifications.md).

## Running it

```console
$ saarthi-hub --listen 100.101.102.103:7700 --db /var/lib/saarthi-hub/hub.db
```

That is a whole hub, with the machine's address on your tailnet. Then make [the first invite](#the-first-invite). As services there are [the NixOS module](#on-nixos) and [a unit for systemd](../install.md#the-hub-as-a-service).

| Flag | What it does |
|---|---|
| `--listen` | Where nodes and clients connect. Default `127.0.0.1:7700`, reachable only from the same machine. Use the machine's tailnet address, or `0.0.0.0:7700` with the port closed in every firewall except to the tailnet. |
| `--db` | The SQLite database. Back it up like any other SQLite file; it is the hub's whole record. |
| `--node-tokens`, `--client-tokens` | The token files. Read at start; restart the hub after editing them. Either can be left out: then machines, or clients, join by invites alone. |
| `--owner <name>` | What the hub's first person is called, its admin: you. `owner` until you say it. Another name is written into all that is yours at the next start, your passkeys, sign-ins and stored policies with it, and stays without the flag. It must be nobody's who is or was on the hub. A `--policies` file that names you as before keeps the hub from starting, and it says the line. The NixOS module's `owner`. |
| `--address` | Where nodes and clients reach this hub, as its invites say it. Without it that is the hub's name on its own tailnet, or `--listen` when that is an address that others reach. **With `--listen 0.0.0.0:7700` or `127.0.0.1:7700` say it**, `http://hub:7700`, or no invite can be made. |
| `--invite-authkey-file` | A file with a tailnet's auth key, which an invite carries when you ask for that, for whoever is on no network that has the hub. It outlives the invite: give a key whose tag reaches the hub's port and nothing else. |
| `--accounts` | The accounts file; `--claude-tokens` until 0.29, which still works. Read at start, like the others. Without it, or when it does not parse (the log says why), sessions run under each node's own login. |
| `--model-servers` | A file that names [servers of your own](#a-model-of-your-own), each with its address and models, for accounts that sessions of Pi run under. No key is in it. The NixOS module's `modelServers`. |
| `--secrets-key-file` | A 32-byte key (`openssl rand -hex 32`, kept as an agenix secret) that the tokens of accounts added on the admin page are encrypted under. Without it the page adds none. Losing it loses those tokens, not the file's. |
| `--usage-probe-node` | A node that runs a throwaway Haiku turn under each account about every `--usage-probe-minutes` (default 30), so every account's usage stays fresh. It must allow headless sessions. |
| `--policies` | A file of [policies of your own](#policies-of-your-own) in place of the built-in ones. |
| `--admin-listen`, `--admin-origin`, `--admin-cert`, `--admin-key` | [The admin page](#the-admin-page), where you invite others and see who does what. |
| `--ntfy` | An ntfy topic URL to publish notifications to, besides the phones' own push. |
| `--no-notify <kind>` | Turn one kind of [notification](notifications.md#choosing-what-you-get) off. Repeat for several. |
| `--retain-days <n>` | Once an hour, drop the conversations of sessions that ended more than *n* days ago, keeping each one's title, first prompt and totals so History still lists it (ADR-0065). Without it, the hub keeps everything. The NixOS module's `retainDays`. |

## The first invite

A new hub knows nobody. Its first credentials are made on its own machine, as the user it runs as or as root,
while it runs:

```console
$ sudo -u saarthi-hub saarthi-hub invite machine laptop      # a machine where Claude Code runs: its node, and your client there
saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=machine&code=si_…
good once, for 10 minutes
$ sudo -u saarthi-hub saarthi-hub invite client --name phone # a phone, or a laptop without a node
$ sudo -u saarthi-hub saarthi-hub invite person              # you, on the admin page if there is one: a passkey, good for a day
```

`--db` says which hub, when its database is not `/var/lib/saarthi-hub/hub.db`. [A node](node.md#1-joining-the-hub) and [the app](app.md#connect) say what to do with the link. It is also the way back in when you have lost all of yours. `--for 1h` makes a link good for longer, a day at most. The hub listens for this on `hub.sock` beside its database,
which its own user and root can open, and takes nothing else there.

**Whoever joins makes their own secret**, and the hub is told only its hash. A link is good once. If the answer is lost on the way,
joining again from the same device goes on where it was; anybody else is told that the invite was used, or is over. An invite
nobody took ends with whoever made it: when their credential is revoked, or a passkey of theirs is removed.

**On the [admin page](#the-admin-page)**, *clients* has *invite a phone or a laptop*: the code stands there at once, for yourself and for ten minutes, to be scanned with the
phone's camera (the app has to be 0.31 or newer) or pasted into `saarthi join`. Beside it you change for whom it is, its name and how long it is good; each change makes a new
code and ends the one before. Somebody who took it is shown there, with a button to revoke them. **Closed, the code is withdrawn** if nobody took it; *leave it open* keeps it
for as long as it is good, and the list under the button shows it. *machines* has the same for a machine, whose name you say first. A member invites to
themselves. When you revoke somebody, the page says what they had invited and asks whether that goes too.

## Token files

Before 0.31 this was the only way in, and it goes on: two files, kept secret, and either can be left out.

- **node tokens**, one line per machine: `<node name> <token>`, or for a node an app
  embeds, `<node name> <token> app=<the app's client name>` (see
  [Embedding a node](../building/embedded-node.md#the-apps-node));
- **client tokens**, one line per client (the phone, `saarthi ctl`): `<client name> <token>`.

```console
$ saarthi-hub … --node-tokens /run/secrets/saarthi-node-tokens --client-tokens /run/secrets/saarthi-client-tokens
```

The hub knows a peer by its token, not its name; the name is what logs and the app show.
Use long random tokens (`openssl rand -hex 24`), and give every node and client its
own, so one can be revoked by deleting its line and restarting the hub. What is in the files is all yours, an admin's.

## Reading the record again

A release that reads Claude Code's lines better says so in its notes. What the hub has already stored is
then as the earlier one read it, until you have it read again, with the hub stopped, as the user it runs
as:

```console
# systemctl stop saarthi-hub
$ saarthi-hub reindex hub.db              # one session alone: --session s_…
12 sessions read again, 340 events say something else now
```

A release that reads the prompts you typed while Claude worked, and the agents within a session, is one
such. The earlier ones showed those prompts nowhere and took an agent's report for a prompt of yours, though
the hub has the lines of both. Read again, each is in the conversation as what it is, your prompts are found
by a search, and a session's agents are listed with what became of them.

It works from the lines the hub keeps, so what `--retain-days` dropped stays as it was, and so do the
statistics of it. It can be stopped and run again. The app and `saarthi tui` load a session that changed
anew when you next open it; nothing is to be done on the machines.

What the hub could not store at all it sets aside, and says so in its log and in the conversation:
`saarthi-hub set-aside hub.db` lists it, and with `--again`, the hub stopped, tries to store it once more, as after an
upgrade that can.

## The connection

The hub speaks plain gRPC with no TLS. Tailscale encrypts the traffic between machines;
do not expose the port to the internet.

## On several tailnets

The hub can also join tailnets itself, with a machine of its own on each, so nodes on a
tailnet the hub's host is not on can still reach it (ADR-0048). Make a **pre-approved**
auth key in each tailnet's admin console (*Settings → Keys*; reusable or not, but not
ephemeral) and give it to the hub once:

```console
$ saarthi-hub … --tailnet home=/run/secrets/home-tailnet-key --tailnet work=/run/secrets/work-tailnet-key
```

| Flag | What it does |
|---|---|
| `--tailnet <name>[=<key file>]` | Join the tailnet you call `<name>` and serve there too. Repeat for each tailnet. The key is needed for the first join; after that, `<name>` alone is enough, until the tailnet logs the hub out (a key expiry, a machine removed), when the key is needed again. A tailnet that cannot be joined is left out, with an error in the log, and the hub runs on. |
| `--tailnet-hostname` | The hub's machine name on every tailnet. Default `saarthi-hub`, so nodes there use `--hub http://saarthi-hub:7700`. |
| `--tailnet-port` | The port it serves on each tailnet. Default 7700. |
| `--tailnet-state` | Where each identity keeps its state, a directory per name. Default `tailnet/` beside the database. Back it up with the database: losing it costs a new key and a new machine on the tailnet. |

`--listen` keeps serving the host's own network beside them. The log says `on the tailnet` once each has joined,
and `node linked over a tailnet` with who the tailnet says the caller is; `saarthi ctl
nodes` shows it too. It is recorded, not checked: the node token is still what admits a
node.

## Claude accounts

Sessions started from the app or `saarthi ctl` can run under a Claude account other than
the node's own login: under a named token the hub holds (ADR-0039). Make one per account
with `claude setup-token`, in a terminal logged in to that account; it lasts a year and
never needs refreshing, so any number of sessions on any number of nodes can share it.
**Paste them on the [admin page](#people-and-tokens)**, each for the person whose it is, which wants a `--secrets-key-file` and no restart. Or put them in a file, one per line, which are yours:

```text
# <name> <token>
work      sk-ant-oat01-...
personal  sk-ant-oat01-...
```

and give it to the hub with `--accounts`. The names are what the app and `ctl` show;
the tokens never leave the hub (ADR-0051). A session under one holds a dummy, and its node
sends its Claude API requests to the hub over the node's own connection; the hub adds the
token and passes them on to Anthropic. So cutting a machine off is revoking it on the page, or deleting its line in the
node tokens file and restarting the hub: no account needs a new token. The flip side is
that every turn under a hub token goes through the hub: a restart costs a retried request,
and an outage of more than about two minutes ends the turns running then (they can be
resumed). Sessions under the node's own login are not affected. Adding, replacing or
removing a token of the file's is an edit and a restart. Then:

- each node gets a **default account**, set from its health screen in the app or with
  `saarthi ctl default-account <node> <name>`; sessions started on it run under that token
  unless another account, or the node's own login, is picked on *New session*, and so do
  sessions started at the machine's terminal through `saarthi run` (see
  [The wrapper](node.md#5-the-wrapper));
- the hub dates each token from when it first read it and **reminds you a month before**
  it expires, a year later; set another date from *Claude accounts* in the app's menu or
  with `saarthi ctl account-expiry`. A new token under the same name starts a new year;
- each account's **5-hour and 7-day usage** shows under *Claude accounts*, from the last
  session that ran under its token, and the hub sends the
  [rate-limit alerts](notifications.md#rate-limit-alerts) per account. Anthropic's usage
  endpoint does not accept these tokens, so the figures come from the sessions themselves;
  with `--usage-probe-node <node>` (`usageProbeNode` in the NixOS module), that node runs
  one throwaway Haiku turn under each token about every half hour, at a slightly random
  time, skipping an account a session reported on lately. A probe costs a small turn
  (about $0.0015 at list price); it is never listed and leaves nothing behind. Without
  probes, an account no session has used lately shows older figures, with their age.

Interactive sessions you start in a terminal are never touched: they use whatever login
that machine has.

### A model of your own

A server of yours that speaks OpenAI's completions, as vLLM does, can be a provider of accounts for sessions of [Pi](node.md#pi) (ADR-0108). They then have your model on every machine and in a sandbox, and its key stays with the hub. <!-- crates/hub/tests/own_model.rs, with the real Pi and a stand-in for the server; EXP-20261228-058fy4 -->

1. Name the server in a file for `--model-servers`, as the machine with the hub reaches it. This is the one place where it can be said, as an account's key is sent there:

   ```toml
   [qwen]
   address = "http://127.0.0.1:8767/v1"
   [qwen.models.qwen4-35b-a3b]     # what the server calls it
   context = 1048576               # tokens that it reads
   output = 32768                  # and writes in one answer
   efforts = { off = "none", low = "low", high = "high" }  # Pi's levels, as the server says them
   # images = true                 # it takes pictures
   ```

   `https`, or `http` to this machine or over a tailnet: elsewhere the key could be read on the way. A model that you add to the server you add here, and restart the hub. With a mistake in the file the accounts at its servers are left out, and the log says why.
2. Add an account on the [admin page](#people-and-tokens), *at* that server, with the key that it asks for. Or a line in the accounts file: `mine qwen <key>`. For a server that wants none, give any word.
3. Pick it for a session (`saarthi start laptop ~/workspace/app "…" --harness pi --account mine`), or make it what sessions of Pi run under on a machine: `saarthi node laptop --account mine --agent pi`.

What to know:

- **Only a model that is in the file is asked for**, and only by the one call that Pi makes. The server's word about the key is not passed on, and a key that it would show is covered.
- **It goes through the hub**, also when the model is on the session's own machine. With the hub away its sessions wait; on the host `--own-login` with your own `~/.pi` is the way then.
- The machine has to be of 0.32. A program that a session runs can reach the model through it, as it can Claude under a hub account, and never sees the key.
- It has no windows and no price: statistics have its tokens, and a [quota](#quotas) on it is in tokens. Of an answer that you interrupt the server never says what it used, so the quota counts the whole request by its length, which is more than it was where the server had most of it in its cache.
- **Pictures go in the request itself**, for a model with `images`. A request that names an address for the server to fetch is refused, as it may reach what the session does not.
- A running session can move to another account at the same server, and to one elsewhere only by being resumed under it.
- Keys of Anthropic's, OpenAI's and Google's are not offered: nobody has tried one with saarthi yet.

### Sharing an account

Another person on the hub can run their sessions under an account of yours, whether you are an admin or not. On the hub's page, *accounts*, open the account and take *share it*: with whom, and how
much of it, "at most 20% of its 7 days" unless you say something else, or all of it. Under *shared with* each person is a line then, with a bar that is full at their limit; *change* has their limit and *share no more*.
An admin can do the same, and a client of your own:

```console
$ saarthi ctl set-quota work --person ana --percent 20       # first how much, if it is not to be all
$ saarthi ctl share work ana
work is shared with ana
$ saarthi ctl share work ana --end                          # her limit on it goes too
```

- **They spend it** on their machines, and so do their apps and agents. They change nothing of it and share it no further.
- **They see** that it is there and whose, its kind, its usual model, until when its token is good, how full its windows are, and the quotas that could refuse them something, each with how much of it was
  theirs. Of what others do under it they see nothing but that the rest is used. They hear of it when a window is used up, or a quota of theirs is nearly or wholly.
- **In the app and the terminal** the account has your name beside it, *yours* with a bar that is full at their limit, and under it how much of the account is used in all and how much of that by others. In your own app a line for each person says how much they have.
- **They are told** by a notification that you share it with them, and how much of it is theirs. When it ends they are told only while a session of theirs is under it, as that one stops at its next request.
- **To end it holds from their next request**, on whatever machine, and their limit on the account is removed with it, wherever you end it. What Claude is just writing is finished. Then the turn ends with *ana may not use the account work any more*, and the session
  can go on under another account: the app offers one under the refused turn and sends the prompt again with it, the terminal by `ctrl-r`. The same happens when you offboard them, and to everybody when the account is revoked.
- Who shares learns whether there is a person of that name on the hub. The page shows the names to admins alone; anybody else writes one.
- How much somebody has used is counted while the account has a quota, any one. Without one their line says only that they may use all of it.

### Quotas

A quota gives a person, a project, any other label, a client, or the sessions without a label so much of an account and no more.
An admin sets it, or whose account it is:

```console
$ saarthi ctl set-quota work --project demo --percent 30              # of the account's own week
$ saarthi ctl set-quota work --client reports --tokens 2m --per month
$ saarthi ctl set-quota work --person ana --percent 20             # all that is for her: her clients', apps' and agents'
$ saarthi ctl set-quota work --without project --percent 10 --per five-hours --only-warn
$ saarthi ctl quotas
q_5aaa627b47f0  work  project=demo  used 12% of the week, may use 30%  until 2027-01-04 05:30
$ saarthi ctl set-quota work --project demo --percent 40 --id q_5aaa627b47f0    # change it
$ saarthi ctl remove-quota q_5aaa627b47f0
```

On the hub's page an account's row, opened, has its quotas: *set a quota*, *change* and *remove* are an admin's, and those of whose account it is. Over them stands which projects the
account's week went to. What was used elsewhere, or by requests of no session that the hub knows, is said as such, and an account without a quota has none of this,
as nothing is counted there. Somebody who sees the account and sets no quotas on it reads the names of their own sessions' projects, and one sum for the rest.

- **Percent** is of the account's own 5-hour or 7-day window. The hub reads in each answer how much of it is used, and gives each rise
  to the sessions that worked meanwhile, by what their answers would cost. Anthropic says whole percents, so this comes late by
  up to one, and a quota under 5 is held only roughly. What the same account is used for elsewhere at that moment is
  charged to yours.
- **Tokens** are those that did not come from the cache: what was sent anew, what was written to the cache, and the answer.
  They are counted a day, a week from Monday, or a month, in your time zone (`--zone` names another).
- At four fifths you get a notification, and another when it is used up. Then the next request is refused, and the session's turn
  ends with the words *the project demo has used its 30% of the account work for this week*. What Claude is just writing is
  finished first. New sessions, resumes, forks and moves to that account are refused too. Raise it or remove it and
  send the prompt again; nothing goes on by itself. With `--only-warn` you are only told.
- **Near the end, sessions take turns**, so that many at once do not get past it. One that waits for its turn says so in its
  conversation after five seconds, and goes on by itself. At a terminal, under
  `saarthi run`, the window's title says it. Claude itself shows only that it is still working. After nine and a half
  minutes the request is refused, and you send the prompt again.
- In the app and the terminal UI a session shows its quota from four fifths on. After a refusal it has the ways on under it (Ctrl-R in the
  terminal UI): **raise it and send the prompt again**, in one touch and once; send it again as things are; or go on under another of the
  hub's accounts. When raising fails nothing is sent. Raising is offered only to those who may.
  The form of a new session in the app says what is left for it under the account.
- A session counts for the labels that it has now, for each quota that is of them. **Nobody gets out of a quota by a label of their own**: when a member labels a session otherwise than you or a rule of yours did, by hand, by an app
  or by a [rule of their own](../using/statistics.md#rules), it counts for both, and is refused when either is used up. So the sums of the projects can be more than the account's. An admin's label moves it, and so does
  a member's on an account that is theirs, as they set the quotas there. [An agent](#what-an-agent-may-that-starts-others) changes no such label at all. **This holds for labels, and not for where somebody works**: a machine of their own says in which folder and which repository a session is, and can say another. To hold somebody to a limit whatever they do, give the *person* a quota. What a deleted session used stays used.
- The hub reads the answers only of accounts that have a quota, and keeps their numbers, never their text. The first quota of an
  account counts from what the transcripts have told of the last 32 days. When there are answers that the hub cannot read,
  they go through, and `saarthi ctl quotas` says how many they are.

It holds back what goes through the hub's accounts and nothing else: not a session on a machine's own login, and not
the same account used elsewhere.

## On NixOS

The flake exports a NixOS module. This is a hub for you and for others, on the tailnet that its machine is on, with the files from your secrets manager
(agenix, sops-nix):

```nix
{ inputs, ... }:
{
  imports = [ inputs.saarthi.nixosModules.saarthi-hub ];
  services.saarthi-hub = {
    enable = true;
    address = "http://hub:7700";                             # what the invites say: `listen` is 0.0.0.0:7700
    owner = "maya";                                          # you, as the others see you
    secretsKeyFile = "/run/agenix/saarthiHubSecretsKey";     # for accounts added on the admin page
    admin = {                                                # the admin page
      listen = "0.0.0.0:7701";
      origin = "https://hub.example.ts.net:7701";
      certFile = "/var/lib/saarthi-hub/admin.crt";
      keyFile = "/var/lib/saarthi-hub/admin.key";
    };
    # Each of these is optional:
    # accountsFile = "/run/agenix/saarthiAccounts";
    # nodeTokensFile = "/run/agenix/saarthiNodeTokens"; clientTokensFile = "/run/agenix/saarthiClientTokens";
    # tailnets.home.authKeyFile = "/run/agenix/saarthiHubHomeTailnetKey";
    # policiesFile = ./policies.cedar;
    # usageProbeNode = "server";
    # ntfy = "http://127.0.0.1:2586/saarthi";
  };
  # The hub and its admin page, on the tailnet only.
  networking.firewall.interfaces.tailscale0.allowedTCPPorts = [ 7700 7701 ];
}
```

with `inputs.saarthi.url = "github:leoank/saarthi";` in your flake. It creates the
`saarthi-hub` user, keeps the database in `/var/lib/saarthi-hub` (`dataDir`), and runs a
hardened systemd service, and puts `saarthi-hub` on the machine's `PATH` for the first invite. The ports stay closed in the firewall unless you open them, as here, or set
`openFirewall`, which opens the hub's to every network. Each entry of `tailnets` is a `--tailnet`, with its state under
`dataDir`. Every option is in
[`nix/hub-module.nix`](https://github.com/leoank/saarthi/blob/main/nix/hub-module.nix).

## Who may do what

Every call a client makes is checked by the hub against
[Cedar](https://www.cedarpolicy.com) policies (ADR-0081): who is asking, what they ask
(`Prompt`, `Kill`, `Spawn`, `ViewSession`, …), on what (a session, a node, a Claude
account) and how (a spawn's launch profile and account). A call that does two things is asked for both: words that come with
an interrupt or a resume, or a waiting prompt that is sent now, take `Prompt` too; the first of a new session comes with its `Spawn`. **A command that is sent as a prompt takes the right to what it switches**: `/model` and `/effort` of Claude
Code's, `/model` and `/thinking` of Pi's take `SetModel`; `/plan` and `/config permissionMode=…`, which under `saarthi run` is the mode of that person's every later session, take
`SetPermissionMode`. A new session or a fork does not begin with one: its start names the model and the mode. 
**What acts as the person is taken from them alone whose session it is** (`ActAsPerson`, ADR-0120), as they are done as that person, at once and past the session's mode and rules: under `saarthi run` a prompt that begins with `!`, which
runs what follows in the shell, or that is a command of Claude Code's own which does more than work on this conversation: `/logout` signs out, `/export` writes a file, `/plugin` installs, and so on. In a session without a terminal those are `/config`, `/settings`, `/autocompact`, `/output-style`, `/auto-mode-setup`, `/heapdump`, `/insights`, `/team-onboarding`, `/list-agents`, `/peers` and `/reload-plugins`; the others do nothing there. `/compact`, `/context`, `/review` and the like need `Prompt` alone, as do your own commands and skills. **Give none of yours one of those eleven names**: it would be refused to others and as the first prompt of a session, as Claude Code's own is. An admin may not send one to somebody else's session, nor an app or an agent to one that it started, whatever
else they may prompt. A policy can give it to somebody by that name; if your hub has a `--policies` file of its own, take over what the default says of `ActAsPerson`, or its admins keep it and its members lack it. What stood in the queue goes when its turn comes, also if whoever sent it
lost the right since. On a machine that you share, a session that somebody else starts is theirs and runs as you: `/config` from them writes your settings, unless it runs in a sandbox. A session that goes on by itself in a mode of its own, as `bypassPermissions`, takes the `Spawn` that a start in that mode there does, for a fork and for a resume. A list or the live updates show
only what the asker may read.

The hub starts knowing one person, you, as its admin, called `owner` unless you start it with `--owner`: every client in the
client-token file is a device of yours, and every node and Claude account is yours, so
every client may do everything, as before. Other people are onboarded from the admin page
(below), each in a role: `admin` (everything), `member` (their own sessions, nodes, Claude
accounts, devices and apps, and [accounts shared with them](#sharing-an-account)) or `monitor` (reading
everything, changing nothing). A client acts as its person. An [app](../building/apps.md#adding-an-app) is asked for itself, by its grant, and then for
its owner: it may what both may. Somebody who was offboarded may nothing, and neither what acts for them. A call the
policies refuse fails with `PERMISSION_DENIED`, *not allowed: Kill on this session*, and
the hub logs and records who was refused what. `saarthi ctl refusals` lists the latest:

```console
$ saarthi ctl refusals
2026-11-28 20:28:14  Saarthi::Client::"phone"  Kill on Saarthi::Session::"<node id>/<session id>"
```

The hub keeps the latest 10 000; reading them is the action `ViewAudit`, an admin's. A
list that leaves out what you may not read is not a refusal and is not recorded.

Nodes are asked too: a node gets the name of an account, and its sessions reach the Claude API,
only under the accounts the policies give it (by default its owner's, which is every
account), and it fetches the hub's copy of a transcript only for its own sessions.

### What a member sees of the others

Nothing. A member has their own machines, sessions, accounts and devices, and for all else the hub answers as if it were not there: a list leaves it out and no count, page or mark tells that something was left out, a name or an id of
another's is *not found* as one that nobody has, and no notification is of another's session, account or machine. A test makes every call as a member beside an owner at work, and holds the hub to it (`crates/hub/tests/member.rs`).

Of [an account that is shared with them](#sharing-an-account) they see what it says there, and no more. What they do learn, as it cannot be otherwise:

- **a name that is taken**: machines and clients have one name each on the whole hub (an app's is its owner's alone), so *there is a client called phone already* tells that somebody has it, and not who;
- **who did something to what is theirs**: the client that answered their session's request or began one there; that an admin invited or revoked, and who labelled a session of theirs, by the person and not the device;
- **the labels that a rule of the hub's gives their sessions**, and that a rule did, but not which: of [the rules](../using/statistics.md#rules) they see their own.

A member may add and revoke devices and machines of their own. The tailnet's key goes into an invite by an admin alone. A push of theirs goes to no address on the hub's own machine. What their machine says counts for them alone: a session
that it says runs under another's account is not counted there.

### What an agent may that starts others

A session that another started stands below it. To the hub the agent in a session is a caller of its own, held to itself and to what stands below it:

| | To itself | To those below it |
|---|---|---|
| read, label | yes | yes |
| interrupt, end | no | yes |
| prompt | no | yes, but one in `plan` only those in `plan` |
| go on with one that ended, fork | fork | as a prompt, under the account it has |
| **answer a request**, change the mode, the model or the account, delete | **no** | **no** |

It starts another **as it is itself**: on its machine, in its profile, its mode, under its account, with its bounds, to which it may add a prompt and tools that are forbidden; and from a [sandbox](sandboxes.md) in its own directory or below it. At most
8 below the same first session live at once, and they stand 3 deep. A request of any of them is yours to answer. What it starts is counted by the
[quotas](#quotas) for whoever launched the first, and has its labels that a quota goes by. Those it changes on nothing, neither on itself. Whatever its person may not, and its app if it is of one, it may not either.

An agent calls so by [the session's own socket](../using/verbs.md#in-a-session), where `saarthi` goes by itself. On the host nothing holds it there: it can go by [the machine's](node.md#the-machines-own-socket),
and is then the machine's client, with all that that may. In a [sandbox](sandboxes.md) it cannot. In a policy it is `Saarthi::Session::"<node id>/<session id>"`, and `resource in principal` is itself and all below it.

### Policies of your own

The policies come from two places, and both apply at once, without a restart:

- **The bootstrap file**, `--policies <file>` (`policiesFile` in the NixOS module), in place
  of the built-in defaults. The hub reads it again when it changes; a version that does not
  fit the schema is refused, logged, and the one in force stays. Start from the defaults
  (`saarthi ctl policies --full` prints them) when you write one, or you may lock yourself
  out.
- **Stored policies**, added from a client by id and kept in the hub's database:

```console
$ cat keep.cedar
// No one kills or deletes a session labelled keep=true.
@id("keep")
forbid (principal, action in [Saarthi::Action::"Kill", Saarthi::Action::"DeleteSession"], resource is Saarthi::Session)
when { resource.hasTag("keep") && resource.getTag("keep") == "true" };
$ saarthi ctl set-policy keep keep.cedar
bootstrap  built in
keep  set 2026-11-27 by phone
$ saarthi ctl delete-policy keep
```

Every change is checked against the schema
([`saarthi.cedarschema`](https://github.com/leoank/saarthi/blob/main/crates/hub/src/authz/saarthi.cedarschema))
together with the rest before it is taken, so a policy naming an attribute that does not
exist is refused with the reason. A `forbid` wins over every `permit`, the admin's too.
Managing policies is itself the action `ManagePolicies`, an admin's.

**Three rules are the hub's own** and hold beside whatever your file and the stored policies say. The client of a machine that
joined by an invite does no admin work (people, credentials, policies, refusals, quotas, everybody's label rules) and
invites nobody. Any program of that machine's user can use it, an agent too, and could otherwise make itself a
credential that outlives it. It is refused as `a-machines-client`, which the page shows under the bootstrap set. Two more, `the-offboarded` and
`the-revoked-app`, keep everything from what runs on for somebody who is gone. **A
client from the token file, or added on the page, is none of these**, also when it is on the same machine: it may what your policies
give it, as before.

### An app's requests

By default a held permission request or question from an app's session reaches your
phone like any other, and you or the app may answer it. Two actions change that, per
app, matched by who launched the session:

- `Resolve` on a session: who may answer its requests.
- `Notify` on a session: who hears of its requests, finished turns and end, on a client's
  notifications stream and push endpoints. The ntfy topic is for you, as
  `Saarthi::Person::"owner"`.

For an app `ci` that should not ring your phone:

```cedar
@id("ci-quiet")
forbid (principal == Saarthi::Client::"phone", action == Saarthi::Action::"Notify", resource is Saarthi::Session)
when { resource has app && resource.app == Saarthi::App::"ci.3f9c21ab" };
```

and for a client `ci`, an app from before 0.31, `when { resource.launched_by == "client:ci" }`. A rule that forbids *everybody* binds the app too, as
its owner is asked with it: what is kept from you is kept from what acts for you. So for an app that alone answers its requests, name the clients
that shall not, as here, with the action `Resolve`.

The sessions stay in your lists either way. Labels work the same way, with
`resource.hasTag("job") && …` in place of `launched_by`.

## The admin page

The hub can serve a web page for its admin on a listener of its own, signed in to with a
passkey (ADR-0082). It shows who uses the hub and the calls the policies refused, and manages people,
tokens, Claude accounts and policies.
To have other people on the hub you want it.

```console
$ saarthi-hub ... \
    --admin-listen 0.0.0.0:7701 \
    --admin-origin https://hub.example.org:7701 \
    --admin-cert /var/lib/saarthi-hub/admin.crt --admin-key /var/lib/saarthi-hub/admin.key
```

- `--admin-origin` is the address you open in the browser. Passkeys are tied to its name,
  so keep it: a passkey registered under one name does not sign in under another.
- Browsers make passkeys only on HTTPS with a certificate they trust, so the page needs a
  certificate for that name (PEM files; the hub reads them again every hour, so a renewal
  needs no restart). One from the tailnet (`tailscale cert` for the machine's tailnet
  name, with HTTPS turned on for the tailnet) or from your own CA that your devices trust
  both work. A certificate from a public CA, the tailnet's included, puts its name in the
  public Certificate Transparency logs.
- To try it on one machine, `--admin-origin http://localhost:7701` needs no certificate:
  browsers treat `localhost` as secure.

In the NixOS module these are `admin.listen`, `admin.origin`, `admin.certFile` and
`admin.keyFile` (and `admin.openFirewall`, though opening the port on the tailnet's
interface alone is better); the module refuses a listener without an origin, a certificate
without its key, and an HTTPS origin without a certificate. To use the tailnet's
certificate, have `tailscale cert` write it where the hub can read it, as a small service
of your own that runs before the hub and daily after:

```nix
systemd.services.saarthi-hub-cert = {
  before = [ "saarthi-hub.service" ];
  wantedBy = [ "saarthi-hub.service" ];
  after = [ "tailscaled.service" ];
  startAt = "daily";
  serviceConfig.Type = "oneshot";
  script = ''
    d=/var/lib/saarthi-hub
    ${pkgs.tailscale}/bin/tailscale cert --cert-file $d/admin.crt --key-file $d/admin.key hub.example.ts.net
    chown saarthi-hub:saarthi-hub $d/admin.crt $d/admin.key
    chmod 600 $d/admin.key
  '';
};
```

The hub reads the files again every hour, so a renewed certificate needs no restart.

Your first passkey comes from a one-time link, made on the hub's machine by `saarthi-hub invite person`, or by a client of yours that is no machine's:

```console
$ saarthi ctl admin enrol owner
https://hub.example.org:7701/enrol#se_…
(one use, until 2026-11-30 14:05)
```

Open it in the browser that should hold the passkey and choose *Register a passkey*; your
browser keeps it on the device or in your password manager, and you are signed in. After
that, *Sign in with a passkey* on the page needs no name. A sign-in lasts 12 hours. The
link works once and for 24 hours; make another for each further device. Making one is the
action `ManagePeople`, an admin's, and the page's own calls are checked against the
policies as you (`Saarthi::Person::"owner"`), as any client's are.

The page has a part for each side of the hub, chosen from the list at the side (on
a phone from the line at the foot, which says where you are), and shows only those you may see. Each has its own address (`#/nodes`, `#/people`, …), so
a bookmark or the back button returns to it.

- **overview**: machines up, open streams, people and the day's refusals at a glance, whether the
  secrets key is missing, each machine's state, the busiest clients of the week and the latest
  refusals.
- **projects**: what the sessions were for, by their label [`project`](../using/statistics.md#labels): thirty days of each on one scale, what goes on now, when the last was, and what a week was worth. Below are the sessions of
  no project, by the folder or repository that they began in, each with *make a rule*, and all the [rules](../using/statistics.md#rules). A rule's form says how many sessions it would file, and how many lose a project, before
  you set it. A project has a page of its own: who worked on it, under which account and where, its quotas and rules, and its sessions, to filter and to move several of them to another project at once. On a phone the title of a
  session that runs opens it in the app; elsewhere it copies the line that shows it in a terminal. A member has their own sessions and rules there, and the rules that an admin set for them, which they cannot change.
- **people**: each person with their role, last sign-in, and what their sessions did in the last seven days:
  how long the agents worked and what that is worth at list prices. Open a row for more of it, for their
  passkeys and what they hold, how often the policies refused them, and to offboard them.
- **clients** and **machines** (the hub's nodes): one row per name. A client's says what it did last (such as
  *list watched* or *prompt sent*, with the call's name on hover, and when), its calls per hour over the last week as a line, each
  hour with its count on hover, and the calls open now (mostly streams: a phone watching). Open its row to
  say what it is, a phone, a terminal, a web page or an app, which the hub cannot tell. A machine's
  has its badge, its version, and its processor, memory and disk over the last hour. Open a row for the
  rest: whose it is, where the last call came from (the machine and its tailnet when it came over one of
  the hub's tailnets, otherwise the IP address), the sessions it launched, and its token, to rotate or
  revoke. Each list filters by name or person and can show the revoked tokens too.
- **accounts** (Claude's): how full each one's five hours and seven days are, what is left of them, and when
  the five hours will be full if it goes on like this. Below are the policies and what they refused:
  **policies** and **refusals**.

An opened row says what was used in the last 7 and 30 days: sessions, turns, how long the agents worked,
tokens written, read and read from the cache, and their worth at list prices, day by day and by model,
person, machine, account or project. It is the sum of the [statistics](../using/statistics.md#statistics),
in days of 24 hours that end now. The worth is an estimate at list prices of 25 December 2026, and no
bill: a model that came out since counts as the newest of its family, and one of no family we know as nothing. A machine has its last day
too: processor, memory, disk or battery, and how many `claude` ran.

Everybody sees the numbers of the sessions they may see: a member their own, their accounts and their
machines, an admin and a monitor all.

At the foot of the list you are, with *sign out* and **settings**: the four themes, *dusk*, *soot*, *lac*
and *day*, or the system's choice between dusk and day; whether the Hindi words show, and in the list at
every page or at the open one alone; and the passkeys that sign you in. How the page looks is kept in the
browser.

Everything with a name has a badge: a square with three strokes and an object that says what it is. An
animal is a machine, a figure a person, a coin an account, and a client one of the things that carry word:
a boat, a cart, a drum, a letter. Which object, which strokes and which colour come from the name. They are
kept in the browser too, so a machine's can differ from the phone's when the two first saw your machines in
another order.

The overview, the clients, machines and people, and the refusals update every half minute.

The hub writes the calls down every minute, so they outlast a restart, and keeps the hourly
counts for 30 days. Seeing this is the action `ViewAudit`, as the refusals are.

### People and tokens

An admin manages people and secrets on the page too, with no restart. Adding something
opens a form over the page; a new token or link is shown once in a box with a *Copy*
button. What cannot be undone (revoking, offboarding, removing a passkey, deleting a policy) is in the
opened row and asks there first.

- **Invite a person** by name and role ([the whole way](person.md)): the page shows a one-time link that registers
  their first passkey; *New link* makes another, for a further device. **Offboard** one, and
  every token they hold is revoked (what it has open, a phone's watch or a node's link,
  closes at once, and no push goes to it any more), their passkeys, sign-ins and unused links go, and their Claude accounts
  stop. Their sessions stay in history under them, and what ran on their machines is over there, as the hub hears of it no more. You cannot offboard the owner, or
  yourself.
- **Invite** a phone, a laptop or a machine: [above](#the-first-invite). A machine that joined so has *invite it anew* in its row, and what gets it in: its node, and `saarthi` there.
- **Make a token**, at the foot of *clients* and *machines*, for a program or a node that takes one, of a person's, by name, and for a client what it is: the page shows it once, as
  `sc_…` or `sn_…`, and the hub keeps only its SHA-256. Give a client's to `ctl`
  (`token_file` in `ctl.toml`) or the app; a node's to `saarthi-node serve --token-file`. A
  node's token may name an app it is embedded in. **Rotate** one for a new token under the
  same name; **revoke** one to stop it now. Its pushes stop with it too, also as it is rotated: a phone asks for them again when its app is next opened. A member may add, rotate and revoke the tokens of
  their own clients; nodes are an admin's (`ManageTokens`).
- **Claude accounts**: paste a `claude setup-token` token under a name, for a person; it is
  encrypted under `--secrets-key-file` and never shown again. What is plainly another
  provider's key (OpenAI's, Google's, OpenRouter's, Groq's or xAI's) is refused: accounts are
  Claude's, or at a [server of your own](#a-model-of-your-own), whose key you paste. Revoking one stops relaying
  under it.

The token files' lines are listed as *from the file*. Revoking one from the page holds while
the line stays in the file; only editing the file (and restarting) replaces it, with a new
token. The same goes for the accounts file's: a revocation holds until the file has
another token under that name.

### Policies

The page shows the policies in force: the stored ones in a list, with who set each and
when, beside an editor that opens the one you pick, and the bootstrap set (and where it is
read from) on request. Those who may manage policies (`ManagePolicies`)
edit them there; those who may read the audit see them.

- **Edit** a stored policy, or write a new one under an id, and **Check** it: the page says
  whether the whole set would fit the schema, and if not, which policy and why. **Save**
  puts it in force at once, for every client and the page alike; **Delete** takes it out.
  The bootstrap set is changed only in its file.
- **Try a request** before saving: who (a client, person, node or app, by id), does what
  (an action), on what (a session `<node id>/<session id>`, a node, a Claude account, the
  hub, …), with a context for the actions that take one (a spawn's profile and model, a
  resume's account), as JSON. The page answers under the policies in force and, ticking
  *with the policy being edited*, under the draft too: allowed or refused, and by which
  policies, named by where they are (`bootstrap`, or a stored id) and their `@id`. The ids
  the hub knows are offered as you type. Trying saves and records nothing.

## Checking it

`journalctl -u saarthi-hub` shows `hub serving` at start and one `node registered` line per
node that connects. From any machine with a client token (or with
[`ctl.toml`](../using/ctl.md) set up, just `saarthi ctl nodes`):

```console
$ saarthi ctl --hub http://hub:7700 --token-file ~/.config/saarthi/client-token nodes
```

lists every node the hub knows and whether it is connected.

## Upgrading

Stop the hub, replace the binary, start it. The database is migrated forward
automatically at start, and then an earlier hub starts on it no more and says so: keep a copy of `hub.db`, made
while the hub was stopped, for the way back. Hub and nodes need not go together. One that is a release behind the
other goes on as before, without what is new, and the log on both sides says which it is. Nodes reconnect on their own within seconds and re-send anything
the hub had not acknowledged; the app reconnects by itself.

**From 0.30 to 0.31**, and back, is on [a page of its own](to-0.31.md): what you will notice, what to look at first, and the order. So are [the way from 0.31 to 0.32 and back](to-0.32.md) and [from 0.32 to 0.33](to-0.33.md).
