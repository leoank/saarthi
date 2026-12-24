---
id: EXP-20261209-m72qv9
type: experiment
schema_version: 1
title: What are Claude Code's background shells, and can a node list them, read their output and stop them, so the app and saarthi tui show and manage them?
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-09
author: agent:claude
protocols: []
materials: []
tags: [tui, android, claude-code, background-shells]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: What Claude Code's background shells are and what a node can do with them
found: 'positive (draft): listed in a headless session''s stream and every session''s `Stop` hook, output in a file and by the SDK''s `get_task_output`, stopped by the SDK''s `stop_task` (a terminal session only by asking Claude)'
---

## Question
Claude Code runs commands in the background (Bash with `run_in_background`, and tasks and
agents) and keeps them as shells it lists, reads and stops (the owner sees them in its
terminal). The owner wants the app and `saarthi tui` to show a session's background shells
and manage them ([[PHS-20261209-gmam6v]]). What are they in Claude Code's record and
protocol, and what can a node read or do: list them with their command and state, read
their output, stop one, for a headless session and for one in a terminal?

## Hypothesis and predictions
H1: a background shell is a Bash call with `run_in_background` whose result names an id,
its output read later by a tool call (BashOutput or its successor) and its end announced by a
`task-notification` (which the core already shows as "Background task: …"). All of it is in
the transcript, so the node can build the list of a session's shells, their commands, states
and the output Claude has read, from what it already tails, without new access.

H2: the output itself (beyond what Claude read) is only in Claude Code's process (or a file
of its own), and stopping a shell is something only Claude Code does: for a headless session
through a control request of the SDK (if one exists), for a terminal session only by asking
Claude in a prompt.

If H1 is false (shells are not in the transcript in a readable shape), the node would have
to ask Claude Code (a control request) or read its files.

## Plan
1. A RUN page and script first: [[RUN-20261209-m72rrd]].
2. Static: in the Claude Code binary this machine runs, the tools and messages around
   background shells: their names, the shape of their results, any SDK control request to
   list, read or stop them, and where output is kept.
3. The record: this machine's transcripts, for background calls and their notices (shapes
   and counts only).
4. Live, headless as the node runs a spawned session: a turn that starts a background
   command printing a line every two seconds, then a turn that asks for its output, then one
   that stops it; the stream-json messages, the transcript lines and the hooks' inputs of
   each; and the SDK control requests the binary names, tried.

## Success criteria
- Known: how a background shell appears in the transcript and the stream, whether its
  output and state can be read by the node, and how one is stopped, for a headless and a
  terminal session.
- A recommendation for the phase: what the clients can list and do, and from where.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-09), for the owner to approve. Positive, more than H1 asked:

- Listing: a headless session streams `system/background_tasks_changed` (the whole list:
  id, type, description, start time) and `task_started`, `task_updated` and
  `task_notification` as shells start and end; every session, terminal ones too, hands the
  running list (`id`, `type`, `status`, `description`, `command`) to each `Stop` hook. The
  transcript names each id and its output file too.
- Output: the SDK's `get_task_output` (`task_id`) answers the output so far with its size;
  for any session the output is a plain file on the node's machine, named in the tool result
  (`backgroundOutputPath`), which the node can read and stream.
- Stopping: the SDK's `stop_task` (`task_id`) stops it, the stream reports it, and Claude is
  told. For a terminal session there is no request: a client can only ask Claude in a
  prompt (it has `TaskStop`), or the node end the process itself, which Claude would not
  learn of the same way.

For the phase (item 17): the node keeps each session's background shells (from the stream for
spawned sessions, from `Stop` hooks and tool results for terminal ones) and sends them as
session state; clients list them with their command, state and age, open one's output (read
from its file, followed while it runs), and stop one: by `stop_task` for a spawned session,
by a prompt asking Claude to stop it for a terminal one.
