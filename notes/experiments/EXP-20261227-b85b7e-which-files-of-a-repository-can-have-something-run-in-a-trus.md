---
id: EXP-20261227-b85b7e
type: experiment
schema_version: 1
title: Which files of a repository can have something run in a trusted folder, and which of their text runs nothing
asks: "which files in and around a repository can have something run in a trusted folder, and which text of a skill, a command or an agent runs nothing?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261227-5gr038]
created: 2026-12-27
author: agent:claude
protocols: []
materials: []
tags: [confinement]
---

## Question
The review's fifth pass ([[REV-20261224-fyf1kz]], T48 to T52) got past the trust of ADR-0114 in five ways, each a place or a spelling that `follows.rs` did not know. So it is to be turned round: every file of a `.claude` counts, wherever a session there can come to one, and only text that is shown to run nothing does not. That rests on:

1. **Front matter**: with which keys does a value run nothing by itself? Which beginnings of a file does Claude Code take for front matter, and what ends a line of it?
2. **The body**: what do `` !`command` `` lines run, in which files, with whose allowing, and in which spellings?
3. **Places**: from where are skills, commands and agents taken beside the directory and those above it: below; beside it; in ignored folders and `node_modules`; above the repository; without git; in a home; by another spelling of `.claude`; through a link?
4. How long does it take to walk a big repository for the names, and what would count in the repositories here?

## Hypothesis and predictions
Written on 2026-12-27 before any was run.

- H1. The values of `name`, `description`, `argument-hint`, `when_to_use`, `version`, `license`, `color`, `model`, `user-invocable`, `disable-model-invocation` run nothing, a `` !`…` `` in them neither. `allowed-tools` lets a tool run unasked. An agent's `tools` does not.
- H2. Front matter begins at the first byte, or after a byte order mark. One after an empty line or other text is none.
- H3. `` !`command` `` runs in a skill and in a command as soon as it is used, before the model has it, when `allowed-tools` of the same file allows it, and is refused in `manual` when nothing does. Not in an agent, a rule or `CLAUDE.md`.
- H4. A block that begins with ` ```! ` runs the same. `` ! `x` `` with a space does not. An argument that brings the backticks (`!$ARGUMENTS`) does not either.
- H5. Skills of a folder below, and of one beside, are found once a file there was read; commands and agents of those are not. Those in a folder that git ignores are not found, `node_modules` among them; without git they are.
- H6. Above the repository's root nothing is taken but `.mcp.json`. Without git, skills of every directory up to the home.
- H7. On a Mac `.CLAUDE` is taken for `.claude`. A linked folder below is gone into.
- H8. nixpkgs is walked for the names in less than a second when the disk has been read before.

## Plan
`spikes/44-repository/whole.py` on `tap.py`: the installed Claude Code, a home and a configuration of its own, the model that stands in, this machine alone in reach. Each file has a command that leaves a file of its own. Beside each group one that is known to run.
`walk.rs`, a walk by names in as many threads as the machine has, on nixpkgs, linux and this repository's folder of clones, reading only.

## Success criteria
A file that is there or not, for each command. A key is taken for harmless only when it was tried and ran nothing. What was not tried counts.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
