---
id: EXP-20261225-8eskt4
type: experiment
schema_version: 1
title: What does Claude Code write of the agents in a session, and of who said a line
asks: "what the lines, the stream and the hooks say of a session's agents and of who said a line: at a start, a message, an end of each kind, a resume and a fork, and whether a prompt typed while Claude works is lost from the talk"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1402, EXP-20261224-j0e9jr, EXP-20261209-m72qv9]
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [events]
---

## Question
The owner finds that agents within a session, and what goes to and from them, are not told properly. Before facts are
made of them: what does Claude Code write, by version, and from which lines can these be read for sure?
1. Who said a line: `origin`, in user lines and in `queued_command` attachments, and what stood there before it.
2. Whether a prompt that the person typed while Claude worked stands in a line that saarthi reads, or is lost.
3. An agent: what starts it, names it, says its type, model and parent, and how each way it can end is written: done,
   failed, stopped, by a limit, with its session.
4. What says that agents still work when the turn is over, and what a resume and a fork do with them.

## Hypothesis and predictions
Written with the counts of the brief at hand (113 sessions and 138 agents' files on rogue) and before any file or
session was read for it.
- P1. A prompt typed during a turn is in the `queued_command` attachment alone: nine in ten of the 91 have no user line
  with the same text after them, so saarthi shows them nowhere and counts them as no prompt.
- P2. A notification that came during a turn and one that began a turn are never both written of the same event.
- P3. `origin` is in every user line that a person, a peer or a notification made since some version, and in none before
  it; the old sentences tell the older ones apart.
- P4. Each agent's file has a sibling with its type and description (`agent-<id>.meta.json`), and the call that started
  it names the agent's id in its result, so the two are joined with no guess. Its parent, when that is an agent, is the
  one whose file has the call.
- P5. An agent in the background ends with a `task-notification` in its parent's lines whose status tells done, failed
  and stopped apart; an agent in the foreground with its call's result alone. By a limit it is *failed*, with the
  API's words.
- P6. When the turn ends with agents at work, the `Stop` hook and the stream's `result` do not say so alike: the
  list of background tasks in the hook has them, with their kind.
- P7. A message to a finished agent wakes it: the same file goes on, and it ends a second time.
- P8. After the process has gone, a resume starts none of its agents again, and nothing says that they ended. A fork's
  files have none of the agents' own.

## Plan
1. From files, read only: `spikes/31-agents/shapes.py` counts over `~/.claude/projects` on rogue. It prints names of fields,
   kinds, versions and counts, and never a text; ids are not printed.
2. Real sessions through the deployed `saarthi run` in a scratch config directory, haiku, at most 30 turns, hooks
   logged by a script: an agent that ends well, in the foreground and in the background; one stopped; one sent another
   message after its end; one that starts another; one at work when the turn ends; the session killed with one at
   work, resumed, and forked.
3. A limit cannot be made to happen; what the owner's files have of one is counted.

## Success criteria
From lines and hooks alone, each agent's start, parent, state and end can be told for every agent of rogue's
files, or it is known which cannot. If P4 fails, agents cannot be joined to their calls, and the facts have to be
thought out anew.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
