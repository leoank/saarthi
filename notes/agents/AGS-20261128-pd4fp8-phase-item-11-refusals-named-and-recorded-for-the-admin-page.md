---
id: AGS-20261128-pd4fp8
type: agent_session
schema_version: 1
title: "Phase item 11: refusals named and recorded for the admin page"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-28T20:23+00:00
finished: 2026-11-28T20:35+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-28
author: agent:claude
---

## Task
The owner asked to push item 10, whether the work it left for later is covered by a later
item (it was not), to add the work not yet done to the phase, and to build item 11 of
[[PHS-20261126-f3e51h]]: a refused call names the action, and refusals are recorded for
the admin page.

## What happened
- Pushed 4d63d79..0578a38; the push carried 0578a38 (a cargo profile change) that was on
  `main` but not this session's.
- Added items 23 to 25 under "Left over from items 7 to 10": lists narrowed by query
  before Cedar (deferred in item 7), pending requests a client may not resolve, and the
  usage and expiry alerts by `ViewAccount` (both from item 10). The embedded node's grant
  (item 9's note) is item 16's already.
- Item 11: the refusal message already named the action (item 7). New: a `refusals` table
  (migration 0016), filled from a bounded channel by a task so a check never waits (a
  flood past 1024 queued is dropped and logged); pruned to the latest 10 000 on each
  insert. Only checks are recorded, not the per-row filtering of lists. `ListRefusals`
  (newest first, `before_id` paging, limit 100 by default and 1000 at most) under
  `ViewAudit`; `saarthi ctl refusals --limit N`.
- Decided without asking: principal and resource are stored as Cedar's own uids
  (`Saarthi::Client::"phone"`), as the log line has them; the admin page can render them.
- Tests: end to end in `crates/hub/tests/policies.rs` (a refused call listed with who,
  what and on what, and paging) and the pruning at the database. Checked by hand with
  `ctl refusals` against a scratch hub. The earlier scratch hub could not be restarted
  (its token files were gone), so it and its node were stopped.
