# JSON

What `saarthi`'s verbs print with `--json` (see [From a shell and from scripts](../using/verbs.md)), and what the tools of `saarthi mcp` answer.

- An object a line: one for a verb that gives one thing, and one each for a list, or for what is followed.
- **Every key is there each time**, and `null` when there is nothing to say of it; a list is then empty.
- **Keys may be added, and words to those that a key can have.** None is renamed, given another type or taken away. So pass over what you do not know.
- Times end in `_ms` and are milliseconds since 1970. A `cursor` is to be handed back as it is, and has nothing in it to read.
- `node` is a node's name, `node_id` its id.

The project's tests read each example here as the program writes it, so what is on this page is what there is.

## What verbs give

**started**: `start`, `fork` and `resume`. The two lists are a fork's: files of the project's memory that were added to at the other place, and those left as they were there.

```json
{
  "session": "s_4f1c2a", "note": null, "memory_added": ["clock.md"], "memory_kept": ["style.md"], "cursor": "cEgA"
}
```

**sent**: `send`. `queued` is the prompt's id in the queue, with `--queue`.

```json
{
  "session": "s_4f1c2a", "queued": null, "note": null, "cursor": "cEgA"
}
```

**turn**: `wait`, and `start`, `send`, `fork` and `resume` with `--wait`. `agents` is how many of the session's agents still work: when they are done another turn begins by itself.

```json
{
  "session": "s_4f1c2a", "turn": "u1", "end": "done", "reply": "All 41 pass now.", "error": null, "agents": 0,
  "cursor": "cEgA"
}
```

**asked**: the same with `--until request`, when the session waits for a person.

```json
{
  "session": "s_4f1c2a",
  "request": {"id": "r_7c1f", "session": "s_4f1c2a", "kind": "permission", "tool": "Bash", "input": "make deploy", "arguments": {"command": "make deploy"}, "diff": null, "questions": [], "sandbox_off": false, "asked_by": null, "person": "me", "created_ms": 1798270843781, "can_resolve": true},
  "cursor": "cEgA"
}
```

**request**: `ls requests`. **`input` is the first line alone**, of the command or of the file's path, to put in a list. Whoever decides goes by `arguments`, which is all that the tool was called with, in the agent's own words. `sandbox_off` is `true` for a call that is made outside the agent's own sandbox, and `null` from a hub that does not say. For a question `kind` is `question`, and `asked_by` says which app asks, when it is not the agent.

```json
{
  "id": "r_7c1f", "session": "s_4f1c2a", "kind": "question", "tool": "AskUserQuestion", "input": "Which database?",
  "arguments": {}, "diff": null,
  "questions": [{"text": "Which database?", "header": "Database", "multi": false, "options": [{"label": "Postgres", "description": "what production has"}, {"label": "SQLite", "description": null}]}],
  "sandbox_off": false, "asked_by": null, "person": "me", "created_ms": 1798270843781, "can_resolve": true
}
```

