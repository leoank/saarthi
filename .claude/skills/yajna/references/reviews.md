<!-- part of the yajna skill, written by `yajna skill` -->

# Reviews and approval

A review is a `REV` page: a set of changes, and threads on their lines. An agent's work always goes under one, and **the
review never holds up the next piece of work**: it holds up nothing but a merge, and its reader comes to it when they
can.

## Which review

- **Work in a phase** goes under the phase's review. `yajna phase start` opens it; `phase claim` and `phase done` move it.
- **Work outside a phase** gets one review per piece of work. Look first (`yajna review list --open`, `yajna review todo`) and
  go on with one that is unfinished. Otherwise, before the first change: `yajna review open HEAD..HEAD --project PRJ-…
  --title "<the work>" --about <ID>…`, where `--project` keeps other projects' commits out of it and `--about` names what
  the work serves (`yajna review about REV-… <ID>…` adds to it). On a worktree's branch, `yajna review open <branch>`.
  After each commit, `yajna review update REV-…`.
- **Anything can be reviewed**, now or later: a branch, a range `<sha>..<sha>`, a page, a run (against the run before it),
  an experiment (from its creation to its last run), a phase.

Link the review from your session page and your log.

## Threads

```
yajna review show REV-…                                  # its threads; --diff the changes, --round what came since
                                                         #   the last update, --fixes each fix on its own
yajna review comment REV-… --at code/x.py:120-126 "<text>"   # on lines; --at <path>#<heading>; no --at: the whole review
yajna review reply REV-… T3 "<text>"
yajna review address REV-… T3 --commit <sha> "<what changed>"
yajna review todo                                        # the threads you owe an answer
```

- **Answer every thread on your work**, whoever started it: `reply`, or fix it, commit, and `address` it with that commit,
  one commit a fix where you can, since the reader reads each on its own. Run `yajna review todo` when you start and before
  you report.
- A person resolves threads. An agent resolves only one it started itself, once the fix holds.
- A comment on lines not committed yet is anchored `@ work`: change them, commit, `yajna review update REV-…` moves it to
  the commit, and address it.
- `review update` re-anchors open threads as lines move. One whose lines are gone is `outdated`; answer it like the rest.
- A line of a thread is dated and never edited.
- **Fixing a past range after other work has landed**: `git worktree add ../fix-REV-… -b fix/REV-… <head>`, fix there,
  address with those commits, and tell the reader to run `yajna review update REV-… --to fix/REV-…`, so the next
  round is the fixes alone, and to merge the branch.

## Pre-review

A person reads a review once; make that short. When you close a phase or finish a piece of work, with its commits in the
review:

1. **Have it read by another agent with a fresh context**, never by yourself: in Claude Code the plugin's `pre-reviewer`
   agent (`yajna:pre-reviewer`), elsewhere a new session of your harness, given the review's ID and the list below.
2. **Answer its threads** as you would a person's. When you disagree, say why.
3. **Send it back** to resolve those it started whose fix holds, and to record its pass. Two rounds are enough; leave a
   real disagreement open for the person.

The pre-reviewer works as `YAJNA_AUTHOR=agent:<harness>-reviewer`, in a worktree too. It reads the review, its diff, its
target and what it is about, runs the repo's cheap checks, and starts a thread for each real problem: a bug, behaviour
nothing tests, a claim the runs do not carry, a ticked item whose work is missing, a decision without its record. It ends
with `yajna review pre-review REV-… "<what you read and ran, what to look at first>"`. It changes nothing but the review,
and never resolves another's thread, approves, requests changes or merges.

## Approval

**Only a person approves**, a review, a page or a decision, and only a person merges.

- `[review] sign` in `yajna.toml` lists what of an agent's work waits for one: by default `conclusion` (an experiment it
  concluded), `protocol` and `material`; a notebook may add `experiment`, for every experiment page an agent writes.
  Such a page carries `review: pending` until it is approved. The rest, log, sessions, runs with a script and a
  commit, code that passes its checks, needs no flag.
- `yajna review approve REV-… [REV-…]` approves reviews whose threads are settled, and with each the pending pages of its
  target, its `about` and its diff. `yajna approve <ID>…` approves pages without a review, `yajna adr accept <path>` a
  decision. The page then says who, when and in which review.
- `yajna review inbox` lists what waits, first what unblocks most; the app's *Reviews* shows the same.
- `yajna review merge REV-…`, from the branch it goes into, merges an approved branch that validates against it. It refuses one
  that changed since it was approved: `yajna review update REV-…`, and approve what came since.
- An agent never edits a conclusion or a decision a person has approved. A new finding is a new experiment, a changed
  decision a new record.
