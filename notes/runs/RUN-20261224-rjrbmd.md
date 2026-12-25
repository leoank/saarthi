---
id: RUN-20261224-rjrbmd
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261224-rb1yjt
asks: 'nine turns under the deployed `saarthi run`, typed at as the node types while a permission dialog or a question waited: prompts, the interrupt''s keys, Shift+Tab, `/model`'
found: 'a prompt at a permission dialog goes to the box and is sent, the call still waiting; at a question its Enter picks the first option and the prompt is lost; the interrupt refuses and its prompt goes; Shift+Tab does nothing; *Switch model?* is `waiting` too, for `dialog open`'
protocols: []
status: done           # planned | in_progress | done | aborted
created: 2026-12-24
author: agent:claude
script: spikes/26-keys-at-dialog/run-1.sh
commit: c390b57bdba005ee752f3531c40441e5cfcd1c12
host: rogue
outputs:
  - path: notes/runs/RUN-20261224-rjrbmd/run.log
    sha256: 88b14b1e8f33fdc0b34de25b3ba49530e5a7245bc884d29ffbf0aa311d7ad8c9
---

## Notes
On rogue, 2026-12-24, claude 2.1.354, `saarthi run` 0.28.8, Haiku. The page was made after the run; its script and predictions were committed before.

| typed | at | the call or question | the prompt |
|---|---|---|---|
| text, 1 s, Enter | permission, let go by the hook | still waits | sent, taken up once the dialog is gone |
| the same | permission, held by the hook | still waits | sent |
| the same | question | **answered, its first option** | lost |
| text as the call was made, Enter 1 s later | permission, twice | still waits | sent |
| Escape, 2 s, Ctrl-U, 1 s, text, 1 s, Enter | permission; question | refused, the turn ended | sent, a turn of its own |
| Shift+Tab | permission, for Bash | still waits | |
| `/model sonnet`, Enter, after a turn | no dialog | *Switch model?*: `waiting`, for `dialog open`, until Escape | |

- The registry said `waiting` 0 to 10 ms after the PermissionRequest hook, in every turn.

Log: `run.log`, kinds and times, no text.

## Reproduce
`spikes/26-keys-at-dialog/run-1.sh <scratch dir>`; it needs a node with a Claude account behind `saarthi run`, and claude 2.1.354. Same outcomes, not the same times.
