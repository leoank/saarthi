# ADR-0096: What a fork takes, and how its paths move

Status: proposed; amended by ADR-0099
Date: 2026-12-24
Amends: ADR-0087

## Context
A fork (ADR-0087) had run only on loopback with a stand-in `claude`. [[EXP-20261224-g67txn]]
ran it between rogue and ghost001 with the real one, 2.1.354:

- Claude keeps a project's memory under the repository's main directory, which its worktrees
  and subdirectories share. The node looked under the session's own directory, so a fork from
  a worktree carried none, and one into a worktree wrote it where claude does not read.
- Claude records its system prompt in the transcript, in a line the hub keeps, and replays it
  on a resume. ADR-0087 says every resume renders a fresh one: true of 2.1.346, no longer. The
  prompt names the memory's directory by the name claude makes of it, every character but
  letters and digits a dash, which moving paths does not find. A fork was told to keep its
  memory in the old project's directory.
- The recorded environment names the old machine's platform, and in 3 of 8 forks between
  machines the model believed it, though claude had written a new one after it.
- Text changed inside a thinking block is not refused, only a changed signature is. But the
  API drops a thinking block when anything *before* it changed, so a fork that moves a path
  loses the old thinking either way, and one that changes nothing keeps it and the prompt cache.
- A turn cut anywhere resumes: claude marks a call without its result as interrupted.
- A turn's end is reported before its last lines are written, and the hub has them later still.

## Decision
- **The memory is the repository's.** Its directory is what `git rev-parse` gives: the
  worktree's top, or for a linked worktree the common git directory without a last `/.git`; the
  session's directory where there is no repository. The node reads it from the `.git` files, as
  it may have no git. It holds for reading and for writing. A memory that is already the same
  there, as between two worktrees of one repository, is left alone.
- **Paths move in the parsed line**, in each of its strings, in one pass. With the directory and
  the home go the names claude makes of them under `projects/`: the memory's, taken from the
  recorded prompt, the project's, and the old transcript's, which a compaction's summary points
  the model to and which becomes the fork's own. Thinking blocks and encoded data are not
  touched.
- **The recorded prompt and environment stay behind** (`prompt_snapshot` and `environment`
  attachments); the lines after each take its parent. Claude writes both anew.
- **Where the session itself ran**, the same directory and config directory on the same machine,
  which the node knows by the session's own transcript being there, the lines are written as
  they are.
- **A working session can be forked**, and the answer's note says the turn is cut.
- **A fork waits for the last line.** The node answers `ReadMemory` with the id of the last line
  of the session's transcript as well (`CommandResult.last_line_id`, a new field an older node
  leaves empty), and the hub waits up to five seconds to hold it. The note says when it forked
  without it, when the node did not say, and when the node was away.

## Alternatives considered
- Refusing a working session's fork, "interrupt it or wait": the plan's stopgap if a cut turn
  did not resume. It does.
- Moving the memory's name inside the recorded prompt and keeping it: it works too, but the old
  platform stays, and the prompt would still be an old one.
- Dropping thinking, as atuin does: nothing is gained, since the API drops what no longer fits.
- The new session's id in the copied lines, as claude's own `--fork-session` writes: both
  resume, but the node finds a fork's parent by the old id in them (`transcript.rs`), and on
  another machine there is nothing else to find it by.

## Consequences
- What was thought before a fork to another place does not go with it; what was said does.
- A path written another way, relative or through another symlink, is still not moved, nor is
  the memory's name where no recorded prompt gives it (a session of an older claude).
- Waiting for phase B's `Harness::restore`: a restore after a lost transcript (ADR-0059) and a
  catch-up (ADR-0066) going through the same rules; a chosen point to fork from; lineage recorded
  instead of read from the old id, and the new id in the lines with it; and working line by line:
  a 422 MB transcript, the largest on rogue, takes 1.8 GB to rebuild as it is done now.
