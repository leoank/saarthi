---
id: AGS-20261207-mn2396
type: agent_session
schema_version: 1
title: Record the owner's admin-page run on their devices, and let HEAD through the admin page's origin check
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T18:48+00:00
finished: 2026-12-07T18:49+00:00
created_entities: [RUN-20261207-mn5nt2]
edited_entities: [EXP-20261127-1gz93p]
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task
The owner ran the admin page on their own hub, Mac and phone from the checklist given to
them, and reported back. Record it on [[EXP-20261127-1gz93p]], and fix what it found: the
page's origin check refused a HEAD (`curl -I`), which carries no `Origin`.

## What happened
- [[RUN-20261207-mn5nt2]] records the owner's report, with the tailnet's name and the
  certificate service's details left out of this public repo; `run.sh` does the machine's
  part. The experiment is concluded positive as a draft, `review: pending`, for the owner.
- `same_origin` in `crates/hub/src/admin/mod.rs` now lets HEAD through like GET; the admin
  test sends one. Decided without asking: fixed rather than only changing the checklist,
  since a HEAD changes nothing and `curl -I` is the natural check.
- `notes/README.md` listed the experiment twice; the two lines are now one, with its outcome.
