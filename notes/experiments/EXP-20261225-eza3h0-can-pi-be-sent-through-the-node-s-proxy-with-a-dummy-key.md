---
id: EXP-20261225-eza3h0
type: experiment
schema_version: 1
title: Can Pi be sent through the node's proxy with a dummy key
asks: "can Pi's requests go through a proxy of the node's with a dummy key, by loopback or a unix socket, on the host and in seatbelt?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: planned           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261110-g5mh89, EXP-20261114-d82rcz, EXP-20261225-bey2yb]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [harness]
---

## Question
EXP-E2 of `docs/cleanup-plan.md`. A session under one of the hub's accounts holds a dummy and sends its requests to a proxy of the
node's, and the hub adds the credential (ADR-0051). For Claude Code that proxy is a unix socket, by a variable only Claude Code
has. Can Pi be sent there: over loopback, over a unix socket, on the host and from inside a seatbelt session, where loopback is closed? What
does each provider's client send, so that a relay knows what to replace and what to let through?

## Hypothesis and predictions
Written before Pi was first started, from the documentation of 1.11.0 (`models.md`, `models-configuration.md`, `extensions.md`).
- P1. **Over loopback, yes**: a provider's `baseUrl` in `models.json`, with a secret of the session's in its path, and a dummy `apiKey`.
  The built-in models of the provider stay as they are. All its requests come there, and none goes elsewhere.
- P2. The dummy is in one header a provider: `x-api-key` for Anthropic with an API key, `Authorization: Bearer` for OpenAI. A relay that
  replaces it, and drops the other, needs nothing else.
- P3. **No setting takes a unix socket.** An extension runs in Pi's own process, so one that replaces the process's `fetch` or its
  dispatcher may carry the requests to one; I expect it to work, and it would rest on Pi's insides.
- P4. In seatbelt as the node makes it today (egress open, loopback closed) the loopback proxy is out of reach and the turn fails.
- P5. In seatbelt with egress denied but for one loopback port, which is ADR-0105's `allowlist`, that port can be the proxy itself, or Pi
  reaches it through the profile's proxy.
- P6. A session on the host reaches every other session's loopback port: the secret in the path is what keeps them apart, and it can
  be read by whoever reads that session's files or environment.
- P7. An answer of the relay's own reads well: a 403 for an account that is not there ends the turn with its text, a 502 is tried again.
- P8. The answer's `request-id` is nowhere in Pi's records, so ADR-0092's exact charge is not to be had by it.

## Plan
The stand-in model of [[EXP-20261225-eza01j]] behind a proxy that is made as the node's is (`crates/node/src/claude_api.rs`): it lets
through a list of paths, takes the credential out and puts another in, and streams the answer. The stand-in refuses the dummy and says
what credential it was given, so a turn that ends well has gone through. Anthropic's and OpenAI's protocols, both of Pi's
own built-in providers. Then the same from inside `box` of `spikes/33-confinement`, which makes mxc's request as the node does.

## Success criteria
The plan's: if only loopback works, Pi runs on the host only until phase F's proxy gives a sandbox a way, and phase E is met on the host.
If no route works, Pi's sessions hold a key from the node's environment, and the account model has to say so.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
