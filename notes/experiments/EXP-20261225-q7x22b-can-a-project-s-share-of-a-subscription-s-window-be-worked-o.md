---
id: EXP-20261225-q7x22b
type: experiment
schema_version: 1
title: Can a project's share of a subscription's window be worked out from its tokens
asks: "whether the rise of an account's 5-hour and 7-day windows follows the tokens used meanwhile, well enough that a quota for a project or a client can be a share of the subscription"
found: "positive (draft): a share of the subscription can be held, by giving each rise of the account's reading to the sessions that used it meanwhile; not by a learnt price of a percent, and not for an account whose readings are of somebody else's use"
project: PRJ-0001
status: concluded
outcome: positive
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
*A draft, for the owner to approve.* From [[RUN-20261225-q8yf2e]]. One account, 12 windows of five hours and 4 of seven days: enough to choose a way, not to promise its error.

- **P1 holds for the 5-hour window, not shown for the week.** Within a window each step of the reading follows the worth used meanwhile: 0.98 over 37 steps of 3 points or more, by output as well. Over whole windows it is 0.90 for five hours and 0.68 for the four weeks.
- **P2 fails.** What a percent is worth changes: 0.39 to 1.47 dollars in a 5-hour window, 10.94 down to 4.81 in a week. A price learnt on the other windows is off by 3 to 86%. **A quota may not rest on a learnt price.**
- **P3 holds roughly**: 5 to 11 dollars a percent of the week against 0.4 to 1.5 of five hours.
- **P4 cannot be told** of this account: no step was without usage of ours. The other readings, of a machine's own login, rose by up to 84 points with nothing beside them.
- **P5 stands differently**: with no learnt price to compare with, the weights were compared. A project of 5 points or more gets the same share of a week by worth and by output within 1.1 points on average, 3.0 at most; in five hours 2.3 and 8.4.
- **P6 holds**: whole percents only. A quota under some 5 points of a week cannot be held well.

**What follows for the quota.** The hub sees the reading in the headers of every answer it relays, so it need not guess: it gives each rise of the reading to the sessions whose answers came since the last one, by their worth, and a rise with nothing of ours beside it to *elsewhere*.
A project's quota is then points of the account's week (and of its five hours, if wanted). That works for a subscription. An API key has no window, and there it is dollars. Not known yet: how it does with several sessions at once and use elsewhere, which the record of
readings that the hub will keep from now on can show within two weeks.

**Fresh tokens as the measure**, the owner's thought of 2026-12-25, tried after the above and not predicted: the steps follow them nearly as well (0.96 against 0.98 by worth or by output), and a project's points of a week by them differ from those by worth by 1.6 on average and 4.4 at most. But what a percent
of the week holds of them moved from 0.50 to 0.30 million, so a limit in fresh tokens does not say how much of the subscription it is. And 58% of the worth was cache reads: a long session that only reads its cache would hardly count. They are easy to understand and need no reading, so they also serve an API key.
