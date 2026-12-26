---
id: EXP-20261226-rxf7fd
type: experiment
schema_version: 1
title: What a relay for Anthropic's, OpenAI's and Google's keys has to know so that Pi works under a hub account and no key gets out
asks: What does the hub's relay have to know of Anthropic's, OpenAI's and Google's API for Pi to work under an account of the hub's, to count what was used, and to let no key out, by any of the ways in which a provider's answer could carry it
found: "it works for all three over the unix socket (draft); three readers of some lines count as Pi does; the key comes back by a provider's 401 unless the hub uses words of its own, and another provider's model spends the person's own login unless the extension's fetch refuses it; a cost of Pi's is made up for a model that it does not know"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive          # null | positive | negative | inconclusive | infra
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261226-s0d12a]], with the real Pi 1.11.0 and stand-ins for the providers.

| | |
|---|---|
| P1 | Holds for all three: the account's key and no other at the provider, no login of the person's own out of Pi. |
| P2 | Holds: `POST /v1beta/models/<id>:streamGenerateContent?alt=sse`, the key in `x-goog-api-key`. |
| P3 | Holds. The second request has one message and `thread: continue`. With another account's key the stand-in did not find the thread, and Pi began a new one with all five by itself. That the real API says it in these words is Pi's source's word. |
| P4 | Holds: about ten lines a shape, equal to Pi's count in each part. **Google does not say what was written to its cache**, so that part counts as fresh input, for Pi too. |
| P5 | Holds: Anthropic's input and Google's use are known; **of OpenAI's nothing** but some 100 letters. Pi asks for a cut answer three times more, and each is paid for. |
| P6 | Holds. As it is, a 401 brings the key into Pi's stream and its session file, whole or in the part that a provider shows, and so does an error in a stream. A header does not reach the file, and the relay lets few through anyway. With the hub's words for a 401, 403 and a redirect, and the key covered wherever else it stands: nowhere, in 18 of 18. |
| P7 | The danger holds: **the request goes out with the person's own login.** The way against it was wrong: a handler that throws stops nothing. Marked by the handler and refused by the extension's `fetch`, it does not leave, the turn ends with our words, and back at the account's models the session goes on. |
| P8 | **Fails for a model that Pi does not know**: it takes another model's price and says a cost as if it knew. Pi's list of models tells which it knows. |
| P9 | Holds: one call a provider. All 14 others were refused, among them a stored answer by its id, files and batches. |
| P10 | Holds: `max_output_tokens` is left out. |
| P11 | Holds, for 402, 403 and 429 alike: one request, 0.2 s, the hub's words. |

**Not foreseen**: Pi without a login of the person's own starts no turn, whatever the extension sends. `--api-key` with the dummy lets it, for every model of that provider, and goes before a login that is there, so a ChatGPT login in `auth.json` changes nothing either. The dummy in the arguments is no secret.

**What it means.** E4 can be built as ADR-0108 has it, with what is amended there. A quota on an account of these counts tokens as for Claude; for an answer of OpenAI's that was cut it goes by the letters, as it does already for one of Claude's that was cut before its end.

### What only a key can say
- That each provider takes what comes, and the form of its real 401, 402 and 429; whether OpenAI's or Google's answers have anything of the account in a header that is let through.
- The lists of models: `provider.py` has them from memory. How to leave out those that cannot talk, above all at OpenAI, whose list says of each its id, its date and its owner alone.
- Anthropic's own words for a thread that is another key's.
- What a cut answer costs at each.
