# From a shell and from scripts

What the app does with sessions, a terminal does with a word: `saarthi start`, `send`, `wait`, `show`, `ls`, `allow`, … A session and a
request are named by their id alone, a node by its name or its id. With `--json` each of them prints JSON, and each ends with an
[exit code](#the-exit-code) that a script can go by. An agent has the same by [`saarthi mcp`](#for-an-agent-saarthi-mcp).

On a machine that has [joined](../setup/node.md#1-joining-the-hub) they need nothing. Else they find the hub as [`saarthi ctl`](ctl.md) does, by `~/.config/saarthi/ctl.toml`, or `--hub`, `--token-file` and `--direct`, or
`SAARTHI_HUB`, `SAARTHI_TOKEN_FILE` and `SAARTHI_DIRECT`. `saarthi whoami` says whether they do, as whom, and which way. Every option is in the [command line reference](../reference/cli.md).

## Starting, and waiting

```console
$ saarthi start laptop ~/workspace/app "fix the failing test" --wait
s_…
The test compared times in two zones. All 41 pass now.
```

`--wait` waits until the turn is over, and prints the reply; the session's id goes to stderr. Without it the id is all, on stdout, and `wait` waits:

```console
$ s=$(saarthi start laptop ~/workspace/app "fix the failing test")
$ saarthi wait $s
The test compared times in two zones. All 41 pass now.
$ saarthi send $s "now tidy the imports" --wait
Done: 3 files changed.
$ saarthi interrupt $s
ok
$ saarthi kill $s
ok
$ saarthi resume $s "and the docs?" --wait
s_…
They say what the code does.
```

- `wait` has the turn of the latest prompt that the hub knows of. **After a `send` or a `resume` say `--wait`, or give `wait --after` the `cursor` that they print with `--json`**: a `wait` right after them could
  have the turn before. A cursor is good in another script too, or in one begun anew.
- `--timeout <seconds>` gives up the wait and not the session.
- When the session comes to wait for a person meanwhile, stderr says for what. With `--until request` that ends the wait, with exit code 7.
- `send --queue` waits until the session is idle, `send --interrupt` comes in place of what it does. Plain `send` reaches a session at work at its next step.
- `fork <session> --to <node> <dir> "…"` starts another one with what was said in this one; without `--to` it is where the first ran. See [Forking](sessions.md#forking-a-session-onto-another-machine).
- **Nothing is done twice.** An answer that is lost is asked for again by itself. For a script that may be begun again, `--request-id nightly-2026-12-26` is the same session however often it is started within a day.
- A prompt of `-` is read from stdin: `git diff | saarthi send $s -`.

`start` takes `--create`, `--mode`, `--model`, `--account` or `--own-login`, `--profile`, `--label key=value`, and for what it is held to `--system-prompt`, `--allow-tool` and `--forbid-tool`.

## Looking

```console
$ saarthi ls
s_…  laptop  idle  …/workspace/app  fix the failing test
s_…  laptop  idle  …/workspace/app  fix the failing test
$ saarthi ls nodes
laptop  …  connected
$ saarthi show $s --last 2

> and the docs?

They say what the code does.
$ saarthi label $s project=app
s_…  project=app
```

`ls` has the live sessions, `--all` those that ended too, `--ended` those alone, and `--text "two zones"` the ones in which that was said; `--node`, `--dir`, `--by` and `--label` keep some of
them. `show` has what was said and done, `--follow` stays for what comes. `about <session>` says how one is and what you may do with it, `watch` prints every change.
There are also `tasks`, `set`, `draft`, `unqueue`, `node`, `stats`, `accounts`, `models`, `quotas`, `labels` and `rules`, and `rm`, which deletes a session that has ended, for good: it asks, and where there is no terminal it needs `--yes`.

## What waits for you

```console
$ s=$(saarthi start laptop ~/workspace/app "ask before you run make")
$ saarthi wait $s --until request; echo "code $?"
waits for a person: Bash: make (saarthi allow …)
…
code 7
$ r=$(saarthi ls requests --json | jq -r .id)
$ saarthi allow $r
ok
$ saarthi wait $s
It built.
```

`deny <request> "use the staging bucket"` refuses a call, and the agent reads why. `answer <request> Postgres` answers a question, with one answer for each when it asks several.

## In a script

```console
$ saarthi start laptop ~/workspace/app "fix the failing test" --wait --json 2>/dev/null | jq -r .reply
The test compared times in two zones. All 41 pass now.
$ saarthi send s_nobody "hello" --json 2>/dev/null | jq -r .error.kind
not_found
$ saarthi send $s "long work" --wait --timeout 1 2>/dev/null; echo "code $?"
code 2
$ saarthi interrupt $s
ok
$ saarthi wait $s; echo "code $?"
interrupted
code 5
```

An object a line, one for a verb that gives one thing, and one each for a list or what is followed. A failure is an object too, on stdout, and its words go to stderr as they do without `--json`. The forms are in the
[JSON reference](../reference/json.md): keys may be added to them, and none is renamed or taken away.

### The exit code

| | | Then |
|---|---|---|
| 0 | it is done; with `--wait`, the turn too | |
| 1 | it cannot be done so: there is no such session, it has ended, somebody else answered, the hub is too old for it | `error.kind` says which |
| 2 | the `--timeout` is over | the session goes on: `wait` again, `--after` the `cursor` if there is one |
| 3 | refused, by the policies, or as the hub does not know the token, or as a [quota](../setup/hub.md#quotas) is used up | |
| 4 | the hub or the machine is not there, and nothing was done | try later |
| 5 | the turn is over and did not come to its end: interrupted, killed, or an error of the model's API | `end` says which, and `error` the API's words |
| 6 | it was asked for, and nobody can say what came of it | the same again with `error.request_id`; it is done once |
| 7 | the session waits for a person, with `--until request` | `allow`, `deny` or `answer` |
| 64 | the command line makes no sense | |

`saarthi ctl` has its own, as before: 1 for everything that failed, 2 for a command line that makes no sense and for a `ctl wait` whose time is over.

## For an agent: `saarthi mcp`

An MCP server on stdin and stdout, with which an agent starts sessions on your machines, talks to them and reads what they answer. In Claude Code:

```console
$ claude mcp add saarthi -- saarthi mcp          # not run here
```

It has `start`, `send`, `wait`, `show`, `ls` and `interrupt`.

- **To the hub it is whoever the token is**, and can do what that client may, and no more. Give it a client of its own on the [admin page](../setup/hub.md#people-and-tokens), with `--token-file`, and [policies](../setup/hub.md#policies-of-your-own) for that client: then what it does is
  recorded under its name, and held by the hub.
- **It keeps to the sessions that it started.** They have the label `mcp`, by which it has them again when it is begun anew in the same directory of the same machine, or with the same `--name`. `--every-session` opens the others that the client may see.
- **It does not offer the mode `bypassPermissions`**, unless you say `--bypass`; a session whose mode is not said starts in `manual`, and not in the one of your settings. With `--profile sandbox` every session starts in that [profile](../setup/sandboxes.md).
- **It has no `allow` and no `deny`**, unless you say `--decide`: an agent that has them can let a call go on that is held for you.
- It has nothing that touches policies, people, tokens, accounts or quotas, and nothing that ends, deletes or labels a session.

**All but the first of these are habits and no wall.** An agent that has a shell on your machine can read the token's file, and run `saarthi` itself. What holds is the client's policies, and a [sandbox](../setup/sandboxes.md) that has neither the file nor the hub.
A session is no caller of its own yet, so the hub cannot tell an agent's calls from those of whoever else has the token.
