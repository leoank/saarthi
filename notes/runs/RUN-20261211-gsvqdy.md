---
id: RUN-20261211-gsvqdy
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261110-g5mh7g
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-11
author: agent:claude
script: notes/runs/RUN-20261211-gsvqdy/run.sh
commit: "9d28d38"
asks: 'the second machine''s half from real use: the hub''s two tokens'
found: null
---

## Notes
The second machine's half of [[EXP-20261110-g5mh7g]], read from real use instead of a staged
run: the hub's record of every session, with the machine and the hub token each ran under and
its start and end (2026-12-11, against the owner's hub). Since 2026-11-12, 62 of 189 sessions
ran under the hub's two tokens, each token on two machines (rogue and curiosity); the longest
stretch two of one token's sessions on different machines ran at once was 15.6 h for one
token and 55.5 h for the other. None of them was reported to fail on its token.

Since ADR-0051 the token never leaves the hub: the hub adds it to every Claude API request
nodes relay, so the API sees each token from the hub only, however many machines its sessions
run on. The question "from two machines" is moot; "by many sessions at once, for hours" is
what this answers.

The overlap counts a session as running from its start to its recorded end, or to now when
none was recorded, so it is an upper bound.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control. It reads the hub that `saarthi ctl` is set up
for, so it answers with that hub's sessions as they are when it runs, and it needs the
client token; the raw answer (`live/`) stays out of git.

## Checklist
- [x] Every session from the owner's hub, with its machine, token, start and end
- [x] Per token: machines it ran on, longest overlap across two machines
