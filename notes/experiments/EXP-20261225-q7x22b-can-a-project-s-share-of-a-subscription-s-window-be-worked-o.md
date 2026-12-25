---
id: EXP-20261225-q7x22b
type: experiment
schema_version: 1
title: Can a project's share of a subscription's window be worked out from its tokens
asks: "whether the rise of an account's 5-hour and 7-day windows follows the tokens used meanwhile, well enough that a quota for a project or a client can be a share of the subscription"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: planned           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [usage, quotas]
---

## Question
The owner wants quotas (docs/cleanup-plan.md, phase C item 10) as a percentage of the subscription. Anthropic says one number for each window of an account, for everybody who uses it together. Is what a project or
a client used of it to be worked out from the tokens in the record: does a window rise with a weighted sum of the tokens, with which weights, and how wrong is it for a project and a week?

## Hypothesis and predictions
Written before any reading was compared with a token; that the readings are there, of one machine and 9,709, was known.
- P1. Between two readings of one 7-day window its rise follows the worth of the tokens at list prices (by model version, cache reads at theirs): correlation over days at least 0.9, and better than the sum of raw tokens or of output tokens.
- P2. One percent of a window costs the same from week to week within 25%, on the weeks held out.
- P3. A 5-hour window rises six to twelve times as fast as the 7-day one for the same work.
- P4. Some of the rise, 5 to 30%, has no usage of ours beside it: the account is used elsewhere, or a session was not recorded.
- P5. A project's share as (its worth / the account's worth in the window) times the window's reading is within 3 points of the week of what a learnt price of a percent gives, for a project that used at least 5 points.
- P6. Readings are whole percents, so a single step of a small project cannot be seen; over a day it can.

## Plan
On the copy of the hub's record on ghost001 (read only, nice 19), numbers alone out of it, projects, machines and sessions as letters. `usage.*` of `health` are a machine's readings with their age, `rate_limit` events those of later sessions; `usage_messages`
the tokens with model and time, each message once over forks; the lists by version as in `crates/proto/src/prices.rs`, cache writes at the 5-minute price as that record does not tell them apart. A window is told by its reset time. Weeks to learn on are the odd
ones, to test on the even ones. Which account a machine's own login is, the record does not say: sessions under the hub's accounts are kept apart by `answer_accounts` and `claude_token`.

## Success criteria
A share is good enough for a quota when, on the weeks held out, a week's reading is foretold within 15% of itself, or when the first way (share of worth times the reading) needs no foretelling and P4's part is under 15%.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
Open.
