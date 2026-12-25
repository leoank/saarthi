---
id: EXP-20261225-eza01j
type: experiment
schema_version: 1
title: Does Pi in RPC mode do what the harness trait needs of it
asks: "does pi --mode rpc prompt, steer, abort, resume, fork, count and ask for leave as its documentation says, and does each fit the harness trait?"
found: "as documented (draft): one agent_settled ends each turn, the gate holds and refuses, our id is Pi's, and a file that we write is gone on with; the trait needs seven small changes; no provider's key was used"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-mey4tg, EXP-20261224-j0e9jr]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
EXP-E1 of `docs/cleanup-plan.md`. Pi is to be the second implementation of `crates/harness` (ADR-0100). Its documentation describes a
protocol of JSON lines (`pi --mode rpc`), a session file that is a tree, and extensions that can stop a tool call. Does all of it
behave so, what do the events really look like, and where does the trait or a fact (ADR-0101) have no place for one?

## Hypothesis and predictions
Written before Pi was first started, from the documentation in the package of 1.11.0 (`docs/rpc.md`, `rpc-commands.md`, `json.md`,
`rpc-extension-ui.md`, `extensions.md`, `session-format.md`). The plan's own first.
- P1. Every command answers as documented, with the `id` it was given.
- P2. **`agent_settled` and not `agent_end` is the turn's end**: with a request that is tried again, and with a message queued, there are
  several `agent_end` and one `agent_settled`, after every message of the turn.
- P3. **The gate**: an extension's `ctx.ui.confirm` on `tool_call` comes as `extension_ui_request`; the tool does not run
  before the answer, however long that takes; a refusal reaches the model as the result of the call, with the block's reason, and the turn
  goes on.
- P4. A steer is given to the model after the calls that run, before its next request, in the same turn: one `agent_settled` for both.
- P5. An abort ends the turn with `agent_settled` and `aborted: true`, while text streams, while a tool runs (whose processes are gone
  after it) and while a gate is open, if the extension gave the dialog the turn's signal.
- P6. A session takes the id it is given (`--session-id <uuid>`), so saarthi's id can be the harness's; the same
  arguments continue it in another process, with its history sent to the model.
- P7. A fork is a new file that names its parent, with the entries copied under their own ids; the parent's file does not change. Over
  RPC only at a prompt or at the end; a file written by us, cut at any entry, opens as well.
- P8. `get_session_stats` adds up to what the model's server said it used. Nothing tells of an account's quota: a rate limit is only a
  request that is tried again and, in the end, an error.
- P9. **A session started by hand can be followed from its file**, whose lines are there within a second of each message. It cannot be
  gated from outside; an extension in the user's own directory loads there too and could call the node, as Claude Code's hooks do.
- P10. There are no subagents. The example extension starts them as processes of their own, and the parent shows one tool call.
- P11. The model and the thinking level change while it runs, from the next request on.
- P12. Pi speaks MCP and can be given the node's question tool, bearer and all; its answer may take as long as a person does.
- P13. When Pi is killed the processes its tools started live on, as Claude Code's do.

What would surprise: a turn's end with nothing after it to say it is one; an event that needs the state of the ones before it to be read.

## Plan
Pi 1.11.0 from nixpkgs at a pinned commit, on this Mac under a seatbelt profile that shows it neither the home directory nor the network, only a
scratch directory and loopback. No key is given or looked for: the model is a stand-in on loopback that speaks the providers' own
protocols (Anthropic's messages first, as Pi's own client library then parses it), and does what the prompt's text says: say something,
call a tool, be slow, fail, limit the rate. Everything but the model is then real. One script a prediction or two, all lines in and out kept.

1. The protocol, turn by turn (P1 to P5, P8, P11), every line recorded.
2. Sessions: ids, resume, fork, a file cut by us, a kill (P6, P7, P13).
3. A session at a terminal, followed from outside (P9), with an extension that posts to an endpoint.
4. The question tool over MCP, and the example of subagents (P10, P12).
5. The table against the trait.

