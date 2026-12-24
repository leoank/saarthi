---
name: yajna
description: Work in a yajna lab notebook (a repo with yajna.toml): record experiments, runs, log lines and agent sessions through the yajna CLI, following its conventions. Use whenever a task touches a notes/ vault, a PRJ/EXP/RUN page, or asks to record, reproduce or query lab work.
---

# yajna: the notebook

This repo holds a notebook: markdown pages under `notes/` with typed frontmatter, made and checked by the `yajna`
CLI. You write faster than its owner can read, so what you did has to be there to read, review and approve later. This
page is what every task needs. Each file in `references/` beside it is one topic whole: **read it before you do what
it covers**.

| Read | Before you |
|---|---|
| `references/reviews.md` | work outside a phase, answer a thread, close a phase, pre-review another's work |
| `references/experiments.md` | make, run or conclude an experiment |
| `references/runs.md` | record a run, or run one again |
| `references/decisions.md` | design something, record a decision, start a project |
| `references/data.md` | keep a file over a few MB |
| `references/worktrees.md` | work in a worktree or on a branch |
| `references/lab-pages.md` | touch a protocol, a material or a citation |
| `references/docs-and-sync.md` | write a document for people, or sync with Google Docs |
| `references/notebook.md` | make a kind of page you have not made, or fix what `yajna validate` says |
| `references/lessons.md` | make a lesson for a person, or change how lessons are taught |
| `references/tasks.md`, `ids-and-links.md`, `log.md`, `exchange.md` | write to another notebook; link, export, import, move a project out |

## A session that teaches

**If you were started as the teacher of a lesson** (`LSN-…`), you are not doing a task, and none of *Before you start*,
*Sessions* or *Log as you go* is for you. The lesson is your session's record. Open no session page, write no log line, set
no author, and change no file: everything you do goes through `yajna learn`. Do what `yajna learn brief` prints, and nothing
this page says a session does.

## Before you start

1. **Say who you are**: `export YAJNA_AUTHOR=agent:<harness>` (`agent:claude`), so that nothing you write carries the
   person's name. In a worktree with `.yajna/author` you are who that says.
2. **Read** the project page (`notes/projects/PRJ-…/README.md`, or `notes/README.md` in a project notebook): what is
   believed, what is open, what not to try again. Then `yajna tree PRJ-…`, and the phase or experiment you are asked about.
3. **Look at what is owed**: `yajna review todo` has the threads that wait for you.
4. Run commands from the repo's root, in its dev shell when it has one, with every argument given. A command's result is the
   last line of its stdout; what it says beside it (`note:`, `next:`, `error:`) is on stderr, and `next:` is what to do next.

## Sessions

Each task a person hands an agent has a session page, `AGS-…`: what was asked, what came of it, what was decided without
asking. A new request in the same conversation is a new session. A session that teaches a lesson opens no page: the
lesson is its record.

1. **Open it before the work**: `yajna new agent "<task>"`. Fill `model` and `harness`, and *Task* in a few lines.
2. **Keep it while you work**: *What happened* as you go, with every choice you made that the person might have made
   otherwise; `created_entities` and `edited_entities` current. Log at least once a day: `yajna log` keeps `active:`
   current, and a session with nothing for 3 days is **stale**. A day you logged without a session open that day fails
   `yajna validate`.
3. **Close it when the task is done**: `yajna agent finish "<closing line>"` (`--outcome failed` or `aborted` when it did
   not end well). It sets `outcome` and `finished` and logs the line. Never leave a finished session `pending`. One that
   waits for the person's answer is not finished: leave it `pending`, and log when you resume.

`yajna new agent` lists the stale sessions, as `yajna agent stale` does: usually work that was finished and not closed.
Close those you find. Read the page and the log lines around its last activity (`yajna show AGS-…`), then `yajna agent
finish --session AGS-… --outcome …`: `done` when they show the task finished, `aborted` when it was left partway, with
what was left in the closing line. Ask when you cannot tell, or when it may still be running in another worktree or on
another machine. Commit those apart from your own work (`docs(notes): stale sessions closed`).

## Phases

A project's plan is its phases: a `PHS` page each, with a *Goal*, a *Progress* checklist and *Notes*, listed on one line
of the project page's *Progress*. **A phase's work is a set of commits**: those that changed its page since it started, and
those its `commits:` names. What was committed in between does not matter, so work on several phases can alternate. The
phase's review reads exactly that set, and a commit in neither is work nobody reviews. Do this every time:

1. **Start it when you take it up.** Read the page (`yajna show PHS-…`), and before you change anything run `yajna phase
   start PHS-…`: the phase is `active`, and the review its work goes under is opened. Do not open another.
