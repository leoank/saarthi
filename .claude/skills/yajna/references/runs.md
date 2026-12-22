<!-- part of the yajna skill, written by `yajna skill` -->

# Runs

A `RUN` page is one execution worth a record: `kind: compute` for anything a machine executed, `bench` for a session at
the bench. One page per result the experiment's conclusion will rest on, not one per command.

```
yajna new run --experiment EXP-… --kind compute          # then write its script, at the path its page names
yajna run record RUN-… --env <VAR>… --outputs <file>…    # commit, machine, variables, hashes of what it made
yajna result --experiment EXP-… run.log --script <path>  # or, for a run that prints numbers: all of it at once
```

## A run can be made again by someone who has only the repo

1. **`script`** in the frontmatter names an executable, relative to the root of the repo: `runs/RUN-<id>/run.sh` beside
   the page. The run's ID is not known before the page is, so make the page first. `yajna new run --script <path>` writes
   a stub there.
2. The script runs from the root, inside the project's dev shell (`nix develop ./code/<slug> -c <script>`), pins or derives
   what it needs (data paths, seeds, model versions, variables), and writes to `$YAJNA_RUN_DIR` when yajna runs it and
   beside itself otherwise, as the stub does; never outside the repo, but under a root named in `env`.
3. **`yajna run record`** writes the full `commit` it ran at (HEAD, or `--commit <sha>`; `unknown` when it cannot be found,
   with why under *Notes*), the machine as `host` (`--host gpu1` for a run that ran there), the variables it needed from
   outside git as `env` (`NAME` takes the value here, `NAME=VALUE` another; never a credential) and the files its result rests
   on, hashed, as `outputs`.
4. `asks:` says what was tried and `found:` what it showed. *Notes* has what was done and how it differed from the plan, and
   *Reproduce* what the script cannot control: hardware, network, time.
5. A run made by hand, a probe in a shell, says so under *Notes*. An agent's always has a script that gets as close as it can.

The author of a run is whoever executed it.

## Runs that print numbers

When many runs give comparable numbers (a sweep, a benchmark), the script prints one line:

```
===RESULT=== {"loss": 0.42, "steps": 3000, "tag": "baseline"}
```

`yajna result --experiment EXP-… run.log --script <path>` writes the `RUN` page from it, recorded as above, and a row in the
experiment's `results.tsv`, which is kept in git and gains a column for each new key. `yajna runs EXP-… --by loss` sorts
them.

## Running one again

- `yajna run shell RUN-…` opens the project's dev shell in a worktree at the run's commit, with the run's directory copied in
  (`--working-tree`: as it is on disk now) and its `env` set. `-c "<command>"` runs one command there. It says what does not
  line up: a script that did not exist then, another machine, a path missing here.
- `yajna run reproduce RUN-…` runs the script there into a new run, with `reproduces` and a `verdict`: `reproduced`, `differs` or
  `failed`, by the hashes of `outputs` and the metrics (`--tolerance <rel>` for numbers). It needs a run that recorded
  either. Outputs under an `env` root need `--out-root VAR=<scratch dir>`, so it never writes over the original's.
- `yajna run diff RUN-a RUN-b` shows what differs between two. `yajna run clean` removes the worktrees.
- `--on <host>` (alone: the run's own) does `shell`, `reproduce` or `clean` on another machine over ssh, driven from here: in
  the checkout `.yajna/hosts.toml` names (`[gpu1] root = "~/mylab"`, `ssh = "-A"`; not committed), cloned when it is
  missing. The commit must be pushed. The new page and its outputs come back here. That machine needs git, tar and Nix, not
  yajna.
