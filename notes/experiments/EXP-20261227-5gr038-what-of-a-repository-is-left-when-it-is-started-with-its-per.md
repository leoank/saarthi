---
id: EXP-20261227-5gr038
type: experiment
schema_version: 1
title: What of a repository is left when it is started with its person's settings alone, and what its trust has to remember
asks: "with the person's settings alone, does anything of a repository's run, what of the person's goes on, and which files would a trust have to remember?"
found: "with the person's settings alone nothing of a repository's runs and CLAUDE.md is read; the person's own goes on but for servers of this folder alone; settings of two directories and every .mcp.json above are what a trust has to remember (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: [EXP-20261226-phcx0z]
created: 2026-12-27
author: agent:claude
review: pending
protocols: []
materials: []
tags: [confinement]
---

## Question
The owner chose (2026-12-27): until a folder is trusted, a session without a terminal follows its person's settings alone, and trust is remembered by content. [[EXP-20261226-phcx0z]] showed it for hooks, servers and variables of a repository's root. What it did not try, and the building rests on:

1. The whole command as the node would give it (`--setting-sources user --add-dir <folder>`, our `--settings`, our `--mcp-config`): does anything of a repository's run that Claude Code's pages name beside hooks and servers (a plugin that it enables, a skill or an agent with hooks, a plugin in its skills)?
2. What of the person's own goes on: their hooks, their servers for every folder and for this one, the server that we lend?
3. Can a session go on under the other rule than it was started with, both ways?
4. Which files are followed from a directory below the root: whose settings, whose servers? A trust has to remember those.
5. Can `CLAUDE.md`, which is still read, bring in a file from outside the repository?

## Hypothesis and predictions
Written on 2026-12-27 before any was run; Claude Code's own pages (permissions, settings, memory, plugins) say 1, 4 and the rules with `paths`.

- H1. Nothing of the repository's runs, by whatever file it is named, also not the plugins of an added directory: they need the `project` source.
- H2. The person's hooks go on, and their servers for every folder. Those that they added for this folder alone (`projects[<path>].mcpServers`, scope *local*) are lost, as `local` is off. Ours by `--mcp-config` goes on.
- H3. Yes, both ways: the transcript is the same and nothing in it names a source.
- H4. From a directory below: the shared settings of that directory alone, the local ones of the repository's root, and `.mcp.json` of every directory up to the root and of those above it.
- H5. Yes: `@../outside.md` is read with `-p`, as there is nobody to ask. It is text to the model and no program, and the agent could read the file by itself.
- H6. A rule with `paths` is not read from an added directory, and `AGENTS.md` is not either.

### Before the second round
What a trust remembers has to be found as Claude Code finds it, or a hook hides where nobody looks.

- H7. A skill is `.claude/skills/<name>/SKILL.md` and nowhere deeper; commands and agents are found at any depth, eight directories down too.

## Plan
`spikes/44-repository/follow.py`, on the pieces of `tap.py`: the installed program, a home and a config directory of its own, the model that stands in, this machine alone in reach and no keychain. Each case beside one as today, in which the same files do run, so that the rig would show it.

## Success criteria
A file that is there or not for each program; a word that a request has or not for each text.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft, on [[RUN-20261227-5hjtet]]. Claude Code 2.1.354, macOS, a model that stands in, no login.

1. **Nothing of the repository's ran with the person's settings alone** (H1): neither from its root, nor from below, nor in a folder that Claude Code has as trusted. Skills, agents and plugins were not there. As today seven programs ran; where Claude Code trusts the folder a plugin that the repository enables and one in its skills ran too.
2. The person's hooks, their servers for every folder and the one that we lend went on (H2). **The servers that a person added for this folder alone are lost.**
3. A session went on under the other rule both ways (H3).
4. From a directory below (H4 in part): the shared settings of that directory alone; the local settings of the directory **and** of the repository's root; every `.mcp.json` above, also one above the repository.
5. **H5 was wrong, for the better**: `@../outside.md` was not read, as today and now.
6. A rule with `paths`, `CLAUDE.local.md` and `CLAUDE.md` of the directories above are not read (H6). Neither was `AGENTS.md`, today or now, beside a `CLAUDE.md`; one alone was not tried.

7. A skill was found as `skills/<name>/SKILL.md` and no deeper; commands and agents up to nine directories down (H7, [[RUN-20261227-6cbdge]]).

8. As the node starts it ([[RUN-20261227-76r4y8]]): on the host and in both sandboxes the hook and the server of a repository did not run before the folder was trusted, and did after.

So a trust has to remember, for a session's directory: its two settings files, the root's local one, every `.mcp.json` from there up, and what skills, agents and plugins of the repository bring of hooks and servers.
Not tried: Linux; a login; hooks of a skill that is used; a marketplace that is not a directory.
