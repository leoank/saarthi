---
id: EXP-20261224-n6p7bs
type: experiment
schema_version: 1
title: What does Claude Code's session registry say while a permission dialog or a question waits at the terminal, and for how long after the answer?
asks: What does Claude Code's session registry say while a permission dialog or a question waits at the terminal, and for how long after the answer?                # what it asks; with found:, its line in lists
found: 'positive (draft): `waiting`, a word of its own, for as long as a dialog waits, held by a hook or not; never `idle`, so the rule that ends a turn by the registry''s `idle` does not end one that waits for a person'
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive         # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-j0e9jr, EXP-20261224-mey4tg, EXP-20261016-rq1405, EXP-20261016-rq1401]
created: 2026-12-24
author: agent:claude
review: approved
approval: {by: ank, on: 2026-12-27, in: REV-20261224-gwvy1h}
protocols: []
materials: []
tags: []
---

## Question
ADR-0101's rule 3 ends a turn at a terminal that no line, Stop or StopFailure has ended once claude's own registry has said `idle` for 2.5
seconds: the only word there is of a prompt taken back before any answer. [[EXP-20261224-j0e9jr]] did not try a session at a dialog. While a
permission dialog or an AskUserQuestion waits for the person, with the node's hook holding it and without, what does the registry say, and how
long after the answer does that last? If `idle`, the rule ends turns that wait for a person.

## Hypothesis and predictions
Written before any session was started; the entry's keys have been seen, and `idle` and `busy` as values.
- P1: while the PermissionRequest hook is held, the registry says `busy`, as claude is in the middle of the call.
- P2: once the hook has returned `{}` and the dialog alone waits, it does not say `idle`: it stays `busy` or has a word of its own. If it has one, the node reads it as
  unknown today, which neither starts nor clears rule 3.
- P3: a question waits as a permission does.
- P4: after an answer that lets the turn go on, `busy` is back within 100 ms; after a refusal that ends the turn (Escape), `idle` comes within 200 ms, as the marker's line does.
- P5: a prompt typed at the box after all that gives `busy` as ever.

## Plan
`spikes/25-registry-at-dialog/session.py`, from `spikes/21-turn-end`: claude 2.1.354 on Haiku under the deployed `saarthi run` with a config directory of its own, so the deployed
node does not see it, the permission mode `default` and no tool allowed beforehand. The recorder is the hook endpoint; it stamps each change of the registry entry within 10 ms, each
hook and its reply, each key typed. Three sessions at a time, about 15 turns:
1. *Unheld*: the hook answers `{}` at once, so claude's own dialog waits 8 s. A Bash call allowed by key, one refused with Escape; a question answered by key, one left with
   Escape.
2. *Held*: the hook waits 8 s, then allows, denies, or gives answers.
3. *Let go*: the hook waits 4 s, answers `{}`, and the dialog waits 6 s more for a key: what the node does when a hold runs out.
Printed: for each wait, what the registry said through it, and the time from the answer to the next change.

## Success criteria
For each kind of wait, what the registry says through it, the same each time it is tried (twice at least). If any is `idle` for longer than 2.5 s, rule 3 is changed before it is built.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

[[RUN-20261224-n6vw4q]]

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-24), for the owner to approve.

**Rule 3 of ADR-0101 stands.** At a dialog the registry says neither `idle` nor `busy` but `waiting`, with what it waits for, in all 14 waits.

| | predicted | found |
|---|---|---|
| P1 | held: `busy` | no: `waiting` from the hook on |
| P2 | let go: `busy`, or a word of its own | a word of its own, the same one |
| P3 | a question as a permission | yes, with `input needed` in place of `permission prompt` |
| P4 | `busy` within 100 ms of an answer, `idle` within 200 of an Escape | yes: at most 50, at most 95 |
| P5 | `busy` at the next prompt | yes |

What it means: `waiting` is a status of its own to the turn rule and takes back an `idle` as `busy` does. It is also the node's word for a dialog it never held, or let go: until now a
session there had no status at all in v1, which has none for it.

Not tried: the trust dialog, plan mode's, a dialog of a background subagent's, any claude but 2.1.354.