## Success criteria
The plan's: all but P9, which only decides whether `observer()` is `Some`; that is P1 to P8 here. P10 to P13 set `Caps` and what the
adapter has to do itself. If P2, P3, P5 or P6 fails, the plan's `harness/pi` cannot be built as written, and that goes to the owner first.

## Runs
The four parts of the plan; the fifth is the table below. Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-f7t813]], [[RUN-20261225-f8490k]],
[[RUN-20261225-f884jk]] and [[RUN-20261225-f8gjpq]]. Pi 1.11.0, everything real but the model, for which a program stood in.

**What the plan rests on holds** (P1 to P8), so `harness/pi` can be built as it is written there.

| | |
|---|---|
| P1 | Holds: the 33 commands answer with their id. |
| P2 | Holds. `agent_end` came three times in a turn with two retries, and an automatic compaction came after the last of them. `agent_settled` comes once, last, with `aborted`. **The file has the whole turn by then**, so it is what `result` is for Claude Code (ADR-0101, rule 4). |
| P3 | Holds. `confirm` has only yes and no; with `input` the refusal carries the person's words. A gate that does not load stops Pi at the start, and one whose holder goes refuses. |
| P4 | Holds. `steer` when nothing runs waits in silence for the next prompt; `prompt` with `streamingBehavior: "steer"` is right in both cases. |
| P5 | Holds, and the tool's processes are gone. At a dialog without the turn's signal the abort hangs for good. What was queued stays for the next turn unless `clear_queue` goes before. |
| P6 | Holds, with a trap: `--session-id` of a session that is not in this directory's folder begins an empty one. |
| P7 | Holds, at any entry in a file of ours. A call left open gets a result of Pi's own. |
| P8 | Holds: the sums agree. A limit is an error, after three more tries, with nothing of when it ends. |
| P9 | Half: each line is there at once **but for the first prompt's, which comes with the first answer**. Nothing in the file marks a turn's end. An extension in the person's directory did all that the hooks do for Claude Code, and more: it takes a prompt and a stop. So `observer()` can be `Some`, at the price of a file in `~/.pi/agent/extensions`. |
| P10 | Holds. The example's agents run with no gate of ours. |
| P11 | Holds. |
| P12 | Holds for 5 seconds; the time a person may take is a setting, not tried for long. |
| P13 | Holds for a kill. After a `SIGTERM` they are gone. |

