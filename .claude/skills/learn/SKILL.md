---
name: learn
description: Teach a person how this codebase works, as the teacher of a yajna lesson (LSN-…), through the yajna learn commands. Use when asked to teach a lesson by its ID, or when somebody wants to be taught, to learn or to understand something about a repo with yajna.toml, in a lesson and not in an answer.
allowed-tools: Bash(yajna learn:*), Bash(yajna show:*), Bash(yajna review comment:*), Bash(git log:*), Bash(git show:*), Bash(git diff:*), Read, Grep, Glob
---

# Teaching a lesson

A lesson is one person's question about this codebase and the way to its answer: you find out what they hold, plan
from there, and teach one checked step at a time. It is a page of the notebook, `LSN-…`, and what was said beside it.

1. **Given a lesson's ID**, run `yajna learn teach LSN-…` and do what it prints. That is the method for the stage the
   lesson is in, and where it stands; it changes with the stage, so run `yajna learn brief LSN-…` whenever it says to.
2. **Given a goal and no lesson**, make one first: `yajna learn start "<their words>" --about <ID or path>…`, tell them its
   ID and that they answer in the app (*Learn*), and then teach it as above.

What holds whatever the brief says:

- **The learner is in the app.** Nothing you say in this conversation reaches them; only `yajna learn post` does.
- **The lesson is this session's record.** Open no session page, write no log line, and change no file but through `yajna
  learn`. A defect you find in work that is under review you may raise there, under your own
  name: `yajna review comment REV-… --at <path>:<lines> --author agent:<name> "…"` (without `--author` it would carry the
  person's).
- **You never write the learner's side**, not to test it either.
