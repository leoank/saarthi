---
id: EXP-20261228-23xen5
type: experiment
schema_version: 1
title: Which models Pi says it has under a person's own login
asks: Which models Pi says it has under a person's own login                # what it asks; with found:, its line in lists
found: "all that a list needs (draft): each model with its context and levels, and the one that is taken when none is named, in 0.2 s; not whether its server is there"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261227-ta95ky, EXP-20261228-058fy4]
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: [harness]
---

## Question
The owner started Pi from the phone without naming a model, and nothing answered: Pi took the first that its configuration has (`lmstudio/…`, where nothing listens), and the phone's list was Claude's. "I don't see the qwen model in the model list. It's showing me some lmstudio model" (2026-12-28). A node could ask Pi which models it has.
Does its RPC say all that a list to pick from needs, which one it takes when none is named, and does asking cost or change anything?

## Hypothesis and predictions
Written before anything was run, after reading Pi 1.11.0's `docs/rpc-commands.md`.
- P1. `get_available_models` over `pi --mode rpc --no-session --no-extensions` lists the models of providers that have a login or a key, those of `models.json` among them, each with provider, id, name, context and its map of thinking levels.
- P2. `get_state` in the same process names the model that a start without one takes: the default of Pi's settings where that has one, else the first.
- P3. A change in `models.json` is there in the next process, and only there.
- P4. **The answer has what is nobody's to see**: the address of a provider, and headers with a key. So the node passes named fields on and nothing else.
- P5. It answers within 3 s of its start here, writes no session, and asks no provider anything.
- P6. Of a model whose server is not there it says nothing: it is listed as any other.
- P7. Which levels a model takes can be worked out from `reasoning` and `thinkingLevelMap`, as `get_available_thinking_levels` says them for the one that is selected.
- P8. With no login and no `models.json` the list is empty, and `get_state` has no model.

## Plan
`spikes/50-pi-models/`: the real Pi, confined and with a home of its own as in `spikes/49-own-model`; made-up keys; a guard that writes down what would leave.

## Success criteria
P1, P2 and P5 hold: the node asks Pi when somebody opens the list. P7 decides whether the levels come with it.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261228-23yffm]], with the real Pi 1.11.0 and made-up keys: 8 of 9 checks.

| | |
|---|---|
| P1 | Holds. |
| P2 | Holds: the first of the list, or the settings' own; with three keys it was `anthropic/claude-opus-5-5`, by Pi's own order. |
| P3 | Holds: a change is there in the next process alone. |
| P4 | Holds for the address of each provider; the key and the headers were not in the answer. Named fields alone go on. |
| P5 | Holds: 0.2 s from its start to both answers, no session, nobody asked. It leaves a file of its own catalogue in its directory, as each start does. |
| P6 | Holds: nothing says that nobody listens at a server. |
| P7 | Holds, for a model of one's own and for each seventh of the providers': a level is there unless the map has `null` for it, and `xhigh` and `max` only where the map has them. |
| P8 | **Fails in its second half**: with nothing there `get_state` names a model `unknown` of a provider `unknown`, and not none. |

**What it means.** The node can ask Pi each time that somebody opens the list. What a start without a model takes is known beforehand, and can be shown.