### Pi against the trait
| Trait | Pi | Fits |
|---|---|---|
| `invocation` | `--mode rpc --session-id <ours> --model <provider>/<id> --thinking <level> --extension <gate>`, `PI_OFFLINE=1` | yes. The extension is one file that the node writes at its start, so `Invocation` needs no files |
| `Launch::resume` | the same arguments | yes, and the driver has to look at `get_state`: `messageCount` 0 on a resume is a session that was not found |
| `api_env(socket)` | the socket's path in the environment, for an extension ([[EXP-20261225-eza3h0]]) | yes |
| `config_env`, `marks_child`, `programs` | `PI_CODING_AGENT_DIR`; `PI_CODING_AGENT`, `AI_AGENT`, `PI_SESSION_*`, `PI_PROVIDER`, `PI_MODEL`, `PI_REASONING_LEVEL`; `pi` | yes |
| `driver.open` | `get_state`; its answer is `Ready` | yes |
| `Prompt` | `prompt` with `streamingBehavior: "steer"` | yes |
| `Interrupt` | `clear_queue`, then `abort` | **the texts given back have no place in `Answer`**. The node queues for itself (ADR-0062), so losing them is small |
| `Model` | `set_model`, `set_thinking_level`, each with its answer | `Sent` has **one** `reply` for two lines; the driver can answer when the second is there |
| `Mode`, `TaskOutput`, `StopTask` | none | refused |
| `Gate`, `Decide` | `extension_ui_request` with `method: input`, our JSON in it | yes. The driver keeps which request is which call |
| | a gate that an interrupt closed | **nothing says so**: Pi closes the dialog in silence. The node has to let go of a session's gates at its turn's end and its exit |
| `Records::path(config, cwd, id)` | `<time>_<id>.jsonl` | **no**: it has to look (`&dyn Files`), or be told (`sessionFile` in `get_state`) |
| `Records::facts`, `Record` | lines with `id` and `parentId`; an edit has its diff, so no `Before`; compaction is a `SUMMARY` | yes. Ids are eight characters and told apart by the session alone, as the hub keys them |
| | a message on the stream has no id | so items are read from the file, as with Claude Code, and the stream gives turns, gates and status |
| | a call within a call (`codemode`, on by itself with an MCP server of the usual kind) is on the stream alone, with `parentToolCallId` | the driver can say it as a fact with no record; **`Item.parent` is an agent, and has no place for a call** |
| `Restore` | a new header, the lines as they are, ids kept; `notice` a user's message | yes. Pi says the new directory to the model itself |
| `Mark` | `Asked` with the prompt's answer, `Prompt` and `Answer` from the lines, `Failed` at `auto_retry_start`, `End` at `agent_settled` | yes, nothing new |
| `Usage` | by message, with model, thinking level and **the cost in dollars** | **no cost in the fact**. `request` needs the extension of [[EXP-20261225-eza3h0]] |
| `Context` | `contextUsage` | yes |
| `Agent`, `Task`, `Suggestion`, `Windows` | none | `None` |
| `Observer::settings` | not settings but a file of ours in the person's directory | **`Value` does not fit**: a path and a text |
| `HookEvent` | what our extension says | **no pid in it**, and Pi has no list of running sessions, so `discover` finds none |
| `letter` | a socket that the extension listens on, as `Found.mailbox` | not tried; it asked us instead |
| `Terminal::keys` | text and Enter; Escape; `/model <provider>/<id>`, Enter twice | yes, with no `Keep`: it saved nothing |

**`Caps`**, for a session that the node starts: `interrupt`, `steer`, `gate`, `questions` (the node's tool), `models`, `efforts` (`off` to `max`, by model),
`resume`, `fork`. Not: `modes`, `tasks`, `stop_task`, `suggestions`, `windows`, `dialogs`, `agents`. At a terminal: `interrupt`, `steer`,
`models`, `resume`, `fork`, and `gate` when the extension is there.

**What ADR-0100 would have to change for Pi**: `Records::path` gets `&dyn Files` or the driver tells the file with `Ready`; `Observer::settings` gives a file's
path and text; `HookEvent` has the pid. **ADR-0101**: `Usage` a cost, which not every harness has; `Item` the call that it was made from, or such calls stay
unseen. A rule for the node, and no change of the trait: at a turn's end and at an exit, the gates of the session are let go.

### What is left to repeat with a key
The model was a stand-in, so nothing here says that a real one goes well with Pi. Left: a real turn with tools, thinking and its signature after a resume and
after a cut; what a real 429 and an expired key read like; the tokens and the cost against the provider's bill; a refusal's
effect on a model. With a key in the environment of a scratch home and of nothing else:

```
mkdir -p /tmp/k/home /tmp/k/work && cd /tmp/k/work && P=$(nix build -f <repo>/spikes/35-pi/tools.nix pi --no-link --print-out-paths)
env -i HOME=/tmp/k/home PATH=/usr/bin:/bin PI_OFFLINE=1 GATE=input ANTHROPIC_API_KEY="$KEY" \
  $P/bin/pi --mode rpc --model anthropic/claude-haiku-4-5 --session-id k1 --extension <repo>/spikes/35-pi/gate.ts
{"id":"1","type":"prompt","message":"With bash, run exactly: echo hi. Then say what it printed."}
{"type":"extension_ui_response","id":"<the request's>","value":"{\"refused\":\"Not now, say why in one word.\"}"}
{"id":"2","type":"get_session_stats"}
```

then the same command again, for the resume, with `prompt` "What did I ask first?". The same with `OPENAI_API_KEY` and `openai/<a model>`.
