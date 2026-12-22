<!-- part of the yajna skill, written by `yajna skill` -->

# The daily log

```
yajna log "Started induction for [[EXP-20261021-0k3m9x]] with [[MAT-0210]], 0.2 mM. #bench"
yajna log --time 14:20 "Cells look stressed at 0.2 mM. Halving next time. Note for [[PRO-0012]]."
```

- **The log says what happened; a page says what is believed now.** Rewrite *Current belief*; put events in the log, not
  in a page's text.
- Lines are `- HH:MM text`, appended, never edited or reordered. Link everything a line is about.
- Log when you start, when something surprises you, and when you finish. An agent links its session page.
- Each author has a file per day, `notes/log/<year>/<date>.<author>.md` for an agent, so two never collide.
- `--in <notebook>[/<project>]` logs in another notebook of this machine, from any directory (see *Tasks and queries*).
  `-e` opens an editor, a line per paragraph.
- Photos and audio of the process go in `notes/log/<year>/<date>/` and are embedded from the line. What is the result
  of a run is an `ART` page instead.
