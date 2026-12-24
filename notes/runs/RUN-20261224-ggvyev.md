---
id: RUN-20261224-ggvyev
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261224-g67txn
asks: 'a source cut inside its turn in four places, and paths moved inside thinking, with two controls; rogue to ghost001, ghost001 to rogue, and back'
found: 'every cut resumes, the open call marked interrupted by claude; altered thinking text is never refused, only an altered signature is; moving any path makes the API drop the thinking before it'
protocols: []
status: done              # planned | in_progress | done | aborted
created: 2026-12-24
author: agent:claude
script: spikes/19-fork/run-2.py
commit: fb5017f60d5422790802725130e1c6b931d238e7
host: rogue
outputs:
  - path: notes/runs/RUN-20261224-ggvyev/run.log
    sha256: d1d34cdf346ca5cc1bd4b6c1d2949d75e63784dd46a9fa2fb3c74ea077b1feff
---

## Notes
On rogue and ghost001, 2026-12-24, Haiku 5.5, 12 turns and 5 for sources, 2 of them used. The mid-turn source
is one real session on rogue whose transcript was read every 50 ms while its tools ran, so the cuts
are states the file was in. The thinking source ran on ghost001, where the summary of the thinking
quoted `/home/ank/exp-a2-scratch/...`, which the move of the home to `/Users/ank` changes.

| cut | to | resumes | what claude adds |
|---|---|---|---|
| two calls, no result | rogue, ghost001, back to rogue | yes, each | a result per open call: "Tool call interrupted: the session ended before this call's result was recorded, so its outcome is unknown…", and "No response requested." |
| two calls, one result in | rogue | yes | the same for the one open call; the result that was in is kept |
| both results, no answer | rogue | yes | "No response requested." |
| a prompt with no answer | rogue | yes | "No response requested." |

| thinking, ghost001 to rogue | requests | what the API did |
|---|---|---|
| turn finished, moved as today (its text changed) | 1 | dropped, `prefix_mismatch` |
| turn finished, thinking left alone | 1 | dropped, `prefix_mismatch` |
| turn cut at its call, moved as today | 1 | dropped, `prefix_mismatch` |
| turn cut at its call, thinking left alone | 1 | dropped, `prefix_mismatch` |
| control: the text replaced | 1 | dropped, `prefix_mismatch` |
| control: one character of the signature altered | 2 | refused; claude sent it again with all thinking stripped (`thinking_stripped`) |

Claude writes these outcomes into the transcript itself, as attachments (`thinking_drop`,
`thinking_stripped`). All the forks answered, so the answers alone would not have shown it.

Seen on the way: the recorded `environment` attachment keeps the old machine's platform, and in 3 of
the 8 forks between machines here the model named the old one, though claude had added a new block. And
the system prompt sent was the recorded one (`prompt_snapshot`), naming the source's memory directory;
run 3 follows that up.

The log's rows were made with sources reused from an earlier start, whose scratch home (another
root) the moves did not cover in the mid-turn cases; the script moves it now. The working directory
was moved in all of them. `back` was run by itself afterwards.
Log: `run.log`.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`; it must produce the
same outcomes, not the same words. `OUT` is the scratch root. It needs a node with a Claude account behind
`saarthi run` on each machine, `ssh ghost001`, and claude 2.1.354.
Whether a summary of the thinking quotes a path is the model's doing: it did in 1 of 5 sources.

