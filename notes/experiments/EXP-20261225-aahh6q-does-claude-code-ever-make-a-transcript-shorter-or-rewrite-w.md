---
id: EXP-20261225-aahh6q
type: experiment
schema_version: 1
title: Does Claude Code ever make a transcript shorter, or rewrite what is in it?
asks: Does Claude Code ever make a transcript shorter, or rewrite what is in it?                # what it asks; with found:, its line in lists
found: 'nothing a person does at a terminal shortens it (draft); the program can take a line out, and in one of 194 real sessions 34 lines are gone' # what came of it, written when it is concluded
project: PRJ-0001
status: concluded         # planned | active | paused | concluded | abandoned
outcome: positive           # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: []
---

## Question
T39 of [[REV-20261224-fyf1kz]]. The node follows a transcript by how far it has read, and tells the hub's share by an offset. When a
file gets shorter while it is followed, what is written next below the old offset is taken for known and never sent. Does
Claude Code (2.1.354) ever shorten a transcript, or change what stands in it: at a compaction, a rewind, a resume, an interrupt, or
for an answer taken back in the middle of its stream?

## Hypothesis and predictions
Written before any look (agent:claude, 2026-12-25). Known: compaction, resume and fork append, as every spike until now read them.
- P1: the program has one function that takes a line out of a transcript, by cutting the file at that line and writing what
  followed again; it is for an answer whose stream failed and was begun anew.
- P2: a compaction, a rewind, a resume and an interrupt only append: at every look the file begins with all it had before.
- P3: of the lines the hub has of sessions whose transcript is still on this machine, fewer than 1 in 10,000 are no longer in the
  file, and those are answers.

## Plan
1. Read the program for what cuts or rewrites a file of `projects/`; and compare the ids of the hub's lines, in the copy of its
   record, with those in this machine's transcripts (ids and kinds alone, nothing written).
2. A scratch session of haiku at a terminal through the deployed `saarthi run`, its transcript looked at every 5 ms: a
   turn, one interrupted, `/compact`, a rewind, a resume. At most six turns.

## Success criteria
Known is which of these shortens the file, or that none does. The node handles a shorter file in any case; when one is
rewritten in place without being shorter at the next look (a cut and a longer write within one poll), it has to notice that as well.

## Runs

## Conclusion
A draft (agent:claude). A turn, an interrupt, a prompt taken back, a rewind, a compaction and a resume append and nothing else. The
program can take a line out by its id, and one real session lost two blocks of turns in a way that is not explained. So a transcript is
to be followed as one that may be rewritten, seldom: found shorter, or not going on from what was read last, it is read and
sent again from its start, and the hub keeps the lines it lacks.
