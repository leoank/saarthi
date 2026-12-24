# ADR-0095: The changes view leaves saarthi

Status: proposed
Date: 2026-12-24
Supersedes: ADR-0067
Amends: ADR-0094, whose `changes` feature goes

The owner decided this on 2026-12-24 ([[AGS-20261224-3r6z9g]], `docs/cleanup-plan.md` 0.2);
the record waits for his approval like any other.

## Context
A node serves what a session changed by linking yajna's `yajna-serve` (ADR-0067). That put
another project's web app into the daemon: a git dependency pinned to a commit and bumped in
step with yajna, about 10 MB (ADR-0094), and a view whose address moved under the phone once
(672bb8f). saarthi is the layer below: machines, sessions, events, requests, identity. A
worktree and its diff belong a layer up, and a yajna node now runs on every machine and can
serve them.

## Decision
- **saarthi serves no changes view.** The `changes` module, its cargo feature, the
  `yajna-serve` dependency and `--changes-socket` go. The service relay (ADR-0052) stays as it
  is.
- **A service named `changes` is what offers it.** The app shows *Changes* in a session's menu
  when the session's node lists a service of that name, and opens `/s/<session id>/changes` on
  it. It is absent otherwise.
- **The name and the address are ADR-0067's**, so the app does not change: it opens the view
  of a node that still serves its own, and an app already installed opens yajna's.
- yajna is told what is needed in `docs/handoffs/yajna-changes.md`.

## Alternatives considered
- **Look for it in the service `yajna`**: a machine that offers notebooks does not say by its
  name whether its yajna serves changes; the app would have to ask each one.
- **A list of features beside each service's name**: a wire change, for one bit a name carries.
- **Wait for yajna before dropping it**: the dependency would stay through the cut-over for a
  view the owner is content to be without for a while.

## Consequences
- Until yajna serves it and a machine's services file names it, the app has no *Changes*.
- The daemon builds with no git dependency, and yajna's releases no longer need one here; the
  flake keeps yajna's CLI for the notebook.
- A command line or unit that passes `--changes-socket` stops working; no module or fleet
  config here or in neusis sets it.
- The app trusts any service named `changes` to be this one, as it does `yajna`: the services
  file is the machine owner's.
