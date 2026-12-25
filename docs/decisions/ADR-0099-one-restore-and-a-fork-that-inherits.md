# ADR-0099: One restore, and a fork that inherits

Status: proposed; amended by ADR-0100
Date: 2026-12-24
Supersedes: ADR-0087
Amends: ADR-0059, ADR-0065, ADR-0066, ADR-0090, ADR-0096

## Context
Three pieces of code write the hub's lines to a place: a restore of a lost transcript (ADR-0059), a
catch-up or fork of copies that diverged (ADR-0066) and a fork elsewhere (ADR-0087). Each has its
own rules, and only the last moves paths (ADR-0096). A fork is always of the whole conversation, its
parent is guessed from an id left inside its copied lines, it leaves the sandbox its parent ran in,
and the hub stores every copied line again.

[[EXP-20261224-j0eeyq]] measured that on the live record: 15 forks in 306 sessions repeat 3.56% of the
transcripts' bytes, little today, but a fork of the largest session copies 327 MB. With children reading
through their parents, every one of them stayed whole when lines were sent again and when a parent was
thinned or deleted, and a read cost 1.03 times a plain one. [[EXP-20261224-g67txn]] gave the rules of a
restore: a turn may be cut anywhere, and the largest transcript on rogue, 422 MB, needs 1.8 GB when it is
rebuilt whole and 14 MB line by line.

## Decision
**One operation.** A session starts new or from another, and one path at the node writes a transcript
for all of it. Two answers tell the cases apart: the same id or a new one, and up to which line.

| | id | up to |
|---|---|---|
| resume in place | same | nothing is written |
| restore, catch-up | same | the hub's last line |
| copies diverged | new | the hub's last line |
| fork | new | the chosen point |

- `Harness::restore` owns what is specific to a harness and works line by line, over an iterator of
  records. For Claude Code it is ADR-0096's rules. The same place on the same machine is written verbatim,
  from the node's own file.
- A fork goes through the account, model, profile and policy resolution of any start, so a fork of
  a sandboxed session stays in its profile, or starts in the one asked for.

**The point.** `at` names an item; the hub cuts at the record the item was read from. Without it the point
is the end of the last finished turn. For a session at work the answer's note says which turn was left out;
asking for the newest line cuts the turn, and says so. A fork at its parent's end still waits for the
source's last line, as ADR-0096 has it.

**Lineage is recorded, not guessed.** The hub writes it when it starts the fork: the parent, the
point, who forked, and from which node. The copied lines carry the new session's id. The parent is inferred
from the lines only for a fork made at a terminal.

**A fork inherits.** The node marks the copied lines as held by the hub before it starts the session
(ADR-0090's marks, seeded) and never sends them.
- Lineage is `parent`, which History shows, and apart from it `inherits` and `upto`, whom the session reads
  through and to which `seq`. The first outlives the second.
- A session reads its own facts and records, and each ancestor's up to the least point on the way. Its own
  `seq` starts after its point.
- A line is known along the descent, at or before the point only: one of the parent's that reached the hub
  after the fork is still stored for the child.
- Search credits a line to the session that wrote it. Statistics count what the session itself added.
- An inherited line keeps its author's paths, as it is what was said there. Each session's place (node,
  directory, home) is recorded, and a restore moves each stretch from its author's place.

**A parent may go.** Before one is deleted or thinned, the child with the furthest point takes the lines, at
the seqs they have, and its siblings then inherit from it. No cursor and no point of a further fork
moves. The copy goes past ingest, which would count it again.

**Guards**, on every write: the file's length and hash are stamped when it is read and checked before it
is written; an id that exists under any project is refused; a file is backed up before it is changed
in place; and afterwards the file's last line is the one meant.

**The model is told where it is.** A fork's first item is a notice of facts alone: from which machine,
directory, branch and commit, with how many files changed there; now on which.
Before it goes a result for each call the fork is cut off from, since claude leaves an open call out when a line
follows it ([[EXP-20261225-1brvhb]]).

**The memory** follows ADR-0096. The answer lists what was added and what was kept, and `memory: skip`
leaves the target's alone.

## Alternatives considered
- **Copying, as now**: simple, and cheap at today's 15 forks; ten forks of a long session are ten copies,
  sent over the link ten times.
- **Lines shared by content**, stored once for whoever names them: it would also save the 22 pairs of
  sessions that share lines with no known link. Every read would go through a table of references, and
  deleting would need counting.
- **Each child given its own copy when a parent goes**: what the experiment tried, and whole; deleting a parent of
  ten would write ten copies. Kept as the fall-back if handing the lines to one child fails its tests.
- **`forkedFrom` in the lines**, Claude Code's own link: its session list ignores it and its own fork does not
  write it (EXP-20261224-g67txn).
- **Continuing in another harness**: a conversion with losses, and its own piece of work.

## Consequences
- `events` and `records` are shaped for this before they are built.
- A child now also shows its parent's subagents, which its copy left out.
- A fork made while the hub is away is registered with its parent and point when the link returns, as its
  labels are.
- A resume whose transcript is here under a directory that is gone becomes a fork, as one of diverged copies does: a
  second transcript of the same id is not written.
- Where a line that a session was given was written is kept with it, as the session that wrote it is gone.
- At the migration a fork inherits its first lines as far as its parent holds them, in order, and keeps the
  rest. Sessions that share lines with no known link keep theirs.
- Not carried, and said in the guide: subagents' own transcripts, background shells, file-history snapshots, the old
  machine's settings, MCP servers and CLAUDE.md, and the working tree.
