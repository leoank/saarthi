---
id: EXP-20261227-nxk3yk
type: experiment
schema_version: 1
title: Which repository is a directory of, read from git's own files without git
asks: Which remote a directory is a checkout of, and where its top is, can be read from git's own files as git itself says it, for the ways in which people check things out
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-27
author: agent:claude
protocols: []
materials: []
tags: [labels, git]
---

## Question
A rule is to file sessions by the repository that they are in, on every machine. The node may have no git ([[EXP-20261224-g67txn]] reads the files for that reason), and a git that it has would run for each session, in a directory whose own settings may name programs. Is what the files say what git says? And do two people's
clones of one repository, by ssh and by https, come to one name?

## Hypothesis and predictions
Written before anything was run.
- P1. For a clone by any of the usual addresses, its subdirectories, a linked worktree, a worktree of a bare repository and a submodule, the `url` under `[remote "origin"]` of the common directory's `config` is what `git remote get-url origin` says, and the top is `git rev-parse --show-toplevel`.
- P2. It is another for `url.<base>.insteadOf`, which lies in the user's own configuration, and for a remote that an `include` brings: the first gives the address as it was written, the second none.
- P3. Host and path, without the user, the port, `.git` and the last slash, in small letters for the host alone, give one name for `git@host:a/b.git`, `ssh://git@host:22/a/b`, `https://user:secret@host/a/b.git` and `https://host/a/b/`. Two repositories never come to one.
- P4. A quarter or more of the checkouts on this machine have a credential, another remote than `origin`, or none.

## Plan
`spikes/48-remote/remote.py` makes each kind in a folder of its own, reads the files as the node would, and asks git beside it. P4 by counting, over the checkouts under `~/workspace/repos` of this machine, kinds alone: no address is printed or kept.

## Success criteria
P1 whole, or rules by remote need git. For P2 it is to be said in the guide. A credential that would leave the machine stops it.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
