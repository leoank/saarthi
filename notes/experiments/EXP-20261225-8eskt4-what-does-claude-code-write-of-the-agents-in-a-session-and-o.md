---
id: EXP-20261225-8eskt4
type: experiment
schema_version: 1
title: What does Claude Code write of the agents in a session, and of who said a line
asks: "what the lines, the stream and the hooks say of a session's agents and of who said a line: at a start, a message, an end of each kind, a resume and a fork, and whether a prompt typed while Claude works is lost from the talk"
found: "positive (draft): who said a line and each agent's start, parent, state and end can be told from the lines, with one small file beside an agent's; nearly every prompt typed while Claude works is lost from saarthi today"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive            # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261016-rq1402, EXP-20261224-j0e9jr, EXP-20261209-m72qv9]
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* From [[RUN-20261225-8kmpfr]] (files) and [[RUN-20261225-8knc46]] (sessions).

- **P1 holds, and it is a loss.** All 91 prompts that the person typed while Claude worked stand in a
  `queued_command` attachment alone. (The run counted 89: the other two have the same words as user lines thousands of lines
  away, typed at another time.) The queue's own lines say why: each of the 91 was removed as `absorbed_mid_turn`, and one that is
  not taken in the turn is dequeued into a user line, so none stands in both. saarthi shows them nowhere, and neither search, statistics nor history has them. The
  attachment has an id of its own and is kept as a record, so reading the records again brings them back.
- **So is a prompt sent to a session that saarthi did not start** ([[RUN-20261225-95bc5g]]). It goes over the messaging socket; while Claude works it
  stands in such an attachment alone, from a `peer` with no `senderTaskId`. Every agent's message has one.
- **A fork made at a terminal copies the lines and none of the agents' files** ([[RUN-20261225-ba4n8y]]), and each copied line names the fork. An
  agent is a session's own when there is a line or a file of its own beside that session's.
- **P2 does not hold as said.** One task's end with one status stands in both kinds of line in 26 of some 1,400 cases. An agent woken again ends
  again with the same status, so an end is known by its run and not by task and status.
- **P3 holds in part.** `origin` came at different versions: `human` by 2.1.289, notifications by 2.1.302, `coordinator` by 2.1.322, `peer`
  by 2.1.339. Prompts sent to a session that a node drives have none, in 2.1.354 too: no `origin` means a person, unless
  the old openings say otherwise.
- **P4 holds.** Every one of the 138 has its `meta.json`, with the call that started it, type, description, model and, for one
  started by an agent, the parent. From lines alone: a call's result names the agent in all but one case, an agent
  started in the *foreground*, whose result has no id. None of the 138 was, one of the experiment's was.
- **P5 holds in part.** The notification says completed, failed, killed or stopped. By a limit it is *failed*, "terminated early due to an API
  error", and the agent's own last line has the API's words and `rate_limit`: 18 agents met one, 16 went on once woken.
  *Is waiting on its own background work* is a notification of its own, with status completed: 19 of them, none an end.
- **P6 does not hold as said, for the better.** `Stop` and `SubagentStop` list the agents at work, of type `subagent`; the stream
  tells each start, step and end. The registry stays `busy` while any works, though the turn is over.
- **P7 holds.** One agent, one file, several runs; the notification names the call that woke it.
- **P8 fails, for the better.** A resume writes a notification for each agent that did not finish. A fork has no agent's file.
- An agent reports in one of two ways. By a message: `SubagentHandback` in its file, and a `peer` line in its parent's with
  the whole text and `handback: true`; the notification that follows has a short text of its own in its result (161 of 163; two were long), and never the
  report again. Or, with no such message, in the notification's `<result>` alone.
- saarthi's list of background tasks takes in the agents today and calls them shells.

The success criterion is met: every agent of rogue's files can be told, with its state. Not tried: agents of teams, with
names; an agent in a worktree or on another machine; one that a person stops from the terminal's own list.
