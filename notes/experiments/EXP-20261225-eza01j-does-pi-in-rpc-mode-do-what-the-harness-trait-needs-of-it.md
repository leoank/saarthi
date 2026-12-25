---
id: EXP-20261225-eza01j
type: experiment
schema_version: 1
title: Does Pi in RPC mode do what the harness trait needs of it
asks: "does pi --mode rpc prompt, steer, abort, resume, fork, count and ask for leave as its documentation says, and does each fit the harness trait?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: planned           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-mey4tg, EXP-20261224-j0e9jr]
created: 2026-12-25
author: agent:claude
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
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
