---
id: AGS-20261207-rrc52h
type: agent_session
schema_version: 1
title: "Build phase item 21: policies on the admin page"
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T22:32+00:00
finished: 2026-12-07T22:42+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task
Build phase [[PHS-20261126-f3e51h]] item 21: the policies on the admin page, viewed,
edited with the schema's validation, and a request tried against them before saving.

## What happened
- The control service already set and deleted stored policies (item 8); that logic moved
  into `Hub::store_policy`/`remove_policy`, which the page calls too, recording the person.
- Trying a request is `Authz::trial`: the candidate stored set validated as saving would,
  then a policy set built with ids `<where>/<@id or #n>` so Cedar's reasons name the
  deciding policies. Decided without asking: viewing and trying need `ViewAudit` or
  `ManagePolicies` (trying changes nothing), only `ManagePolicies` changes; the request is
  typed in (type and id with suggestions from the live entities, at most 500 a type, and the
  context as JSON) rather than picked from forms per action; it is tried against the
  entities as they are, not hypothetical ones.
- Surprise: Cedar's `PolicyId` escapes a control character when printed, so the label's
  separator is `/`, which no stored id can contain.
- Checks: a unit test of the trial; a third test in `tests/admin.rs` (check, try now and with
  a draft, save a forbid that refuses the client's own `SetPolicy` at once, delete it, a
  member refused everything); the workspace's tests; clippy (nothing new); Chromium against
  the real hub (check, try with the draft, save).

