---
id: EXP-20261225-fwr6fy
type: experiment
schema_version: 1
title: "Does Cedar hold sessions and apps as principals, each to no more than whom it acts for"
asks: "whether Cedar as the hub uses it can hold a session to itself and those it started, and an app and a session to no more than the person they act for"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261126-f3e5a9]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [identity]
---

## Question
ADR-0110 makes apps and sessions principals. A session may see and steer those it started, and those that they started; an app what it was granted; and neither more than the person it acts for may do now. Can the
schema say that in strict mode, and what does it cost where a decision is asked for each row and act (`can`, ADR-0103)?

## Hypothesis and predictions
Written before the schema was changed.
- P1. `Session` can be principal and resource at once, and be *in* the session that started it: `resource in principal` is then the session itself and all below it, at any depth.
- P2. "No more than whom it acts for" cannot be said by one request, since a policy knows one principal. Asked as one request for each in the chain (session, app, person), all of which must be allowed, it holds, also for a
  `forbid` that somebody writes later for the person alone.
- P3. That a session starts another only in its own profile, mode and account, and at most so many, can be said in the policy: the session has them as attributes, and the start's numbers come in the context.
- P4. The hub's policies of today go on to decide as they do. Those of apps match nothing but what they were written for.
- P5. A decision stays under 30 µs with 10,000 sessions, 100 of them in one tree 20 deep; three of them under 90 µs.

## Plan
`spikes/37-identity/cedar`: the hub's `saarthi.cedarschema` and `default.cedar` as they are at this commit, with the changes of ADR-0110 beside them, and a table of cases: who, what, on which, allowed or not, and by the chain.
A timing of `can` for a page of 50 sessions with 13 acts, for a client, an app and a session.

## Success criteria
P1 to P4. If P2's chain costs more than 50 ms for a page, the lists need another way.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
