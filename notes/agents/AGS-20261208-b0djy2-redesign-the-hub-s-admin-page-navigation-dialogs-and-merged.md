---
id: AGS-20261208-b0djy2
type: agent_session
schema_version: 1
title: "Redesign the hub's admin page: navigation, dialogs and merged views instead of one long page"
model: "claude-opus-5-5"
harness: claude-code
session_id: 32014fe5-0c5e-48f5-95c0-1b2d51a8bee4
host: rogue
started: 2026-12-08T10:01+00:00
finished: 2026-12-08T10:35+00:00
created_entities: []
edited_entities: [PHS-20261126-f3e51h]
outcome: done             # done | failed | aborted | pending
created: 2026-12-08
author: agent:claude
---

## Task

The owner: make the hub's admin page look better and work on its UX; it was one page with
everything on it.

## What happened

- Rewrote `crates/hub/src/admin/{page.html,app.css,app.js}` with no change to the API: a top
  bar, a side navigation (a strip under the bar below 760 px) and one section per view
  (overview, people, clients, nodes, Claude accounts, policies, refusals, your passkeys),
  routed by `#/<view>` and hidden unless `/api/me` allows it. One load fetches everything
  the person may see; the activity and refusals again every 30 s.
- Decided without asking: clients and nodes joined with their activity by name (the
  activity lists only live names, so revoked tokens are separate rows behind *Show
  revoked*); `<dialog>`s for adding and for confirming instead of `confirm()`; errors
  inside an open dialog, since a toast sits behind a modal; the role descriptions in the
  onboarding dialog from `default.cedar` (a monitor reads, it does not get `ViewAudit`).
- The CSP (`style-src 'self'`, `form-action 'none'`) rules out inline styles and form
  submission, so every form submits from the script.
- Checked in Chromium (Playwright with a virtual authenticator) against the debug hub with
  a node linked: onboarding, adding a client and a node (an unknown app refused inside the
  dialog), revoking through the confirm dialog, a policy checked, saved and tried, a
  member's view (Clients and passkeys only), the sign-in screen, dark mode and 390 px with
  no horizontal scroll. Fixed what that showed: names breaking mid-word at phone width, a
  view keeping the last one's scroll, the editor taking focus on refresh.
- `cargo test -p saarthi-hub --test admin` passes; `nix build .#docs` passes. The guide's
  admin page section and the architecture describe the views.
