<!-- part of the yajna skill, written by `yajna skill` -->

# Tasks and queries

- **Any `- [ ]` on any page is a task.** Put it beside what it is about. A loose one goes in `notes/tasks.md`: `yajna todo "<text>"
  --due fri -p 1` writes it, under its project's heading in a lab. It may end in `due:YYYY-MM-DD` and `p:1` (highest) to `p:3`.
- `yajna tasks` lists the open ones, numbered, overdue first (`--done`: ticked ones too; `--all`: every notebook here). `yajna
  todo done 3` ticks item 3 of that list, unless its line has changed since; `yajna todo done <words>` the one that matches.
- **From any directory**, `--in <notebook>[/<project>]` on `log`, `todo` and `tasks` names a notebook by its namespace: those in
  `~/.config/yajna/config.toml`, and every one yajna has run in (`yajna repos`). Without it, the notebook around you, else
  `default` in that file, else a choice. It is written to the main checkout, never to a branch's worktree, and committed
  there on its own unless the file had other changes. Nothing is pushed.

```
yajna show EXP-20261021-0k3m9x          # a page: its fields, links out and in, how often the log names it
yajna timeline MAT-0210                 # everything recorded about it, oldest first
yajna tree PRJ-0001                     # a project's experiments by theme, with outcome, runs and what led to what
yajna runs EXP-20261021-0k3m9x --by loss   # an experiment's runs by a metric
yajna serve --open                      # all of it in the browser, live, with search
```

Answer a question about earlier work from these, not from memory. The index they read is a cache outside the repo, brought
up to date by whatever opens it.
