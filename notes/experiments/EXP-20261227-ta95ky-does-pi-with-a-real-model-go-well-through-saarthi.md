---
id: EXP-20261227-ta95ky
type: experiment
schema_version: 1
title: Does Pi with a real model go well through saarthi
asks: "Pi was only ever tried with a stand-in for a model: does a real one hold, refuse, stop, resume, fork and count through a released hub and node?"                # what it asks; with found:, its line in lists
found: "yes (draft): held, refused, stopped, resumed, forked and counted as built; not in a sandbox, where neither the provider nor its address is known"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-eza01j]
created: 2026-12-27
author: agent:claude
review: pending
protocols: []
materials: []
tags: []
---

## Question
[[EXP-20261225-eza01j]] and all that was built on it had a stand-in for the model. The owner has set up Pi 1.11.0 on spirit with a model of their own,
`qwen/qwen4-35b-a3b`, over the OpenAI way of completions at a port of that machine. The hub and the node are the released 0.31.0. Does what was built hold with it?

## Hypothesis and predictions
Written before the first session.
- P1. The first call of `bash` is held (exit code 7), with the command whole; after *allow* it runs and the turn ends with `done` and a reply that says what the file has.
- P2. A refusal with words reaches the model: `b.txt` is not there, and the reply speaks of the refusal. **What I am least sure of**: a small model may try the same again, by `write`.
- P3. An interrupt while it writes ends the turn within 5 s, as *interrupted*, and the session takes the next prompt.
- P4. After `kill` and `resume` it knows what was asked first, though its thinking was in the conversation; the provider refuses nothing that is sent back.
- P5. A fork knows both files, and the parent has no turn more.
- P6. The tokens stand under the model's name in `stats`, input and output above none; the worth is none or 0, as nobody has a price for it.
- P7. `effort` is said as one that Pi has for this model (`low`, `high`, `xhigh`), and *medium*, which is the default in Pi's settings and `null` in the model's map, breaks nothing.
- P8. In the profile `sandbox` it does not work: the model is at `127.0.0.1` of the machine, which is closed to every sandbox (ADR-0105, the rules of egress), even while the list is only watched. The start or the first turn says so in words that a person understands.

## Plan
1. `spikes/47-pi-real/trial.sh spirit qwen/qwen4-35b-a3b '~/workspace/pi-trial'`, on the host.
2. The same first turn under `--profile sandbox`.
Sessions, a folder and a label (`trial=pi`) of its own; each session is ended by the script.

## Success criteria
P1 to P5 hold: Pi can be offered to the owner for work. P8 failing in the predicted way is a gap to be closed by a decision, and not a fault.

## Runs
[[RUN-20261228-006wpr]], with what each step gave.

## Conclusion
*A draft, for the owner to approve.* P1 to P5 hold, so Pi can be offered for work on the host with a model of one's own. P2's doubt did not come true: the model tried nothing else. P6 holds. P7: `medium` was never asked for; the session ran at `high`, and says so.

P8 holds in that it does not work, and fails in the words: what is said is Pi's own, of providers and a login, and nobody would think of the sandbox. Behind it is a second wall, the machine's own address, that no list may open.

Two things follow:
- **A model of one's own has to be an account of the hub's** to be there in a sandbox and on every machine: the relay is the way out that a sandbox has. ADR-0108 has Anthropic, OpenAI and Google; it needs a fourth kind, a server that speaks OpenAI's completions at an address that the owner gives (E4). Until then a start of Pi in a sandbox should say why it cannot be.
- **A session whose model has not answered for a while should say so**, whichever agent it is.
