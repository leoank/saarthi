---
id: AGS-20261226-7b5mwh
type: agent_session
schema_version: 1
title: "C10: quotas on an account for a project, a label or a client"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-26T06:41+00:00
active: 2026-12-26T07:54+00:00
finished: 2026-12-26T07:54+00:00
created_entities: [EXP-20261226-7e2y5h, RUN-20261226-7ec8ya, RUN-20261226-8h2aqt]
edited_entities: []
outcome: done
created: 2026-12-26
author: agent:claude
---

## Task
From the coordinator ([[PHS-20261224-fy1g33]], C10): the ADR of quotas on accounts, the hub's count and refusal, control v2 and `ctl`, and what each screen has to say, for another agent to draw.

## What happened
- ADR-0111, proposed. The owner answered its four questions the same day; their words are in it.
- I had meant to ask Anthropic for uncompressed answers of every account. [[EXP-20261216-jz81e0]] had them as gzip, and the coordinator narrowed it: only accounts with a quota are read, and the hub undoes the gzip of a copy.
- How long claude waits for a first byte was foretold as ten minutes and is three ([[EXP-20261226-7e2y5h]]). That gave the second request the first one's place, and the hub the last word before claude blames the network.
- The owner takes turns only "as long as the session shows that it's waiting". At a terminal nothing showed it, until claude's own title turned out to be set anew every second.
- Random stories (`quota_stories.rs`) found two faults that the tests by hand had not: an answer cut while it was first written down was counted twice by the next hub, and one cut while it was last written lost its end.
- A test by hand found another: sessions did not take turns, as one session's second request moved up into the place of its first.
- Chosen without asking: the order in the line (sessions in turn, oldest first), the hold of 0.1 points of a week and 0.5 of five hours for an answer under way, two minutes until a hung one holds nothing, nine and a half minutes at most in the line, `ManageQuotas` for admins alone.
