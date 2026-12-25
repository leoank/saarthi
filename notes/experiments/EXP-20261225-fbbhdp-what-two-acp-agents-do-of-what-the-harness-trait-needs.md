---
id: EXP-20261225-fbbhdp
type: experiment
schema_version: 1
title: What two ACP agents do of what the harness trait needs
asks: "which calls of the Agent Client Protocol do Gemini CLI and Codex through its adapter answer, and where has the harness trait no place for one?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: planned           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-mey4tg, EXP-20261225-eza01j]
created: 2026-12-25
author: agent:claude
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
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
