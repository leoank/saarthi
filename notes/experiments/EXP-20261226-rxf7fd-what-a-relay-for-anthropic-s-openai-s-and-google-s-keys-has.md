---
id: EXP-20261226-rxf7fd
type: experiment
schema_version: 1
title: What a relay for Anthropic's, OpenAI's and Google's keys has to know so that Pi works under a hub account and no key gets out
asks: What does the hub's relay have to know of Anthropic's, OpenAI's and Google's API for Pi to work under an account of the hub's, to count what was used, and to let no key out, by any of the ways in which a provider's answer could carry it
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active              # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-eza3h0, EXP-20261225-eza01j, EXP-20261225-qemdsq]
created: 2026-12-26
author: agent:claude
protocols: []
materials: []
tags: [harness, accounts]
---

## Question
ADR-0108 decided how accounts of several providers go through the hub, on two experiments with stand-ins. Before the relay is built (E4 of the plan) these are open: Google's protocol was never sent through; how an answer says what it used, for a quota, by
each provider's own shape; what an answer cut in the middle leaves known; whether a provider's answer can carry the account's key back to the session, and into its records; what happens when a session under one provider's account is told to use another's model; and how
the hub's own refusal has to look to end a turn at once, as a 402 does for Claude Code ([[EXP-20261225-qemdsq]]). There is no real key: what only a provider can answer stays open.

## Hypothesis and predictions
Written before anything was run, after reading the source of Pi 1.11.0's clients.
- P1. **All three work over the unix socket** by an extension that leaves Pi's addresses as they are and sends what goes to the provider's own host there instead. The provider has the account's key and no other; a login of the person's own, in `auth.json`, does not leave Pi.
- P2. Google's key goes in `x-goog-api-key` and not in the address, and its answers stream as the others do.
- P3. With its address kept, Pi uses Anthropic's message threads: from the second request of a session on it sends only what is new. The relay needs nothing for it. When the account changes, the thread is not found, and Pi begins a new one by itself.
- P4. A reader of some lines for each shape agrees with Pi's own count, answer by answer. Read as Claude's are, the numbers would be wrong: OpenAI's input has the cached tokens in it, Google's output lacks the thinking.
- P5. Of an answer that is cut, Anthropic's says its input at the start and Google's its use with each piece; **OpenAI's says nothing before its end**, so there the letters are all there is to go by.
- P6. **A provider's refusal can carry the key.** OpenAI's 401 is known to repeat part of it. Passed on as it is, it stands in Pi's stream and in the session's file, and so on the hub's record. With the hub's own words for a 401 and a 403, and an answer that has the key anywhere stopped, it is in neither, nor in any log.
- P7. Told in the middle to use another provider's model, Pi sends that request to the other provider with the person's own login: it would spend their money past the account. The extension can refuse it by throwing, and the turn ends with its words.
- P8. Pi says a cost for each answer of a model that it knows, and none for one that it does not. It starts with an id that it does not know.
- P9. It asks for `POST` on one path a provider and nothing else, so the relay can let through exact calls: `/v1/` whole would let a session read files and stored answers of everybody who uses the key.
- P10. OpenAI's dummy has to begin with `sk-`: any other key at OpenAI's own address Pi takes for a ChatGPT login, and leaves fields out.
- P11. A 402 with the provider's own shape of an error ends the turn after one request, with the hub's words, at all three.

## Plan
The real Pi, from the flake, in RPC mode, with a home and a config directory of its own; `spikes/45-providers/`: a stand-in for the three providers that answers in their shapes and misbehaves when its prompt says so; a relay that is node and hub in one, made by the amended table; the extension.
A second extension, loaded before it, takes the place of `fetch` and refuses and writes down whatever would leave the machine, so nothing does. One run, an arm for each prediction. Made-up keys that are looked for afterwards in everything that Pi wrote or said and in the relay's log.

## Success criteria
P1, P6 and P7 hold or can be made to hold, or E4 is not built this way. P4 decides whether a quota on such an account counts tokens or is refused. What a stand-in cannot answer is listed, with the check to make once there is a key.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
