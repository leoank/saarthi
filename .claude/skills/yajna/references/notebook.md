<!-- part of the yajna skill, written by `yajna skill` -->

# The notebook and its pages

Everything under `notes/` is the notebook: pages in markdown with YAML frontmatter, made by the `yajna` CLI and
never by hand. `yajna.toml` at the root of the repo says which of two shapes it has. A **lab** (`yajna init lab
[dir]`) holds many projects and what they share: protocols, materials, equipment and builds. A **project
notebook** (`yajna init project "<title>"` at the root of a code repo) is one project's: `notes/README.md` is its
page, `PRJ-0001`, with its experiments, runs and the rest beside it, and `docs/architecture.md` and
`docs/decisions/` unless the repo has them. It has no protocols, materials, equipment or builds of its own and links
to the lab's. The commands, IDs, templates and schemas are the same in both; in a project notebook `--project` is
never needed.

```toml
shape = "lab"             # or "project"
namespace = "mylab"       # this notebook's name in links from others
author = "ada"
timezone = "Europe/London"
bibliography = "references/library.bib"

[repos]                   # the notebooks this one links to, by namespace
growth = "github:ada/growth"
```

## Making a page

```
yajna new project "Archaeal division under confinement"
yajna new phase "First growth curves" --project PRJ-0001
yajna new experiment "Does confinement change ESCRT timing?" --project PRJ-0001
yajna new run --experiment EXP-20261021-0k3m9x --kind bench
yajna new analysis "Ring constriction timing" --project PRJ-0001
yajna new artifact "Time-lapse 2026-10-15" --project PRJ-0001
yajna new protocol "Sulfolobus transformation"
yajna new material "Strain xyz" --kind strain
yajna new equipment "Spinning disk"
yajna new build "Bench camera rig" --project PRJ-0004
yajna new doc "Committee meeting" --kind meeting --dir thesis
yajna new agent "Plate layout draft"
```

Each fills a template and prints the new page's path. Fill every section and replace its placeholder lines (`If H1 is
true we expect ...`, an empty `1. `); keep the one-line instructions under headings such as *Runs*. Where a page
goes:

| Page | Path |
|------|------|
| `PRJ` | `notes/projects/PRJ-0001-<slug>/README.md` |
| `EXP`, `RUN`, `ANA`, `ART` | the project's `experiments/`, `runs/`, `analyses/`, `artifacts/` |
| `PHS`, `REV`, `LSN` | the project's `phases/`, `reviews/` and `lessons/`; a review or a lesson of no one project's work in `notes/reviews/` or `notes/lessons/` |
| `PRO`, `MAT`, `EQP`, `BLD`, `AGS` | `notes/protocols/`, `materials/`, `equipment/`, `builds/`, `agents/` |
| `DOC` | the `--dir` given, `notes/docs/` without one |
| the log | `notes/log/<year>/<date>.md`, a file per day per author |

Files that belong to one experiment or run (scripts, `results.tsv`, figures) go beside its page, in a directory
named by the bare ID: `experiments/EXP-20261021-0k3m9x/`.

## What a command prints

Its result is on stdout and nothing else is: for a command that makes one page, the page's path is the last line
(`f=$(yajna new … | tail -1)`). What it has to say about it begins `note:`, `next:`, `warning:` or `error:` and is on
stderr; read both. Every list takes `--json`; whatever renames, moves or removes takes `--dry-run`. The exit code is 0
when it is done, 1 when it failed or found problems, 2 when the command line was wrong. On a terminal a missing
argument is asked for, with completion, and `yajna` alone is a menu; without one a missing argument is an error.

## What `yajna validate` checks

Run it before a commit; CI runs it too. It holds every page to its schema and the notebook to the rules here that can
be checked:

- every ID, link, citation, protocol pin (`PRO-0012@3.s4`) and file a page names exists;
- pages sit under their project, dates are days that exist, log lines are `- HH:MM text`;
- an experiment with runs has its question, hypothesis, plan and success criteria, and a concluded one its
  `outcome`, `found:` and conclusion;
- a finished compute run records its `commit` (or `unknown`, with why under *Notes*), an agent's has a `script` that
  can be run, and no run's `env` names a credential;
- each day an agent logged has a session of its own open that day, and a finished session has `finished` and a
  `harness`;
- a page an agent wrote that waits for a human carries `review: pending`, and an approved one says who approved it;
- an approved or merged review has no unsettled thread, and a decision record agrees with its row;
- a lesson's blocks are numbered in order and each is of its kind, the learner's never by an agent, and its claims name
  claims, blocks and places that are there.

A `note:` names what waits to be closed (a phase with every item ticked, an open review of a phase that is done) and
fails nothing. A page that breaks a rule is still found, shown and linked. A notebook being filled in from before
passes with `yajna validate --since YYYY-MM-DD`, which holds only pages made and logs dated from that day on.
