---
id: EXP-20261225-fbbhdp
type: experiment
schema_version: 1
title: What two ACP agents do of what the harness trait needs
asks: "which calls of the Agent Client Protocol do Gemini CLI and Codex through its adapter answer, and where has the harness trait no place for one?"
found: "one driver can serve both (draft): both do handshake, prompt, updates, cancel, leave and load over v1; Codex asks a model for leave unless told not to, and a second prompt cancels Gemini's first; the trait's fixed names do not fit an agent from the configuration"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-mey4tg, EXP-20261225-eza01j]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
EXP-E3 of `docs/cleanup-plan.md` (item 6 of phase E). `harness/acp` is to be one driver for any agent that speaks the Agent Client
Protocol. Which of its calls do two real agents answer, which version do they speak, what does a turn look like, and what does
ADR-0100's trait lack for it? Neither agent has a login here, so everything that a login decides is left open.

## Hypothesis and predictions
Written before either agent was started, from the protocol's pages (v1 and v2, read 2026-12-25), Gemini CLI 0.47.0's
`docs/cli/acp-mode.md` and the README of codex-acp 2.9.0. The plan's own first.
- P1. Both do `initialize`, `session/new`, `session/prompt`, updates, `session/cancel` and permission requests.
- P2. Neither reports quotas. **The adapter's README, on its main branch, says that it does since**, by an extension; in 2.9.0, unsure.
- P3. At most one can load an earlier session. Both documents name it, so I expect the plan to be wrong here: both.
- P4. Both speak v1; Codex's adapter v2 as well, when it is offered.
- P5. Without a login both work with a dummy key and an address of ours for the API: Gemini by `GEMINI_API_KEY` and
  `GOOGLE_GEMINI_BASE_URL`, Codex by a provider in its configuration. So the node's proxy can serve them as it does Pi.
- P6. The turn's end is the answer to `session/prompt`, after its last update, with a reason; on a cancel `cancelled`.
- P7. A permission request holds the call for as long as it is not answered. A refusal is a choice from the agent's list and carries no
  words of the person's.
- P8. No steer in the protocol: a second prompt during a turn is refused or waits. Codex's adapter has an extension for it.
- P9. The usage of a turn is told by both in some form, by model message in neither: a count of the context, or a sum.
- P10. Items need putting together: an answer comes in chunks, with a message's id from Codex and none from Gemini.
- P11. The node's question tool can be given to both at `session/new` as an MCP server.

## Plan
The stand-in model of `spikes/35-pi`, which also speaks Gemini's and OpenAI's protocols. Both agents from nixpkgs at the commit pinned
there, confined as Pi was: a scratch home, a scratch directory, loopback alone. One client of ours, which speaks JSON-RPC over stdio and records every
line, does the same steps with each: the handshake with everything offered, a session, a turn of text, one with a shell command allowed, one
refused, a file edited, a cancel in the text and at an open question, a second prompt during a turn, a change of model and mode,
the question tool, the end of the process and the session loaded in a new one, an error and a rate limit.

## Success criteria
The plan's: a table of `Caps` for each agent. An agent with no permission requests is offered only where a profile says its sessions need none.
A call that the trait has no place for goes back to ADR-0100 before the driver is written.

## Runs
One run an agent. Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-fjqw38]] (codex-acp 2.9.0 with Codex 0.180.0) and
[[RUN-20261225-fm5352]] (Gemini CLI 0.47.0), with a dummy key and a stand-in for the model.

| | |
|---|---|
| P1 | Holds for both. |
| P2 | Holds in the versions tried: neither tells quotas. Codex's error says *Try again at …*. Its adapter's main branch has them since. |
| P3 | **The plan's prediction fails**: both load an earlier session in another process, with its history sent to the model. Codex also resumes without a replay, lists and forks. |
| P4 | Holds: both speak v1, Codex's adapter v2 when it is asked for. **v1 is the version to build on.** |
| P5 | Holds, and better: both have a way in called `gateway`, by which the client gives a base address and headers over the protocol, with no file and no variable. It takes a URL, so a unix socket does not do. |
| P6 | Holds. |
| P7 | Holds: held until answered; a refusal is one of the agent's choices, without words. **After it Gemini's model goes on, and Codex ends the turn as cancelled.** |
| P8 | Holds, and worse than thought: **a second prompt cancels Gemini's first**. Codex queues it, and steers by `_session/steering`. |
| P9 | Holds: tokens a turn, by model, in the answer to the prompt (`_meta.quota`; Codex in `usage` as well). |
| P10 | Holds: Codex names a message, Gemini does not. |
| P11 | Holds for both, for 4 seconds. Each asks leave for the tool itself first. |

