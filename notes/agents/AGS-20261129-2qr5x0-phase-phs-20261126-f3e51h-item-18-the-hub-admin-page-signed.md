---
id: AGS-20261129-2qr5x0
type: agent_session
schema_version: 1
title: "Phase PHS-20261126-f3e51h item 18: the hub admin page signed in to with a passkey, after the parts of EXP-20261127-1gz93p that run without the owner"
model: claude-opus-5-5
harness: claude-code
started: 2026-11-29T02:29+00:00
finished: 2026-11-29T02:48+00:00
created_entities: [RUN-20261129-2s063a]
edited_entities: [EXP-20261127-1gz93p, PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-11-29
author: agent:claude
---

## Task
The owner asked to push and continue with the hub's admin UI: phase
[[PHS-20261126-f3e51h]] item 18, which waits on [[EXP-20261127-1gz93p]].

## What happened
- The experiment needs the owner's tailnet (an auth key for a tsnet identity) and their
  Mac and phone, so I ran what one machine can: [[RUN-20261129-2s063a]], a spike in
  `spikes/18-passkeys`. webauthn-rs registers a discoverable passkey with user
  verification and signs in with no name in Chromium (a CDP virtual authenticator) on
  `http://localhost`; HTTPS from certificate files works; an untrusted CA gives no page.
  Found that webauthn-rs asks for a non-resident credential; the hub overrides it.
- Did not run `tailscale cert` on the owner's Mac: a public certificate publishes the
  name in the CT logs, which is the owner's call. The tailnet has HTTPS on.
- Decided without asking, within ADR-0082: the origin is a flag (`--admin-origin`, the
  RP ID its host); HTTPS from certificate files, reloaded hourly, or plain HTTP only
  for `localhost`; the enrolment code after `#`; ceremonies in memory for 5 minutes;
  `Origin` checked on every non-GET and a strict CSP; a person may not remove their last
  passkey; the page shows passkeys and refusals for now (the refusals show the page's
  calls going through Cedar as a `Person`). Enrolment works only for the owner until
  item 20 onboards people. openssl joins the flake's builds and dev shell for
  webauthn-rs.
- `tests/admin.rs` drives the page's API with a P-256 authenticator written in the test
  (webauthn-authenticator-rs's soft passkey cannot hold resident keys). The real binary
  was also checked in Chromium (enrol, sign out, sign in; the cookie HttpOnly, Secure,
  SameSite=Strict) and over HTTPS with curl.
