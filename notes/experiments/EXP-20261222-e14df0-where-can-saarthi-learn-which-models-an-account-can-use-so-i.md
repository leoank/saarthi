---
id: EXP-20261222-e14df0
type: experiment
schema_version: 1
title: "Where can saarthi learn which models an account can use, so its pickers offer a new model without a release: the Models API with the account's token, Claude Code's list_models, or a full model id passed through?"
asks: "Where can saarthi learn which models an account can use, so its pickers offer a new model without a release: the Models API with the account's token, Claude Code's list_models, or a full model id passed through?"                # what it asks; with found:, its line in lists
found: 'the Models API answers to each account''s token through the hub''s relay with every model, its name, line and efforts: the list''s source; full ids work everywhere, and a typed /model needs its confirmation and saves the default'
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-22
author: agent:claude
protocols: []
materials: []
tags: []
review: approved
approval: {by: ank, on: 2026-12-24}
---

## Question
The app's and the TUI's model pickers offer Claude Code's aliases only (fable, opus,
sonnet, haiku), and Claude Code resolves an alias to the newest model its own version
knows. On 2026-12-21 Anthropic released Claude Opus 5.6 and Sonnet 5.6; from saarthi they
cannot be named. Where can a node or the hub learn which models an account can use, with
names to show and the efforts each takes, so the pickers follow new models without a
saarthi release? And does a session take a full model id that way?

Candidates: the Models API (`GET /v1/models`) with an account's token, as the hub's relay
holds them (ADR-0051); Claude Code's `list_models` control request
([[EXP-20261118-298ryc]]); a full id passed to `--model`, `set_model` or `/model`.

## Hypothesis and predictions
- H1: `GET /v1/models` answers to an account's `claude setup-token` token (Bearer, with
  the OAuth beta header) with the models that account can use, Opus 5.6 and Sonnet 5.6
  among them, each with a display name and its capabilities (effort levels).
  If true, the hub can keep a list per account and serve it to the pickers; if it
  refuses the token, the list has to come from Claude Code.
- H2: Claude Code's `list_models` lists what the installed version knows: on 2.1.354
  (if older than the release) no 5.6 model, and the `opus` alias resolves to Opus 5.5.
- H3: a full id (`claude-opus-5-6`) works as `--model` at spawn, through `set_model` in
  a headless session and as `/model claude-opus-5-6` typed into a terminal session,
  whatever `list_models` says; the reply's transcript line names that model.

## Plan
1. RUN A: with one account's token from the node's store (read into the script's
   environment, never printed), call `GET /v1/models` directly and through the hub's
   relay; record ids, display names and capability fields.
2. RUN B: a `claude -p` stream-json session: `list_models`, then `set_model` to
   `claude-opus-5-6` and one short turn; and `claude -p --model claude-sonnet-5-6` with
   one turn; record what each answers and the transcript's `message.model`.
3. RUN C: the same full id typed as `/model claude-opus-5-6` into a `saarthi run`
   session, one turn, the transcript's model read back.

## Success criteria
Each hypothesis decided on the real API and the installed Claude Code; the turns are a
few short ones on the account named in the run.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft by agent:claude, for the owner to approve.

H1 holds ([[RUN-20261222-e1g04a]]): `GET /v1/models` through the hub's relay answers to
both of the hub's accounts, with or without the OAuth beta header, with every model the
account can use (16, Opus 5.6 and Sonnet 5.6 among them), each with a display name, its
line (`opus`, `sonnet`, `haiku`, `fable`), its lifecycle and the effort levels it takes;
it costs no tokens. So the hub can keep a list per account and the pickers can follow it.

H2 is false on this machine, and does not matter ([[RUN-20261222-e1gcwz]]): Claude Code
2.1.354 already knows the 5.6 models (its aliases resolve to them), but `list_models`
gives only its own short list, one entry per line, and depends on the version each machine
runs; the Models API is the better source.

H3 holds, with two findings ([[RUN-20261222-e1gcwz]], [[RUN-20261222-e5n60a]],
[[RUN-20261222-ebmn40]]): a full id works as `--model`, through `set_model` and typed as
`/model`. But after a first turn a typed `/model` asks "Switch model?" and waits for an
Enter, so the node's typed `/model` then `/effort` loses the effort today; and Claude Code
saves every typed `/model` as the user's default for new sessions in
`~/.claude/settings.json`. An Enter after a pause confirms the dialog when it opens and
does nothing when it does not, and putting the settings key back leaves the running
session on its new model.

For the project: the hub serves each account's models from the Models API (ADR-0093); the
pickers offer the aliases and every active model with its efforts; the node confirms the
dialog and puts the user's default back.
