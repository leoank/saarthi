---
id: EXP-20261224-g67txn
type: experiment
schema_version: 1
title: "What must a fork's restore do so that a Claude Code session resumes whole in another place: its last turn, its thinking blocks, its memory, its ids, its branches?"
asks: "what a fork must write so that claude resumes the session whole on another machine"                # what it asks; with found:, its line in lists
found: 'positive (draft): every cut, rewound, compacted or re-forked transcript resumes; the memory is under the main repository''s directory; the recorded system prompt names the old memory directory and must be moved or dropped; altered thinking is not refused, but moving any path makes the API drop it; four predictions failed'
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive           # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261214-rkr5d2, EXP-20261128-rjdjkt]
created: 2026-12-24
author: agent:claude
review: pending
protocols: []
materials: []
tags: []
---

## Question
EXP-A2 of `docs/cleanup-plan.md` (phase A item 9; sections 3.4 and 1.4, defects 15 to 18).
A fork (ADR-0087) writes the hub's lines of a session as a new session's transcript, its
paths moved by text, and resumes it. That was tried with whole sessions between two
directories of one machine ([[EXP-20261214-rkr5d2]]), never between two machines with the real
`claude`. What does it get wrong, and what rules must a restore follow: where the memory is,
which fields hold paths, what must not be touched, which session id the copied lines carry,
whether a turn may be cut, whether it must work line by line?

## Hypothesis and predictions
Written before any case ran. From the plan:
- P1, a source inside a turn, its last line a tool call with no result: the fork resumes with
  the call marked interrupted, or the API refuses it.
- P2, a path inside a thinking block of the last turn: moved by today's rewrite, the API
  refuses the conversation, at least when the block is in the turn being continued; left
  alone, it is accepted.
- P3, the memory: under the repository's common directory for a worktree of a bare
  repository and for a worktree of an ordinary one; under the repository's root for a
  subdirectory; under the directory itself where there is no repository.
- P4, the session id in the copied lines: the old id (today) and the new id with
  `forkedFrom` both resume; only `forkedFrom` shows the parent in claude's own list.
- P5, a transcript with a rewound branch, and one after a compaction, resume from the line
  the person last saw.
- P6, a fork of a fork, and two forks of one session into one directory, resume from the
  right line, apart from each other.
- P7, a fork made the moment a turn ends: its last line is the source's. (The plan's 1.4 and
  defect 13 say otherwise of the Stop hook: it fires before the turn's last lines are
  written.)
- P8, a 50 MB transcript: today's rebuild and moves take under 10 s and under four times the
  transcript in memory. Over 30 s or 1 GB, and `restore` must work line by line.

The agent's own, where the plan says nothing: P3 for the ordinary repository's worktree is
the repository's root (`repo`), not `repo/.git`; the cases hold on ghost001 as on rogue; the
transcript that comes back to rogue still resumes.

## Plan
Scripts in `spikes/19-fork/`; each run's page names its own. Known before the page, from two
set-up turns on each machine: only `saarthi run` reaches the API here, and it strips `CLAUDE*`
from its child, so the scratch `CLAUDE_CONFIG_DIR` is set by the command it is given
(`--command`); nothing then lands in `~/.claude`. And, from a count over the last 14 days'
transcripts on rogue: 19,520 of 23,807 stored thinking blocks have a signature and no text, 3
have a home path in their text.
1. A fork is built by `fork.py`, which does what `rebuild` and `rewrite` do to the lines the
   hub keeps, and the variants (paths moved in parsed fields with thinking left alone; ids
   old, new, new with `forkedFrom`). It is copied with `scp` and resumed with one turn.
2. Sources on rogue, short Haiku turns: a session cut while its tool runs; one with a path in
   its thinking (`--thinking-display summarized`); one rewound (`--resume-session-at`); one
   compacted (`/compact`). Each is forked on rogue, onto ghost001, and from there back.
3. The memory: every directory claude could mean is given its own codeword, and a session in
   each kind of directory is asked for the codeword and the memory directory's path.
4. The end of a turn: a session held open with `--input-format stream-json`; the transcript's
   last uuid line is read when the Stop hook fires, when the `result` line comes, and after.
5. 50 MB: the functions of `crates/node/src` themselves, taken from the source by the script,
   on a synthetic transcript; time and peak memory, on both machines. Not claude's own load.

## Success criteria
A table with a row per case: predicted, on rogue, after rogue to ghost001, and back. It fixes
the rules of `restore`. About 50 turns in all.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

56 turns in all, 4 of them to set up; 2 on Opus 5.6 and the rest on Haiku 5.5.
Claude 2.1.354 and saarthi 0.28.8 on both machines.