2. **Record every commit**, in this order:
   - commit the work, its tests and its documents;
   - `yajna phase claim PHS-…` for that commit (HEAD), or `yajna phase claim PHS-… <sha>…` for several: they are written
     into `commits:`, and the review moves to them;
   - tick the item on the phase's *Progress*, or add one the plan grew by; never delete an item that is done;
   - commit the page and the other notes (`docs(notes): …`). That commit changes the page, so it is the phase's by itself.

   Work and notes committed together need no claim. A commit that serves two phases is claimed on both; one that serves
   none, on none.
3. **Check it**: `yajna phase log PHS-…` lists the phase's commits. Claim what is missing; late is fine.
4. **Close it as soon as every item is ticked**, in the same session: `yajna phase done PHS-…`. The phase is `done`, its line
   on the project page is ticked and the review has all of it. Commit those pages, then have the review pre-reviewed.
   If you may not commit, say in your report that it is ready to close, with the command.
5. **A check only a person can make is theirs** (`Verified: …`, a week of real use, their data or hardware): never tick it on
   your own. When such items are all that is left, report which, and that `yajna phase done PHS-…` closes the phase once
   they are made. When the person says one is verified, or asks you to close the phase, tick it, noting that the check was
   theirs, and close it.

`yajna new phase "<title>" --project PRJ-…` adds a phase. `phase start` and `phase done` take `--at <commit>` when they were
run late. A page without `commits:` (older, or made by `phase migrate`) is read as `since..until`, so `since` is the commit
before its work and `until` its last, until the first claim makes it a set. A project page with a flat checklist
is turned into phases by `yajna phase migrate PRJ-…`, only when its owner asks.

## What waits for a person

- **Only a person approves, accepts and merges.** What you conclude or decide is a draft: an experiment you concluded, a
  protocol or a material you wrote carries `review: pending`, a decision `Status: proposed`. You never set them otherwise, and
  never rewrite one a person approved.
- **You never wait for it**, and may build on a decision you proposed: say in your report which work rests on it. Work outside a phase gets one review of its own, opened before the first change (`yajna review open
  HEAD..HEAD --project PRJ-… --title "<the work>" --about <ID>…`) and moved after each commit (`yajna review update REV-…`).
  Then go on with the next piece of work.
- **Answer every thread on your work**: `yajna review reply`, or fix it, commit, `yajna review address REV-… T<n> --commit <sha>
  "<what changed>"`. You resolve only threads you started.
- **Before the person reads it, another agent does**: the plugin's `yajna:pre-reviewer`, or a new session of your harness, as
  `references/reviews.md` says.

## Always

- Pages, IDs and counters come from the CLI, never by hand. Link pages as `[[ID]]`.
- **Log as you go**: a line when you start, when something surprises you, and when you finish, each naming the pages it is
  about. `phase` and `review` commands log nothing for you. Append to the log, never edit it.
- **Experiment before you decide.** What a design rests on and nobody has checked is an experiment, its predictions written
  before its run. When the runs answer it, conclude it.
- An experiment and a run say their own line, `asks:` and `found:`.
- Never delete a page (`abandoned`, `aborted`), and never remove data unless you are asked to.
- Commit as the repo's AGENTS.md says; by default only when asked. Stage by path, and `git commit --only <paths>` when
  others have work staged in the same tree. Never a bare `git stash`.

## Commands

```
yajna new experiment|run|phase|agent|… "<title>" [--project PRJ-…] [--experiment EXP-…]   # makes the page, prints its path
yajna log "<what happened, with [[IDs]]>"
yajna todo "<text>" [--due fri] [-p 1]; yajna tasks          # a loose todo; every open checkbox
yajna phase start|claim|log|done PHS-…
yajna review todo | list --open | show REV-… [--diff|--round|--fixes]
yajna review open|update|about|comment|reply|address|pre-review REV-… …
yajna run record RUN-… --env <VAR>… --outputs <file>…; yajna result --experiment EXP-… run.log --script <path>
yajna data add|get|push|status
yajna show <ID>; yajna timeline <ID>; yajna tree PRJ-…; yajna runs EXP-… --by <metric>
yajna agent finish "<closing line>"
yajna validate
```

`yajna <command> --help` has the rest, with examples.

## Before you report

1. `yajna validate` passes, and what the repo's AGENTS.md asks for. Nix sees only files git knows: `git add -N <new files>`
   before `nix flake check`.
2. Every phase you worked on was started, holds its commits (`yajna phase log`) and is closed if its items are ticked.
3. The review your work is under has its commits and a pre-review.
4. Your session is closed, or waits for an answer.
5. Say what you checked and what you could not, the review's ID, what is left for the person, and which uncommitted changes
   are not yours.
