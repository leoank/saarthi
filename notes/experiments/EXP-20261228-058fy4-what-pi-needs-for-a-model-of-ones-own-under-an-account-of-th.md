---
id: EXP-20261228-058fy4
type: experiment
schema_version: 1
title: What Pi needs for a model of one's own under an account of the hub's
asks: "What does Pi have to be given, and what does the relay have to know, for a server that speaks OpenAI's completions to work under an account of the hub's, where Pi's own models.json is not there or says otherwise?"                # what it asks; with found:, its line in lists
found: "it works (draft): the extension makes the server known to Pi, requests go by a mark over the socket whatever the person's models.json says, one call, a use that is read as Pi counts; the names of models have to be held against a list by us"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261227-ta95ky, EXP-20261226-rxf7fd]
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness, accounts]
---

## Question
[[EXP-20261227-ta95ky]] had Pi go well with the owner's own model on the host, and not start in a sandbox: Pi's `models.json` is not there, and its address is this machine's. The model is to be an account of the hub's.
[[EXP-20261226-rxf7fd]] tried the way (an extension whose `fetch` goes over the node's socket) for three providers that Pi knows by itself. A server of one's own Pi does not know. Open are: whether our extension can make it known; what
happens where the person's `models.json` has a provider of the same name, with another address and their key; how its answers say what they used; and what a refusal has to look like.

## Hypothesis and predictions
Written before anything was run, after reading Pi 1.11.0's `docs/custom-provider.md`, `docs/models.md` and [[EXP-20261226-rxf7fd]].
- P1. `pi.registerProvider(name, {api: "openai-completions", baseUrl, apiKey, models})` in the extension is enough: without `models.json` and without a login Pi starts on `--model qwen/qwen4-35b-a3b` and a turn goes over the socket, with the dummy and never the key.
- P2. **The person's `models.json` wins over the extension** for a provider of the same name (the docs say so of one form of registration): the request is then made for their address with their key. Sent by a mark that the extension's handler sets, and not by its host, it goes over the socket all the same, and their key does not leave Pi. What I am least sure of.
- P3. The call is `POST /v1/chat/completions` and nothing else. With `stream_options.include_usage` the last piece has the use, the cached tokens in the input; some ten lines read it as Pi counts.
- P4. Of an answer that is cut nothing is known but its letters, as with OpenAI's other protocol.
- P5. The hub's refusal in OpenAI's shape of an error (402) ends the turn after one request with the hub's words. A 503, as the owner's server gives when no GPU is free, is asked again some times.
- P6. `thinkingLevelMap` decides what `reasoning_effort` says; a level that is `null` there is not sent, and Pi goes to one that there is.
- P7. A model that is not in the list that was registered is refused by Pi at the start, or taken under the provider as it is; whichever, no other provider is asked.
- P8. A provider of the person's own beside it, chosen in the middle, is refused by the extension's `fetch`.

## Plan
`spikes/49-own-model/`: the real Pi 1.11.0 from the flake in RPC mode, confined and with a home of its own as in `spikes/35-pi`; a stand-in that speaks completions as vLLM does, and misbehaves by the last word of its prompt; the relay of `spikes/45-providers` with one more row; the extension.
No real model and no real key.

## Success criteria
P1 holds and P2 is harmless one way or the other: E4 is built so. P3 decides whether a quota counts tokens there.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261228-06ew2p]], with the real Pi 1.11.0, a stand-in for the server and no real key: 16 of 16 checks.

| | |
|---|---|
| P1 | Holds. The extension's `registerProvider` is enough: no `models.json`, no login, no `--api-key`. Pi then offers the models of this provider alone. |
| P2 | Holds in what matters: with a `models.json` that has the same name with another address, key and list, the request goes over the socket with the dummy, because it goes by a mark and not by its host. A header that the person had set for that provider was not looked for in what the relay was sent, so the relay has to let through named headers alone. |
| P3 | Holds: one call, `POST /v1/chat/completions`, and the use in the last piece, read as Pi counts. |
| P4 | Holds: nothing but its letters, and Pi asks four times in all. |
| P5 | Holds for 402, 403 and 429: one request, the hub's words. A 503 of the server's is asked four times, and then its words are the turn's. |
| P6 | Holds: `off` is sent as `none`; `medium`, which the server has not, becomes `high`, and Pi says so. |
| P7 | **A name that is not in the list is sent to the server as it is** when the provider is written before it, and Pi ends at once when it is not. So the hub or the node has to hold the name against the list. |
| P8 | Holds. |

**What it means.** An account at a server of one's own needs from the hub, beside the relay: the provider's name and, of each model, its id, its context, its longest answer, whether it takes pictures, and its levels of thinking. No list of a server's has all of that, so it is written where its address is.
