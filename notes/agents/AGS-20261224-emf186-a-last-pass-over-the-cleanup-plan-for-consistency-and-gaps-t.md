---
id: AGS-20261224-emf186
type: agent_session
schema_version: 1
title: A last pass over the cleanup plan for consistency and gaps, then its pre-review and the answers to its threads
model: claude-fable-5-2
harness: claude-code
session_id: bd1385b0-c619-4967-b388-be6e5c765067
host: rogue
started: 2026-12-24T13:19+00:00
active: null              # last activity; `yajna log` moves it
finished: 2026-12-24T14:06+00:00
created_entities: []
edited_entities: []
outcome: done
created: 2026-12-24
author: agent:claude
---

## Task

The owner asked for a last pass over `docs/cleanup-plan.md`, that it makes sense, is
consistent and leaves no gap for the implementing agent, then a yajna pre-review of
[[REV-20261224-4j2z5e]] and answers to the threads it opens.

## What happened

- Read the whole plan end to end and changed, in the working tree:
  - what ships when: phase A breaks nothing and is released by itself; the cut-over is B, C
    and D; E and F ship after it as they land; H needs only A4 (section 13, section 0.1);
  - a session's id stays the same across restarts: the node keeps its ids, the hub holds
    `(node, harness, the harness's id)` unique, and the cut-over's migration gives each
    recorded session one (section 4, rule 1); the id arrives with node v2 in phase B;
  - a fact names the record it was read from, so a fork's point among items is a point among
    records (3.2, 3.4);
  - control v1's session stream carries v2 events from phase B, so B can be finished and
    tested before C;
  - the local socket is a proxy on the node's own channel, and carries a caller's own bearer;
  - the token files are still read by the cut-over's release; the tailnet key in an invite is
    one the hub is given to hand out;
  - `Client`, not `Device`, for a person's device, as the Cedar schema has it;
  - smaller: the ADRs amended, `saarthi why`, `Caps.fork`, the git remote in a session's
    state, the Gradle wrapper dropped from H, phase G's files in `android/`.
- Decided without asking: the release grouping above, which keeps the owner's one cut-over
  for what breaks and lets phase A's fixes (the fork's among them) reach the fleet first.
- The pre-review, by a fresh reader as `agent:claude-reviewer`, on the working tree since
  nothing is committed (threads anchored `@ work`, answered with `review reply`, as `address`
  needs a commit): three passes, 23 threads, all resolved by the reviewer. It found no wrong
  claim about today's code. What it changed in the plan:
  - the turn invariant rested on a position the Stop hook does not carry; it is now marked
    inferred, with EXP-B3 before the protos;
  - `seq` is defined (the hub's, per session), every fact is an upsert, and a client hands
    back a cursor;
  - a fork that inherits is decided before the tables, with EXP-B4, and says what it holds
    through (a parent deleted or thinned, lines sent again, a fork made offline);
  - the move from the v1 log is its own migration, `migrate-v1`, with EXP-B1 comparing more
    than items;
  - the cut-over is planned as one sitting, with what a node does at its first start, a
    rehearsal that cannot disturb the live node, and a way back;
  - the accounts table and the name `account` move into the cut-over, so E and F only add;
  - the machine's socket goes on the sandbox's deny list when it is made; a hook socket per
    sandboxed session replaces the key; the first credential comes from the hub's own
    machine;
  - phase A's stopgap for a fork no longer looks for a turn's end; its done-when names each
    check; ADRs for A3, A7, A9, G1 and H; a rule for work in other repositories; G in two
    halves; predictions for EXP-E3, F4, F5, I1 and A2's large case.
- Left for the owner, as the reviewer also lists: who the machine's socket lets in (5.3);
  the token files' removal one release after the cut-over (section 13); the agent going on
  without waiting for a push or a deploy (0.1).
- The plan names 16 experiments now. Nothing was run; nothing is committed.

