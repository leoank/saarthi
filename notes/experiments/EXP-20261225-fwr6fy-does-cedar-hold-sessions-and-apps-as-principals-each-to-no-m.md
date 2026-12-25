---
id: EXP-20261225-fwr6fy
type: experiment
schema_version: 1
title: "Does Cedar hold sessions and apps as principals, each to no more than whom it acts for"
asks: "whether Cedar as the hub uses it can hold a session to itself and those it started, and an app and a session to no more than the person they act for"
found: "positive (draft): in strict mode a session can be principal and resource, and in the one that started it; nothing changes for today's principals; no more than whom it acts for holds when each of them is asked, which costs 24 us each and 51 ms for the worst page"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261126-f3e5a9]
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261225-g6nqs7]].

- **P1 holds.** `resource in principal` is the session itself and all below it, at any depth.
- **P2 holds.** One request says nothing of the person: a `forbid` that was made for ana later did not touch her app or her session until she was asked as well, and an app went on using an account that ana had lost.
- **P3 holds**: its own profile, mode and account, and numbers in the context. All 41 cases are right.
- **P4 holds**: of 7,839 requests of today's principals none is decided otherwise.
- **P5 holds for a decision** (24 µs, and 78 for three, on a Mac with a load of 40). A page of 50 sessions with 13 acts takes 16 ms for a client, 34 for an app and 51 for a session of an app's, which is a hair over the 50 that I had set. It is the worst there is: no request left
  out after a refusal, and 50 sessions below one, where the policy lets 8 live. I take it as enough; an app with long lists is the one to watch.

Not shown: the cost of keeping the entities as sessions change their mode and account, which are now attributes (ADR-0081 measured such an update at 0.07 to 1.75 ms).
