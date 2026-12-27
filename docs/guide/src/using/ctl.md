# saarthi ctl

`saarthi ctl` is a command-line client of the hub: everything the app does, from a
terminal or a script. On a machine that [joined by an invite](../setup/node.md#1-joining-the-hub) it needs nothing more: it goes by [the machine's node](../setup/node.md#the-machines-own-socket). Else
it needs a file holding a client token and the way to the hub, and with that file named it goes by them. Put
them in `~/.config/saarthi/ctl.toml` (or `$XDG_CONFIG_HOME/saarthi/ctl.toml`) once:

```toml
token_file = "~/.config/saarthi/client-token"
# Through the hub's tailnet, the default: its address there (the hub's own default
# below), and the auth key this machine's saarthi joins with the first time.
tailnet_hub = "http://saarthi-hub:7700"
tailnet_authkey_file = "~/.config/saarthi/tailnet-authkey"
# Over this machine's own network, with --direct (or always, with `direct = true`).
hub = "http://ghost001:7700"
```

The same file says how `saarthi tui` looks, with `theme` and `hindi`: see [How it looks](tui.md#how-it-looks).

With such a file `saarthi ctl`, `saarthi tui`, `saarthi connect` and `saarthi cp` reach the hub
through a tailnet identity of their own, as the app does, whatever network this machine is
on and whether or not a node runs here. One background process per user, `saarthi agent`,
holds that identity for all of them: the first command starts it (a second or two; the
first time it joins the tailnet as `saarthi-cli-<this machine>` with the auth key, which a
reusable key such as the node's serves, and the command waits for that, 45 s at the most),
every later one goes through it at once, and it leaves after ten idle minutes. When it cannot start, as before its first join with no auth
key, the command fails at once with the reason. Its log is
`~/.local/state/saarthi/cli/agent.log`; `saarthi agent --stop` stops it. `--direct` (or `SAARTHI_DIRECT=1`) skips it and uses `hub` over this
machine's own network; `direct = true` makes that the default, for a hub with no tailnet.

The token stays in its own file, so the config holds no secret. `--hub` (the address,
whichever way) and `--token-file`, or the environment variables `SAARTHI_HUB` and
`SAARTHI_TOKEN_FILE`, override the file for one call: a flag wins over its variable, and both
win over the file.

> [!NOTE]
> What `ctl` does with sessions has a shorter way since 0.31: [`saarthi start`, `send`, `wait`](verbs.md) and the others, with JSON and exit codes for scripts. `ctl` stays as it
> is, and what is an admin's is here alone.
>
> | `saarthi ctl` | `saarthi` |
> |---|---|
> | `spawn <node> <dir> …` | `start <node> <dir> …` |
> | `prompt`, `interrupt`, `kill`, `resume`, `wait` `<node> <session>` | `send`, `interrupt`, `kill`, `resume`, `wait` `<session>` |
> | `interrupt <node> <session> --then "…"` | `send <session> "…" --interrupt` |
> | `fork <node> <session> <to> <dir> "…"` | `fork <session> "…" --to <node> <dir>` |
> | `allow`, `deny`, `answer` `<node> <request>` | `allow`, `deny`, `answer` `<request>` |
> | `sessions`, `history`, `nodes`, `pending`, `watch` | `ls`, `ls --all`, `ls nodes`, `ls requests`, `watch` |
> | `mode`, `switch-account` | `set <session> --mode`, `--account` |
> | `bg` | `tasks <session>` |
> | `label` | `label <session> key=value` |
> | `keep-awake`, `default-account` `<node>` | `node <node> --keep-awake`, `--account` |
> | `stats --by <group>` | `stats --group <group>` |
> | `accounts`, `quotas`, `label-rules` | `accounts`, `quotas`, `rules` |
> | `label-rule <id> <dir> key=value`, `delete-label-rule <id>` | `rule <id> key=value --dir <dir> --everyone`, `rule <id> --remove` |

Commands that act on something take the node by name or by id, and the request or
session by its id, as the listings print them.

## Looking

```console
$ saarthi ctl nodes
34c8448e45f342e285d99386e9882fb5  laptop  0.1.0  connected  spawn: /Users/me/workspace
$ saarthi ctl sessions          # live sessions; --all for every session the hub knows
$ saarthi ctl pending           # permission requests and questions waiting
$ saarthi ctl watch             # print every change until Ctrl-C
```

`nodes` lists a node's [launch profiles](../setup/sandboxes.md) too, and says of one whose sandbox has less than the whole
network what it has: `offline (no network)`, `(no network, but what the Nix daemon fetches)`, `(a list of hosts)`, or `(a list of hosts, not held to it yet)` for one with `audit`. A profile that the
node refuses is not listed.

## Deciding

```console
$ saarthi ctl allow laptop <request id>
$ saarthi ctl deny laptop <request id> --message "use the staging bucket instead"
$ saarthi ctl answer laptop <request id> --answer "Which database?=Postgres"
```

`answer` takes `--answer "<question>=<answer>"` once per question; for a multi-select
question, repeat it once per label you pick. An answer that is not one of the options is
passed to Claude as free text.

## Steering

A session's id, `s_` and 24 letters and digits, is saarthi's own and stays the same through a resume;
Claude's, for `claude --resume` at a terminal, is another, which the app copies from the session's menu.

```console
$ saarthi ctl prompt laptop <session id> "run the tests again"
$ saarthi ctl interrupt laptop <session id>
$ saarthi ctl interrupt laptop <session id> --then "stop, try the other approach"
$ saarthi ctl kill laptop <session id>
$ saarthi ctl mode laptop <session id> plan          # default, acceptEdits, plan, auto, bypassPermissions
$ saarthi ctl bg laptop <session id>                 # its background shells: id, kind, state, command
$ saarthi ctl bg laptop <session id> b1840y4bv        # the end of what one wrote
$ saarthi ctl bg laptop <session id> b1840y4bv --stop
$ saarthi ctl wait laptop <session id>               # until the turn ends; prints Claude's reply
```

`mode` switches a session's permission mode: one started from a client at once, one under
`saarthi run` by Shift+Tab at its terminal (its next prompt confirms it); bypass only for a
session started in it.

`interrupt` works on sessions under `saarthi run` and sessions started from a client;
`kill` on any session (a plain `claude` gets SIGTERM). Each command prints `ok`, or `ok:`
followed by a note from the node, for example when a prompt is held for approval in a
bypass-permissions session, or the reason it could not be done. `wait` prints how the turn
ended and its seq on stderr: `stopped 812`, or `interrupted`, `killed`, `ended` with the session, and since 0.30 `error` for a turn that the API refused, with the
reason on the line before. When Claude goes on by itself once its agents are done, a line of its own follows: `2 agents at work`. `--after 812` waits for the turn after that one,
and `--timeout <seconds>` gives up with exit status 2.

## Starting sessions and switching keep-awake

```console
$ saarthi ctl spawn laptop ~/workspace/app "fix the failing test" --model sonnet
0b6c3f1e-6d0e-4c1a-9a51-1f2f6c3d8e77
$ saarthi ctl spawn laptop ~/workspace/new-idea --create      # made first, starts idle
$ saarthi ctl spawn laptop ~/workspace/app "tidy the imports" --permission-mode bypassPermissions
$ saarthi ctl spawn laptop ~/workspace/app "try the new parser" --profile sandbox
$ saarthi ctl spawn laptop ~/workspace/app "run job 1234" --label job=1234
$ saarthi ctl sessions --all --label job=1234       # the sessions labelled so
$ saarthi ctl sessions --by client:ctl              # those ctl started; --by node: for those started by hand
$ saarthi ctl keep-awake laptop on
```

A label is yours to set on a spawn, for matching a session to your own work: up to 16,
each key letters, digits or `_.-/`. A resume keeps them, and a session a resume forks
takes them too.

```console
$ saarthi ctl history --node laptop --limit 10    # newest first: id, start, directory, first prompt
$ saarthi ctl resume laptop <session id> "and now the docs"
```

`resume` continues a finished session in place, idle without a prompt; see
[Resuming a session](sessions.md#resuming-a-session).

## Policies

```console
$ saarthi ctl policies                    # the bootstrap set's source, then each stored policy
$ saarthi ctl policies --full             # with their Cedar text
$ saarthi ctl set-policy keep keep.cedar  # store a policy under an id (- for stdin)
$ saarthi ctl delete-policy keep
$ saarthi ctl refusals --limit 50          # the latest calls the policies refused
$ saarthi ctl admin enrol owner            # a one-time link that registers a passkey on the admin page
$ saarthi ctl admin onboard ana            # she may use the hub, as a member; prints the link for her passkey
$ saarthi ctl admin offboard ana --yes     # and no more
```

See [Policies of your own](../setup/hub.md#policies-of-your-own).

## Claude accounts

```console
$ saarthi ctl accounts                            # name, expiry, the account's latest usage
work      expires 2027-11-11  5h 8%  7d 36%  (3 min ago)
personal  expires 2027-11-12
$ saarthi ctl default-account laptop work         # what laptop's sessions run under by default
$ saarthi ctl default-account laptop --own-login  # back to laptop's own login
$ saarthi ctl spawn laptop ~/workspace/app "go" --account personal
$ saarthi ctl spawn laptop ~/workspace/app "go" --own-login
$ saarthi ctl resume laptop <session id> "go on" --account work
$ saarthi ctl account-expiry work 2027-10-01      # or clear, for a year after first seen
$ saarthi ctl switch-account laptop <session id> personal   # move a session to another account
```

`quotas`, `set-quota` and `remove-quota` say who may use how much of an account; see
[Quotas](../setup/hub.md#quotas).

`label`, `label-rule` and `stats` tag sessions and report on them; see
[Labels and statistics](statistics.md).

`switch-account` moves a running session to another account from its next request, without
restarting it: its requests go through the hub, which adds the account's token. The new
account writes the conversation to its cache once, which counts against its limits. Only a
session started from saarthi under one of the hub's accounts can move while it runs (one
under the machine's own login has its credential inside Claude Code); an ended session
resumes under the account it was moved to.

Without `--account` or `--own-login`, `spawn` runs under the node's default account
and `resume` under the one the session last ran under. See
[Claude accounts](../setup/hub.md#claude-accounts).

`spawn` starts a headless session in a directory under one of the node's spawn roots
(the `spawn:` column of `nodes`) and prints its id, for `prompt`, `interrupt` and `kill`. Without a prompt the session
starts idle; `--create` makes a missing directory under the root first;
`--permission-mode` takes any mode `claude --permission-mode` does (`acceptEdits`, `plan`,
`bypassPermissions`, ...); `--profile` names one of the node's launch profiles, such as a
sandbox (see [Sandboxed sessions](../setup/sandboxes.md)).
The path is the node's, and `~` there is the node's home. See
[Starting a session](sessions.md#starting-a-session). `keep-awake on` or `off` switches the
node's keep-awake hold, as the switch on its health screen does.

`saarthi ctl service <node> <service> [path]` sends a GET to one of the node's
[local services](../setup/node.md#local-services) through the hub, with `-H 'name: value'`
for headers: the status and headers go to stderr and the body to stdout as it arrives.

## Forking a session

```console
$ saarthi ctl fork laptop <session id> ghost001 '~/src/app' "we are on ghost001 now" --create
3f6c…                                            # the new session, on ghost001
```

`fork` starts a copy of a session on any machine, in a directory there (`--create` makes it):
the conversation up to the end of its last finished turn, with its paths moved to the new place
and the project's memory carried, running under the account the session last ran under unless
`--account` or `--own-login` picks another, and in the launch profile the session ran in.
Claude is told where it came from; what else changed is yours to say in the prompt. Quote a `~`
meant for the other machine, or give the whole path, so your own shell does not expand it.

| Option | |
|---|---|
| `--at <item>` | fork at this item, it included: an item's id, a tool call's (`toolu_…`), or the `uuid` of a line in the transcript. Inside a turn it cuts the turn |
| `--profile <name>`, `--on-host` | another launch profile than the session's, or none |
| `--skip-memory` | leave the project's memory behind, and the other place's as it is |

What the fork lacks, such as a turn still at work, and which memory files were added and kept,
it says on stderr; see [Forking a session](sessions.md#forking-a-session-onto-another-machine)
for what a fork carries and what not.

For a live overview with keys to act on it, see [the terminal app](tui.md). Every command and flag is in the [command line reference](../reference/cli.md).