| case | predicted | on rogue | rogue to ghost001 | and back |
|---|---|---|---|---|
| cut at a call with no result | resumes, marked interrupted, or refused | resumes, marked interrupted | the same | resumes |
| cut elsewhere (one result of two; both, no answer; a prompt alone) | not said | resumes, each | not run | not run |
| a path in thinking, moved as today | refused | accepted; dropped by the API (ghost001 to rogue) | dropped, with thinking untouched | dropped |
| the same, thinking left alone | accepted | accepted; dropped all the same | as above | as above |
| memory: a bare repository's worktree | the common directory | `bare/.bare` | the same | |
| memory: an ordinary repository's worktree | the common directory | **the main worktree** (`plain`), not `plain/.git` | the same | |
| memory: a subdirectory | the repository's root | the same | the same | |
| memory: no repository | the directory (the agent's) | the same | the same | |
| copied lines with the old id | resumes | resumes | resumes | resumes |
| the new id with `forkedFrom` | resumes, and alone shows the parent | resumes; **no form shows it** | not run | not run |
| a rewound branch | from the line last seen | yes | yes | yes |
| after a compaction | from the line last seen | yes | yes | yes |
| a fork of a fork | from the right line | | | yes, twice |
| two forks into one directory | from the right line, apart | | yes | |
| a fork as the turn ends | its last line is the source's | **no**: one line short, 24 ms | **no**: one line short, 53 ms (on ghost001) | |
| 50 MB: time | under 10 s | 0.08 s | up to 1.7 s (on ghost001) | |
| 50 MB: peak memory | under 4 times | **4.3 times**, 216 MB | **4.5 times**, 225 MB (on ghost001) | |

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

P1 true, its first half: claude 2.1.354 resumes a transcript cut anywhere in a turn and itself
marks an open call as interrupted, its outcome unknown ([[RUN-20261224-ggvyev]]). P5 and P6 true
([[RUN-20261224-ggw18t]]). P3 true but for an ordinary repository's worktree, whose memory is
under the main worktree and not under `.git` ([[RUN-20261224-ggvwh8]]).

What failed:
- **P2.** Changed thinking text is not refused; only a changed signature is, and claude then sends
  the conversation again without thinking. What does cost the thinking is any change *before*
  it: the API drops a block whose prefix differs, without an error. A fork that moves a path
  loses the old thinking either way. A fork in the same directory, its lines verbatim, keeps it, and
  the prompt cache with it ([[RUN-20261224-ggw45z]]).
- **P4's second half.** Claude's list marks no form as a fork, and claude's own `--fork-session`
  writes the new id and no `forkedFrom`.
- **P7.** The answer is in the file when the Stop hook runs, but the turn's last line is written
  after the hooks return ([[RUN-20261224-ggw6cw]]).
- **P8's memory**, narrowly at 50 MB. The size that matters is the largest there is: at 422 MB, the
  largest transcript on rogue, today's code peaks at 1.8 GB ([[RUN-20261224-ggw9zc]]).

And one thing nobody predicted: claude now records the system prompt in a line the hub keeps and
replays it on a resume. It names the project's memory directory by its encoded name, which the
move of paths does not touch, so a fork made by today's code tells the model to keep its memory in
the old project's directory, and, with defect 15, has none to read. Of the 66 sessions on rogue of the
last 7 days, 65 carry such a line, 21 of the 22 started in a terminal among them. ADR-0087's "every resume renders a
fresh system prompt" held for 2.1.346 and no longer does.

So `restore`, for Claude Code:
1. **In the same directory on the same machine**, write the lines verbatim.
2. **The memory** is under `projects/<encoded R>/memory`, where R is from `git -C <dir> rev-parse
   --path-format=absolute --git-dir --git-common-dir --show-toplevel`: the third when the first two
   are equal, else the second without a last `/.git`; the directory's real path when git finds none.
   Used where it is read and where it is written.
3. **Elsewhere, paths move in every string of the parsed line** (seen in: `cwd`, message text, a tool's
   input, the `environment` attachment and its rendered text, the recorded system prompt, a
   compaction's summary), and three encoded names with them: `projects/<encoded R>`,
   `projects/<encoded directory>`, and the source's transcript file, which becomes the fork's own (this
   last is reasoned, not run).
4. **Not touched**: `thinking` and `redacted_thinking` blocks, whole, and `base64` data. An altered
   signature is the one thing the API refuses.
5. **`prompt_snapshot` and `environment` attachments are left out** when the place changes, their
   children chained to the line before: claude renders both afresh, and the old machine's platform is
   gone. (Moving the encoded name mends the prompt too, but keeps the old platform, which the model
   named in 3 of 8 forks.)
6. **The session id**: the new one, as claude's own fork writes it; the old one resumes as well.
7. **A turn may be cut.** What a fork must wait for is the lines, not the turn's end.
8. **Line by line**, by the largest transcripts and not by the 50 MB case.

Not tried: a session in a terminal, except claude's list; the hub's own delay; a project whose encoded
name is over 200 characters; a session inside a bare repository; images; subagents' lines.
