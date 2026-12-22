<!-- part of the yajna skill, written by `yajna skill` -->

# Working in parallel

Several agents can work on one notebook, each in a git worktree on a branch of its own.

```
yajna worktree PRJ-0003 aero-map        # branch <project>/aero-map in its own worktree, with its own author
yajna validate --against main           # before merging: a counted ID made on both sides?
yajna renumber PRJ-0004                 # the fix, on the branch: the next free ID, every link rewritten
```

- **One agent a worktree, one project a branch.** Two agents never work on one project at once; split it by experiment, and
  let one branch edit the project page. Stay inside your branch's project.
- **`.yajna/author`** at the root names the agent of a worktree. Do not set `YAJNA_AUTHOR` over it, unless you are
  pre-reviewing another's work there.
- **What is shared is made on `main`**: projects, protocols, materials, equipment and builds. Experiments, analyses and runs are
  made on the branch; their date IDs never collide.
- **Merge `main` into the branch** before you allocate a counted ID there, and daily while it lives. In a conflict on
  `counters.yaml` take the larger number of each; `flake.lock` is made again with `nix flake lock`, never by hand.
- **Before you report a branch as ready**: `yajna validate --against main`. It fails on a counted ID made on both sides, a shared
  page changed on the branch, and a branch that changes more than one project. Renumber on the branch, commit, then
  merge: after a merge nobody can tell which link meant which page.
- Todos go on the page they belong to, not in `notes/tasks.md`, on a branch.
- Never a bare `git stash`: worktrees share the stack.
