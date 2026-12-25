# ADR-0087: A session forks onto another machine, its paths moved and its memory carried

Status: accepted (ank, 2026-12-24); amended by ADR-0096; superseded by ADR-0099
Date: 2026-12-14

## Context
The owner asked (2026-12-14, phase [[PHS-20261214-rk9bm8]] item 2) to fork a session onto a
different machine, with paths and memory taken care of; the owner then tells the model it is
on a new machine and what else changed. The hub already holds every session's conversation
(the transcript lines with a uuid) and rebuilds a transcript from them to resume a session on
a node that lost it, or to fork it there when the copies diverged (ADR-0066). The repository
on the other machine sits at another path, often under another home (`/Users/ank` on macOS,
`/home/ank` on Linux).

[[EXP-20261214-rkr5d2]] moved a session to another directory in ten ways and resumed it:
- every one kept the conversation, and the hub's uuid lines resume as well as the whole file;
- every resume renders a fresh system prompt for where it runs, so the prompt recorded at
  the start does not pin the old place;
- left in the lines, the old path makes claude now and then take the old directory for the
  session's own, and read the memory there when it exists. With it rewritten, the model was
  always in the new place with the new place's memory;
- the memory is not in the transcript: each resume reads it from the memory directory of
  the project it takes for its own (`~/.claude/projects/<the directory>/memory/`).

## Decision
- **`Fork`** on the control service: the session (its node and id), the target node (the
  same or another), a directory there (under a spawn root, made with `create`), a first
  prompt (empty to start idle), a model, and the account, as for a resume: the one it last
  ran under unless another is picked. It answers with the new session's id. It needs
  `ViewSession` on the session and `Spawn` on the target, as a spawn there would.
- **The hub gathers.** It asks the session's own node, if it is connected, for the
  project's memory files (`ReadMemory`, at most 4 MB, one level of subdirectories); if the
  node is away, the fork goes without them and says so. It takes the old home from where
  the session's transcript was (`<home>/.claude/projects/…`), lets the target node read the
  session's transcript for five minutes (a node otherwise reads only its own sessions'), and
  sends it `Fork` under a new session id it chose.
- **The target node** fetches the hub's copy, rebuilds the transcript, and rewrites the old
  directory to the new one, then the old home to its own, in every line, as whole paths (a
  path that only begins the same is left), with the old directory's `/var`
  spelling under `/private/var` too. It writes the result as the new session's transcript
  under the new directory's project and adds the memory files to the project's memory there:
  a file already there is kept, and the index `MEMORY.md` gains only the lines it lacks.
  Paths in the memory are moved as in the transcript. It then resumes the session on the
  host, with the prompt.
- **The new session** is the forker's (`client:<name>`), under the old one's labels, and
  lists under it as its continuation, since its copied lines name the old session.
- **Clients.** `saarthi ctl fork <node> <session> <to-node> <dir> [prompt]`, `F` in the TUI's
  History and Ctrl-F in an open session (the new-session form, prefilled), and *Fork to…* in
  the app's session menu (the new-session dialog in fork mode).

## Alternatives considered
- The whole transcript file from the old node: the hub's lines are enough to resume, and
  the old node may be off; Claude Code's own state lines (titles, file history) do not
  matter on another machine.
- No path rewrite, the owner telling the model: claude itself, not only the model, reads the
  old path, and takes the old place's memory when that place exists.
- `--system-prompt-snapshot off`: made no difference; the prompt is rendered afresh anyway.
- Overwriting the target's memory with the old project's: the target's project may have its
  own memory, which should win.

## Consequences
- What is not a path in the transcript, the old machine's tools, environment and file
  contents, is for the owner to tell the model about in the first prompt.
- A fork into a sandboxed profile is not offered: it runs on the host.
- The other copies of the conversation (the old session, its transcript on the old machine)
  stay as they were; the fork is a new session.
- A path written another way (through another symlink, or relative) is not moved.
