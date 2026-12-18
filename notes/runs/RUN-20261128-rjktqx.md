---
id: RUN-20261128-rjktqx
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261128-rjdjkt
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-11-28
author: agent:claude
script: notes/runs/RUN-20261128-rjktqx/run.sh           # executable that re-creates this run, relative to the repo root
commit: a1f41282cd21ee2263f263f6759cb37aea0f47f6
host: rogue
asks: 'ALPHA, `/compact`, BETA with logging hooks: no Stop for the compaction, Stop''s message ALPHA then BETA'
found: the summary only on an `isCompactSummary` user line
---

## Notes
Three `claude -p --model haiku` turns on one session in a temporary directory, with only
the script's hooks (`--setting-sources local --settings`): ALPHA, `/compact`, BETA. Run
from inside a `saarthi run` session, through its relay: the script was started with
`CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied` and the session's own `CLAUDE_CODE_*` variables
unset; two earlier attempts failed before any turn (one without the relay's socket, one
without the placeholder token). Claude Code 2.1.330.

Hooks (`hooks.jsonl`): turn 1 SessionStart(startup), UserPromptSubmit, Stop with
`last_assistant_message` "ALPHA", SessionEnd. `/compact`: SessionStart(resume),
PreCompact(manual), SessionStart(compact), PostCompact(manual), SessionEnd: no
UserPromptSubmit and no Stop. Turn 3: UserPromptSubmit, Stop "BETA".

Transcript (`transcript-lines.txt`): the compaction wrote `system` `compact_boundary`
(`isMeta: false`), then the summary as a `user` line with `isCompactSummary: true` and
`isVisibleInTranscriptOnly: true`, then the `/compact` command's own lines (an `isMeta`
caveat, `<command-name>/compact`, `<local-command-stdout>Compacted …`). No assistant line
holds the summary. The transcript was deleted after its lines were extracted.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outputs. Note here what it cannot control.

## Checklist
- [x] hooks and transcript lines recorded 
