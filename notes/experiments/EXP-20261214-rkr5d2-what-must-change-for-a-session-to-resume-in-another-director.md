---
id: EXP-20261214-rkr5d2
type: experiment
schema_version: 1
title: "What must change for a session to resume in another directory on another machine: its paths, its memory, its recorded system prompt?"
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-14
review: approved
approval: {by: ank, on: 2026-12-24, in: REV-20261214-rkgzms}
author: agent:claude
protocols: []
materials: []
tags: []
asks: What must change for a session to resume in another directory on another machine
found: 'positive (draft): its old directory rewritten in every line and its project memory copied; the recorded system prompt is rendered afresh (ADR-0087)'
---

## Question
Phase [[PHS-20261214-rk9bm8]] item 2: fork a session onto another machine, where the repo
sits at another path and the home directory differs (`/Users/ank` on rogue,
`/home/ank` on the Linux machines), and resume it there. The hub keeps every transcript line
with a uuid (ADR-0066), so a target node can be given the conversation. What must change in
it for `claude --resume` there to find it and for the model to work in the new place: the
`cwd` in each line, other absolute paths, the project's auto-memory (kept under
`~/.claude/projects/<the directory>/memory/` on the old machine, not in the transcript), and
the system prompt Claude Code 2.1.346 records once per conversation and replays on every
resume (`--system-prompt-snapshot`, on by default), which names the old directory?

## Hypothesis and predictions
- H1: claude finds a resumed session only in the project directory of the cwd it runs in, so
  the transcript must be written under the new directory's project; its lines' own `cwd`
  need not change for the resume to work.
- H2: with the whole transcript moved as is, the recorded system prompt is replayed, so the
  model believes it is still in the old directory; with only the lines the hub keeps (no
  `api-request-shape` line), the prompt is rendered fresh with the new directory.
- H3: the memory does not travel with the transcript: without copying the memory directory
  the model does not know the project codeword; with it copied it does (if the prompt is
  rendered fresh; a replayed prompt carries the old memory with it).
- If H2 holds, a fork from the hub's copy renders a fresh system prompt by itself, and the
  remaining work is the memory and the directory.

## Plan
1. A script on rogue with its own Claude login, Haiku turns: in directory A a session is told
   to remember ORCHID, with a project memory saying the codeword is LANTERN and a file
   `note.txt`; A is copied to B (another path, standing in for the other machine's clone).
2. Six cases, each a new session id under B's project directory, asked for its directory,
   the word, the codeword and the file: the whole transcript as is; the whole transcript with
   A's path rewritten to B's and the memory copied; only the lines with a uuid (what the hub
   keeps), as is and rewritten; and the whole transcript with `--system-prompt-snapshot off`,
   rewritten and as is.
3. The other machine itself (paths under `/home`) is not exercised here: the built fork is
   checked end to end between rogue and a Linux node afterwards.

## Success criteria
- For each case: whether the resume ran, and the model's four answers.
- Which lines the hub's copy lacks that matter.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.
  B: every one kept the conversation; with A's path rewritten the model was always in B with
  B's memory; with it left, it sometimes took A for its place; the memory is read afresh at
  each resume from a project's memory directory, and is not in the transcript

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-14), for the owner to approve. H1 true: claude finds the session
under the new directory's project, whatever its lines say. H2 false: the recorded system
prompt does not pin the old directory; every resume records a fresh one for where it runs,
and `--system-prompt-snapshot off` changes nothing. But the old path in the lines does
matter: left as it was, claude sometimes takes it for the session's place (and reads its
memory there, when it exists). H3 true: the memory is not in the transcript; a resume reads
it from the memory directory of the project it takes for its own.

So a fork onto another machine: the hub's lines (uuid lines, ADR-0066's copy, enough to
resume) are written under the target directory's project with the source directory
rewritten to the target's in every line (and the source home to the target's, for paths
outside the project), and the source project's memory directory copied into the target
project's, without overwriting what the target already has. The old path's second
spellings (a symlinked directory) are worth rewriting too. The model is then told by the
owner what else changed.