**session**: `ls`. `mode` is the permission mode, by the words that `start --mode` takes: `manual` is the one that asks. `bounds` is what it was started with, `waits` is there while it waits for its turn at a quota, `unanswered` while its [model does not answer](../using/sessions.md#when-the-model-does-not-answer) (`why` is a provider's words, or `null` when nothing was heard), and `can` is what you would not be refused now. `remote` is the repository that it began in, by its name. `labels_by` says who set each label: `by` is the id of the rule or the client, and `null` where nobody wrote it down or it is not for you to know.

```json
{
  "id": "s_4f1c2a", "node": "laptop", "node_id": "34c8448e45f342e285d99386e9882fb5", "harness": "claude-code",
  "harness_session": "0b6c3f1e-6d0e-4c1a-9a51-1f2f6c3d8e77", "cwd": "/Users/me/workspace/app", "branch": "main",
  "remote": "github.com/me/app", "origin": "spawned", "state": "idle", "started_ms": 1798270843781,
  "ended_ms": null, "title": "Fix the failing test", "first_prompt": "fix the failing test",
  "last_reply": "All 41 pass now.", "last_turn": {"end": "done", "error": null, "ended_ms": 1798270899120},
  "account": "work", "model": "claude-opus-5-6", "effort": "high", "mode": "manual", "profile": "host",
  "bounds": {"system_prompt": "Write no code.", "allowed_tools": ["Read"], "forbidden_tools": ["WebFetch"]},
  "launched_by": "client:ctl", "person": "me", "parent": null, "labels": {"project": "app"}, "labels_by": {"project": {"set": "rule", "by": "app"}},
  "tasks": [{"id": "b1840y4bv", "kind": "shell", "state": "running", "description": "the dev server", "command": "npm run dev", "started_ms": 1798270843781, "ended_ms": null, "exit_code": null, "wrote_ms": null, "last_line": null, "first_error": null}],
  "agents": [{"id": "a41", "name": "look for the clock", "kind": "Explore", "model": "claude-haiku-4-5", "parent": null, "state": "done", "error": null, "started_ms": 1798270850000}],
  "waits": {"quota": "q_1f", "account": "work", "since_ms": 1798270899120}, "suggestion": "run the whole suite", "unfollowed": {"folder": "/Users/me/workspace/app", "changed": false, "lacks": ["2 hooks", "1 server"]},
  "unanswered": {"since_ms": 1798270899120, "why": "429: rate limit"},
  "can": ["read", "send", "interrupt", "kill", "fork"]
}
```

**about**: `about`. `held` is what the hub has of it.

```json
{
  "session": {"id": "s_4f1c2a", "node": "laptop", "node_id": "34c8448e45f342e285d99386e9882fb5", "harness": "claude-code", "harness_session": "0b6c3f1e-6d0e-4c1a-9a51-1f2f6c3d8e77", "cwd": "/Users/me/workspace/app", "branch": "main", "remote": "github.com/me/app", "origin": "spawned", "state": "idle", "started_ms": 1798270843781, "ended_ms": null, "title": "Fix the failing test", "first_prompt": "fix the failing test", "last_reply": "All 41 pass now.", "last_turn": {"end": "done", "error": null, "ended_ms": 1798270899120}, "account": "work", "model": "claude-opus-5-6", "effort": "high", "mode": "manual", "profile": "host", "bounds": {"system_prompt": "Write no code.", "allowed_tools": ["Read"], "forbidden_tools": ["WebFetch"]}, "launched_by": "client:ctl", "person": "me", "parent": null, "labels": {"project": "app"}, "labels_by": {"project": {"set": "rule", "by": "app"}}, "tasks": [{"id": "b1840y4bv", "kind": "shell", "state": "running", "description": "the dev server", "command": "npm run dev", "started_ms": 1798270843781, "ended_ms": null, "exit_code": null, "wrote_ms": null, "last_line": null, "first_error": null}], "agents": [{"id": "a41", "name": "look for the clock", "kind": "Explore", "model": "claude-haiku-4-5", "parent": null, "state": "done", "error": null, "started_ms": 1798270850000}], "waits": {"quota": "q_1f", "account": "work", "since_ms": 1798270899120}, "suggestion": "run the whole suite", "unfollowed": {"folder": "/Users/me/workspace/app", "changed": false, "lacks": ["2 hooks", "1 server"]}, "unanswered": null, "can": ["read", "send", "interrupt", "kill", "fork"]},
  "pid": 4711, "transcript": "/Users/me/.claude/projects/-Users-me-workspace-app/0b6c3f1e.jsonl",
  "held": {"events": 812, "bytes": 1048576, "lines": 640, "first_ms": 1798270843781, "last_ms": 1798270899120},
  "forked_from": {"session": "s_9d0e11", "node_id": "34c8448e45f342e285d99386e9882fb5"}
}
```

**item**: `show`. With `--follow` one may come again under the same `id`, with more in it, as a call with what it gave: what is not `null` then takes the place of what was there. `agent` is whose it is, or who sent the message.

```json
{
  "id": "toolu_01", "time_ms": 1798270850000, "role": "tool", "text": null,
  "tool": {"kind": "shell", "name": "Bash", "input": "cargo test", "detail": "cargo test", "questions": [], "diff": null, "status": "ok", "output": "41 passed"},
  "agent": null, "from": null, "joined": false, "cursor": "cEgA"
}
```

**task**: `tasks`. `exit_code` is there when somebody said one, `wrote_ms` while it runs, and `first_error` of one that failed: the first line that begins as programs begin one with an error, where there is such a line.

```json
{
  "id": "b1840y4bv", "kind": "shell", "state": "running", "description": "the dev server", "command": "npm run dev",
  "started_ms": 1798270843781, "ended_ms": null, "exit_code": null, "wrote_ms": 1798270899000,
  "last_line": "ready on http://localhost:5173", "first_error": null
}
```

**output**: `tasks` with an id. `truncated` when it is the end alone.

```json
{
  "task": "b1840y4bv", "output": "listening on 3000\n", "truncated": false
}
```

**done**: `allow`, `deny`, `answer`, `interrupt`, `kill`, `rm`, `set`, `unqueue`, `tasks --stop` and a change of a `node`. `note` is for a person.

```json
{
  "done": true, "note": null
}
```

**labels**: `label`: all that the session has after.

```json
{
  "session": "s_4f1c2a", "labels": {"project": "app"}, "labels_by": {"project": {"set": "person", "by": "client:ctl"}}
}
```

**draft**: `draft`.

```json
{
  "session": "s_4f1c2a", "text": "and then", "updated_ms": 1798270899120, "by": "client:phone"
}
```

**answers**: `ask`: by the question's text.

```json
{
  "request": "r_7c1f", "answers": {"Which database?": ["Postgres"]}
}
```

**node**: `ls nodes` and `node`. `account` is the one its sessions run under when none is picked, `local` its own login. With `over` its way in to the hub was
revoked: `ls nodes --all` alone has it.

```json
{
  "id": "34c8448e45f342e285d99386e9882fb5", "name": "laptop", "version": "0.31.0", "connected": true, "over": false,
  "last_seen_ms": 1798270899120, "spawn_roots": ["/Users/me/workspace"],
  "profiles": [{"name": "sandbox", "description": "Confined", "sandboxed": true, "network": "allowlist", "nix": false, "audit": false}],
  "harnesses": [{"name": "claude-code", "modes": ["manual", "acceptEdits", "plan"]}], "services": ["notebook"],
  "account": "work", "tailnet": null, "app": null, "can": ["start", "shell"]
}
```

**sample**: `node --health`. The metrics are [these](metrics.md).

```json
{
  "time_ms": 1798270899120, "metrics": {"cpu.util": 0.25}
}
```

**folder**: `trust`. `lacks` is what a session goes without beside what is in `runs`, `seen` the word that `--seen` takes. A program is one of the folder's own that `runs` names; `unread` says why its `text` is not all of it.

```json
{
  "folder": "/Users/me/workspace/app", "trust": "none", "by": null, "trusted_ms": null,
  "runs": [{"kind": "hook", "name": "PreToolUse (Bash)", "what": ".claude/check.sh", "file": ".claude/settings.json", "changed": false, "programs": [".claude/check.sh"]}],
  "lacks": ["3 skills"], "programs": [{"path": ".claude/check.sh", "text": "#!/bin/sh\nexit 0\n", "lines": 2, "bytes": 17, "unread": null, "changed": false}],
  "seen": "9f2c51"
}
```

**shell**: `node --shells`.

```json
{
  "id": "1", "started_ms": 1798270843781, "clients": 1, "title": "vim"
}
```

**whoami**: `whoami`. `revision` is the hub's of its API; `way` is `machine` (this machine's node), `session` (a [session's own socket](../using/verbs.md#in-a-session)), `tailnet` or `network`. With `hub_away` the machine's node answers, for itself alone, and `hub` is null.

```json
{
  "launcher": "client:ctl", "person": "me", "node_id": null, "tailnet": null, "hub": "0.31.0", "revision": 2,
  "saarthi": "0.31.0", "way": "machine", "hub_away": false, "hub_refuses": false
}
```

**account**: `accounts`. A window is the account's own, as last heard at `windows_ms`. `shared_with` is told to its owner and an admin.

```json
{
  "name": "work", "provider": "anthropic", "kind": "oauth_token", "person": "me", "expires_ms": 1826064000000,
  "default_model": "opus", "windows": [{"name": "five_hour", "used_percent": 8.0, "resets_ms": 1798280000000}],
  "windows_ms": 1798270899120, "shared_with": ["ana"]
}
```

**model**: `models`. `context` is there where it is known.

```json
{
  "id": "claude-opus-5-6", "name": "Claude Opus 5.6", "line": "opus", "efforts": ["low", "high"],
  "context": 1000000, "created_ms": 1797811200000
}
```

**quota**: `quotas`. It is of the sessions with the `label` and `value`, of those without the label when `value` is `null`, of those that the `client` started, or of all that are for the `person`. `yours` is the part of `used` that was your own sessions'. `most` and `used` are percent of the account's window for `five_hours` and `seven_days`, and tokens else.

```json
{
  "id": "q_1f", "account": "work", "label": "project", "value": "app", "client": null, "person": null, "period": "seven_days",
  "most": 30.0, "used": 12.5, "yours": 12.5, "zone": null, "only_warns": false, "until_ms": 1798800000000, "set_by": "client:ctl",
  "set_ms": 1798270843781, "words": "project app has used 12.5% of work's week"
}
```

**value**: `labels`.

```json
{
  "value": "app", "sessions": 12, "last_ms": 1798270899120
}
```

**rule**: `rules`. One of `dir` and `remote`; `person` is whose sessions it labels, `null` where it is everybody's.

```json
{
  "id": "app", "dir": "~/workspace/app", "remote": null, "node_id": null, "labels": {"project": "app"},
  "person": "me", "everyone": false, "set_by": "client:ctl", "set_ms": 1798270843781
}
```

**filed**: `rule`. How many sessions `gain` a label or have another value by it, and how many `lose` one; with `dry_run` they would. `gain` is `null` where a rule was removed.

```json
{
  "rule": "app", "gain": 12, "lose": 0, "dry_run": false
}
```

**group**: `stats`: a line for each group, and at the end the one of all, whose `total` is `true`.

```json
{
  "key": "app", "total": false, "sessions": 2,
  "tokens": {"input": 1000, "output": 40000, "cache_read": 2000000, "cache_write": 9000},
  "by_account": [{"key": "work", "tokens": {"input": 1000, "output": 40000, "cache_read": 2000000, "cache_write": 9000}}],
  "by_model": [{"key": "claude-opus-5-6", "tokens": {"input": 1000, "output": 40000, "cache_read": 2000000, "cache_write": 9000}}],
  "turns": 5, "active_ms": 3900000, "turn_ms_p50": 120000, "turn_ms_p90": 600000
}
```

## What the tools of `saarthi mcp` give

`start` gives a **started**, `send` a **sent**, `interrupt`, `allow` and `deny` a **done**, and a tool that failed the **error** below. `wait` gives a **turn**, an **asked** when the session waits for a person, or this:

**at_work**: the time is over, and the session at work. `wait` again, with this `cursor`.

```json
{
  "session": "s_4f1c2a", "at_work": true, "cursor": "cEgA"
}
```

A list is one object here, of what is in it. The things in it are as above, with every key.

**items**: `show`. What a tool took and gave is cut at 2000 characters, and what was said at 20000; a cut text ends with `… (812 characters more)`.

```json
{
  "items": [{"id": "u1#0", "time_ms": 1798270850000, "role": "assistant", "text": "All 41 pass now.", "tool": null, "agent": null, "from": null, "joined": false, "cursor": "cEgA"}]
}
```

**sessions**: `ls`. `more` when there are more than these 50.

```json
{
  "sessions": [], "more": false
}
```

**nodes**: `ls` with `what: nodes`.

```json
{
  "nodes": []
}
```

**requests**: `ls` with `what: requests`.

```json
{
  "requests": []
}
```

## What changes

`watch` prints an object with one key, which says what is another than it was. It begins with every node, the live sessions, their requests and drafts, then `{"ready": true}`.

| Key | Has |
|---|---|
| `node`, `session`, `request`, `draft` | the thing whole, as above |
| `closed` | a request that is over, as below |
| `left`, `node_left` | the id of a session or a node that is none of these any more: deleted, relabelled out of what is watched, or out of your sight |
| `ready` | `true`: all that there is has been told, at first and when the hub is back |
| `away` | why nothing is heard now. It goes on by itself, and what changed meanwhile is told then |

**closed**: in `watch`. `by` and `decision` are there when a client decided it.

```json
{
  "id": "r_7c1f", "reason": "resolved", "by": "client:phone", "decision": "allow"
}
```

## A failure

**error**: on stdout, and its `message` on stderr too. What else is not `null` goes by the `kind`.

```json
{
  "error": {"kind": "unsure", "message": "it may have been done: the hub did not answer in time", "action": null, "resource": null, "what": null, "state": null, "node": null, "request_id": "6f0c", "until_ms": null, "session": null, "cursor": null}
}
```

| `kind` | | Beside it | Code |
|---|---|---|---|
| `refused` | the policies do not give it to you | `action`, `resource` | 3 |
| `unauthenticated` | the hub does not know the token | | 3 |
| `spent` | a quota is used up | `until_ms` | 3 |
| `away` | the machine is not connected, or the hub, or a session that asks is not known yet; nothing was done | `node` | 4 |
| `unreached` | the hub is not reached; nothing was done | | 4 |
| `unsure` | it may have been done | `request_id` | 6 |
| `timeout` | the time is over, and the session at work, or the hub not heard: the `message` says which | `session`, `cursor`; `request_id` of an `ask` | 2 |
| `not_found` | there is no such thing, or none that you may see | | 1 |
| `wrong_state` | the session has ended, or waits for a person | `state` | 1 |
| `closed` | the request was decided already | | 1 |
| `unsupported` | the session's agent cannot do it | `what` | 1 |
| `outdated` | the hub or `saarthi` is too old for the other | | 1 |
| `invalid` | it makes no sense, by the hub (1), as a `--request-id` that something else was asked for by, or by the command line itself (64) | | 1, 64 |
| `other` | anything else | | 1 |

## Words

| Key | Can be |
|---|---|
| `state` | `idle` `busy` `waiting` `ended` |
| `end` | `done` `interrupted` `error` `killed` `ended` |
| `origin` | `bare` `wrapped` `spawned` |
| `set` of a label | `rule` `person` `app` |
| `can` of a session | `read` `send` `interrupt` `kill` `resume` `fork` `set_model` `set_mode` `set_account` `stop_task` `set_labels` `delete` `ask` |
| `can` of a node | `start` `shell` `service` `keep_awake` `set_account` `trust` |
| `trust` | `none` `changed` `given` |
| `kind` of what a folder runs | `hook` `server` `helper` `variables` `rules` `plugin` `file` |
| `unread` | `cut` `binary` `leads_out` |
| `role` | `user` `assistant` `thinking` `tool` `notice` `summary` `output` `message` |
| `from` | `agent` `parent` `session` |
| `kind` of a tool | `shell` `read` `edit` `write` `search` `fetch` `agent` `todo` `ask` |
| `status` | `ok` `failed` |
| `kind` of a request | `permission` `question` |
| `reason` | `resolved` `keystroke` `timeout` `session_ended` |
| `state` of a task | `running` `completed` `failed` `stopped` |
| `state` of an agent | `working` `waiting` `done` `failed` `limit` `stopped` `lost` |
| `period` | `five_hours` `seven_days` `day` `week` `month` |
