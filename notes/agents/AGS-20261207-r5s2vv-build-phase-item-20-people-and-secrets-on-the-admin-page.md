---
id: AGS-20261207-r5s2vv
type: agent_session
schema_version: 1
title: "Build phase item 20: people and secrets on the admin page"
model: claude-opus-5-5
harness: claude-code
started: 2026-12-07T22:00+00:00
finished: 2026-12-07T22:25+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-12-07
author: agent:claude
---

## Task
Build phase [[PHS-20261126-f3e51h]] item 20 as ADR-0082 decided it: onboarding and
offboarding people, client and node tokens added, rotated and revoked from the admin page
and kept as hashes, Claude tokens kept encrypted, and the agenix files as bootstrap.

## What happened
- Built to ADR-0082 with no new decision asked of the owner; settled here without asking:
  - the owner stays the person `owner` (the ADR's `--owner` flag is not built: nothing
    needed another name yet);
  - apps keep being clients (item 16); `sa_` app tokens with grants are not built;
  - a token is looked up by its SHA-256 in a map, which compares hashes, not tokens, so
    nothing about a token leaks through timing;
  - a token's last use is the monitoring's (item 19), by name, not a column of its row;
  - the secrets key file is 64 hex digits or base64; a Claude token that does not open
    under the key at start is left out and logged, not fatal;
  - revoking a Claude token from the page wipes its sealed bytes; a person may not offboard
    themselves, and the owner cannot be offboarded; one offboarded may be onboarded again.
- Revocation closing streams rides on item 19's layer: each answer's body also waits on a
  future that is ready when its token's id is revoked, then ends with UNAUTHENTICATED.
- Checks: the workspace's tests (a node wrapper-socket test failed once under load and passed
  three times alone, in code not touched here); a new end-to-end test in `tests/admin.rs`;
  unit tests for minting, sealing and the token registry; clippy (nothing new); Chromium
  against the real hub with a key: onboarding, a client token shown once, a Claude account,
  a restart opening it again, offboarding. The browser found the inputs' `pattern` invalid
  under the `v` flag (fixed) and two headings both called People (fixed).