### What to know before the driver
- **Codex, left in its own mode, does not ask the person**: in `agent` ("Auto review") a second model answers the requests for leave. The driver has to choose `workspace-write` or
  `read-only`. Even then it asks only for what its own sandbox refuses, and a command within the workspace runs unasked.
  And its sandbox on macOS cannot be set up inside ours, so under a seatbelt profile every such command fails.
- **Gemini does not cancel while a question is open** until the client has answered it with `cancelled`, as the protocol says it must. So the driver answers its open questions at an interrupt.
- **Gemini answers `session/load` before the replay is over**: 22 of its 27 updates came after. The driver drops what comes before the first prompt, and must wait for quiet before that.
- **An error of the API is told as the agent's own words by Codex**, with `end_turn`, and as an error of the call by Gemini, which says nothing while it tries again (45 seconds and more).
- Gemini leaves the client's MCP servers out in a directory that is not trusted, and says nothing: `GEMINI_CLI_TRUST_WORKSPACE=true`.
- A shell command's output is in Codex's `_meta` and nowhere in Gemini's updates. Gemini gives the output to the model alone.

### The two against `Caps`
| | Gemini CLI 0.47.0 | Codex, codex-acp 2.9.0 |
|---|---|---|
| `interrupt` | yes | yes |
| `steer` | **no**: the node has to hold a prompt while it works | by its extension |
| `gate` | each command and edit, in mode `default` | what its sandbox refuses, in `workspace-write` and `read-only` |
| `questions` | the node's tool | the node's tool |
| `modes` | `default`, `autoEdit`, `yolo`, `plan` | `read-only`, `workspace-write`, `agent`, `agent-full-access` |
| `models`, `efforts` | `session/set_model`; none | both, as options of the session |
| `resume` | by a load with its replay | yes |
| `fork` | no | at the end alone |
| `windows` | no | no |
| `agents` | not seen | offered by ACP (`subagent_update`), not tried |
| `tasks`, `stop_task`, `suggestions`, `dialogs` | no | no |

### Where the trait has no place
| ACP | Trait | What it takes |
|---|---|---|
| an agent is a name and a command in the node's configuration | `id(&self) -> &'static str`, `named(id)` over a fixed list, `programs() -> &'static [..]`; `Invocation` has no program | `id(&self) -> &str`; `named` answers for `acp:<agent>`, whose records are none; the program in `Invocation` or beside it |
| a base address and headers in the handshake | `api_env(&Path)` | the route has a URL as well: a loopback port of the node's with a secret in its path, or for a sandbox the forwarder of phase F |
| open questions at an interrupt | `encode` may answer them, as the driver keeps them | nothing; the node lets go of its side at the turn's end, as for Pi |
| a refusal without words | `Deny(String)` | the words are lost, or go as the next prompt. A cap that says so, if clients are to tell the person |
| *Allow for this session* | `Decision` | not needed; it is not offered |
| tokens a turn and model | `Usage.message` | the prompt's id and the model as the key |
| messages in pieces, without an id from Gemini | `Item.id` | the driver numbers them within the prompt, and says an item when it is whole. No replay may reach the facts |
| models, modes and efforts that only the session tells | `Ready { caps }` | nothing; `accepts` has to let any model pass |
| an agent's error as its words | `Mark::Failed` | nothing can be done; the turn is said to be done |

`Records`, `Observer` and `Terminal` are `None`, as ADR-0100 foresaw. Nothing in the protocol asks for more.

### What is left to repeat with a login
Whether each agent's real models behave so through it; Codex's quotas, which come with a ChatGPT login alone; subagents; an answer that takes an hour. `spikes/36-acp/turns.py` drives
the stand-in, whose prompts are its own (`do: …`): with a real model the steps are the same and the prompts plain. Gemini: `GEMINI_API_KEY` in the environment, without
`GOOGLE_GEMINI_BASE_URL`; Codex: `OPENAI_API_KEY` there and `authenticate` with `api-key`, without the `config.toml` that `acp.py` writes. The first line to each is `initialize`, as in
`codex-turns.jsonl`.
