---
id: EXP-20261225-eza3h0
type: experiment
schema_version: 1
title: Can Pi be sent through the node's proxy with a dummy key
asks: "can Pi's requests go through a proxy of the node's with a dummy key, by loopback or a unix socket, on the host and in seatbelt?"
found: "yes (draft): over loopback on the host by a setting, and over a unix socket everywhere by an extension of 20 lines, so a sandboxed Pi works today; the person's own login goes before the dummy unless the extension writes the header; the relay must know two headers"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261110-g5mh89, EXP-20261114-d82rcz, EXP-20261225-bey2yb]
created: 2026-12-25
author: agent:claude
review: pending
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
One run, with the arms of the plan. Listed from its `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-fcefnb]]. The proxy was made after the node's; the hub's
relay was not in it, and the model was a stand-in that refuses the dummy.

| | |
|---|---|
| P1 | Holds, for Anthropic's messages and OpenAI's responses, with all of the provider's models as they are. No request went elsewhere, with `PI_OFFLINE` or without. |
| P2 | Holds: `x-api-key` for Anthropic, `Authorization: Bearer` for OpenAI, one header each. |
| P3 | Holds: no setting, and **an extension that replaces `fetch` carries the requests over a unix socket**, streamed, with an abort going through. It rests on Pi's clients calling the global `fetch` for each request. |
| P4 | Holds over loopback: refused by seatbelt. **By the unix socket the same session works, with the network open and with none.** |
| P5 | Holds, not as it was meant: mxc names the port as the proxy for everything, and Pi then asks that port for a tunnel to itself. It works when those variables are taken out of its environment, or by the unix socket, which needs neither. `NO_PROXY` did not help. |
| P6 | Holds: 403 without the secret. |
| P7 | Holds: a 403 ends the turn with the relay's words; a 502 is tried three more times. |
| P8 | Holds. An extension can keep the `request-id` beside the answer's own id, so ADR-0092's exact charge can be had. |

**What this decides.** `Harness::api_env` keeps its unix socket: neither the plan's fallback (Pi on the host alone) nor the worst case (a key in the node's
environment) is needed. The extension that has the gate has the route too.

**Found besides.** A login of the person's own (`~/.pi/agent/auth.json`) is sent in the dummy's place, even when the extension gives the provider a key; `--api-key`
wins, for the first provider alone. The proxy takes it out, as it does today, and nothing is spent on it, but the node has then been handed it. **An extension that writes the header itself
(`before_provider_headers`) wins over both**, and the login never leaves Pi.

### What is left to repeat with a key
Whether a real provider takes what Pi sends once the credential is replaced, above all OpenAI's own (a WebSocket, which Pi may use for some models, would not go through
`fetch`), and which of a real answer's headers tell of limits. `proxy.py` with the key in `REAL` and the provider's host for `up`, then `routes.py` as it is; or, once item 4 of the
phase is built, a session under the account. Not tried either: Google's protocol through Pi, and the sandbox on Linux.
