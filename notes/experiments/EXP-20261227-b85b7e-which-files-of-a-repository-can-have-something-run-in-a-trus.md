---
id: EXP-20261227-b85b7e
type: experiment
schema_version: 1
title: Which files of a repository can have something run in a trusted folder, and which of their text runs nothing
asks: "which files in and around a repository can have something run in a trusted folder, and which text of a skill, a command or an agent runs nothing?"
found: "only plain `key: text` lines with 13 known keys run nothing, and a body without a `!` command; a skill is taken from wherever a file was read, node_modules, .git and links too; a walk by names takes 0.4 s for nixpkgs (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261227-5gr038]
created: 2026-12-27
author: agent:claude
review: pending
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
Draft, on [[RUN-20261227-b8te7j]] and [[RUN-20261227-bxarxx]]. Claude Code 2.1.354, macOS, a model that stands in, no login.

1. **Keys** (H1 held): `name`, `description`, `argument-hint`, `when_to_use`, `version`, `license`, `author`, `color`, `model`, `effort`, `tools`, `user-invocable` and `disable-model-invocation` ran nothing, with a command as their value. `allowed-tools` let a command run that was refused without it; an agent's `tools` did not. With such a value `user-invocable` took the skill from the list, so there it was not used.
2. **Front matter** (H2 in part): after a byte order mark and with other line ends it is one, after an empty line or a text it is none. A lone carriage return ends a line in it, and a merge key (`<<`) brings hooks, as the review's escapes do.
3. **A command in the body** (H3, H4 held) runs in a skill and a command as soon as it is used, when the file's own `allowed-tools`, a rule of the person's or the repository's, or `acceptEdits` allows it; also in a comment and in a block of code. Else it is refused, and nobody is asked. Not in an agent, a rule, `CLAUDE.md` or an output style; not by an argument.
4. **Places** (H5 held, H6 in part): a skill below is found once a file there was read, in `node_modules`, in `.git`, in `.claude/worktrees` and through a link that leads out of the folder; not where git ignores the folder, unless the session is in it. Commands, agents, settings, servers and plugins below are not. **Above, without git, skills, commands and agents of every directory up to the home**, whose own are not; in a repository none above its root. `.CLAUDE` is taken for `.claude` (H7).
5. **Time** (H8 held once the disk has been read): nixpkgs, 90,000 names, 0.4 s in four threads, and 0.7 s and more in one, eight or sixteen. The very first walk of Linux took 9 s.
6. **How often a pull asks**: over the last 200 commits, or all, of six repositories here, 840 in all, 3 (settings of one), where 19 touched a `.claude`. Five of the six have only a skill that is a text.

So all counts but a `.md` whose front matter is such lines and whose body has no `` !` `` and no ` ```! `.
Not tried: Linux; a login; `context: fork`; `paths` of a rule; output styles of a plugin; what the next version brings.
