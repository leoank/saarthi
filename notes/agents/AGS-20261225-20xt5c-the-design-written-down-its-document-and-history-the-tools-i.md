---
id: AGS-20261225-20xt5c
type: agent_session
schema_version: 1
title: "The design written down: its document and history, the tools in design/tools, the galleries stored, tokens, ADR-0102 and AGENTS.md"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T01:50+00:00
active: 2026-12-25T02:00+00:00
finished: 2026-12-25T02:00+00:00
created_entities: []
edited_entities: []
outcome: done             # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude-saarthi-design-system
---

## Task

The owner accepted the seventh round ([[AGS-20261225-0z9p9y]]) in its night *dusk*, and asked for a document of the design's intent, its decisions and their reasons, the lessons, what was rejected and why, and the tools; for the way of iterating in `AGENTS.md`; and then for the build to start. A fresh agent builds from what is written here. G4 of `docs/cleanup-plan.md`, section 11 ([[PHS-20261224-fy1g33]]), under [[REV-20261224-gwvy1h]].

## What happened

- `docs/design/README.md` is the design as it stands, `docs/design/history.md` the seven rounds, with what was rejected and the lessons. Their 18 pictures take 1.24 MB.
- ADR-0102 is proposed. It amends ADR-0068, 0069, 0072, 0076 and 0097, and leaves open whether the tabs show inside a session.
- `design/tokens.json` has four themes (dusk the default), the seals' stones, the type and the distances, beside today's roles. No code reads them yet.
- `design/tools` draws and checks the design by one command, `nix run .#design`. It draws every screen of round 7 again from the tokens: the HTML of 38 screens is the same as that round's but for running numbers, and the terminal's four files are the same byte for byte. The check of alignment was rewritten to be read; on 2,400 things moved on purpose it and the old one agree each time.
- The seven galleries are in the local store: [[ART-20261225-211ek0]], [[ART-20261225-2124h5]], [[ART-20261225-212wyf]], [[ART-20261225-213r5b]], [[ART-20261225-214c37]], [[ART-20261225-2153ab]], [[ART-20261225-215qjz]]. One copy each, on this machine only.
- Found on the way: the rule that makes a seal from a machine's name was in round 2 only; since round 4 the eight demo machines had theirs set by hand. It is back, as `from_name` in `seals.py`, and needs an order of machines.
- Checked: `nix run .#design -- all`, the token tests, `nix flake check --no-build`, the guide's links with stand-ins for the binaries, the notebook's check.
- Not checked: `nix build .#docs` with the real binaries and the Android build of `Tokens.kt`, which was compiled against stand-ins only.

## Waits for the owner

The tabs inside a session; where the settings gear and Nitya go; whether dusk's ground is warm enough on the real phone; the Hindi words marked *proposed*.
