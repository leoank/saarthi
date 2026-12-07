---
id: AGS-20261207-mppqbz
type: agent_session
schema_version: 1
title: "Build phase item 19: monitoring on the admin page"
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T18:51+00:00
finished: 2026-12-07T19:05+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task
Build phase [[PHS-20261126-f3e51h]] item 19: monitoring on the admin page, for people,
clients and nodes (last call, address or tailnet peer, open streams, sessions launched,
recent refusals) and a client's or node's calls over time.

## What happened
- One place sees every call: a tower layer around both gRPC services, which reads the
  method from the path and the client or node from the token, as the services do, and wraps
  the answer's body so a call counts as open until it is dropped. Kept in memory, written
  every minute and whenever the page reads it, so the page is current and the counts
  outlast a restart.
- Decided without asking: reading the monitoring is `ViewAudit`, as the refusals are, rather
  than a new action; hourly counts kept 30 days, the page showing a week; the address is the
  IP (not the port, which changes per connection), or `host (login) on <tailnet>` from a
  `whois` asked once per address; every client and node is shown as the owner's until
  people come in item 20; the page refreshes the activity every 30 seconds.
- Checked: `tests/admin.rs` (a client's calls counted, its `Watch` open and then closed,
  the nodes that never called, the owner's passkey, and 403 under a forbid on `ViewAudit`),
  two unit tests in `activity.rs`, the workspace's tests, clippy (nothing new). In Chromium
  against the real hub with a linked node and `ctl watch` open, which showed registering
  a passkey did not count as a sign-in (fixed: the last sign-in includes a passkey's
  creation) and numbers misaligned under their headers (fixed).

