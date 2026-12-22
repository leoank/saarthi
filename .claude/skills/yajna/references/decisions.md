<!-- part of the yajna skill, written by `yajna skill` -->

# Designs and decisions

- **A new project starts with an interview, not a guess**: `/yajna:project <brief>`, or the `code-`, `bio-`, `ml-` and `hardware-`
  one, reads the notebook, asks its owner until the question, the scope, what success is and the risks are pinned down,
  and only then makes the pages. Without the plugin, do the same: read, ask, then make them.
- **A code project's design lives with its code**: `docs/architecture.md`, kept as the system is, and `docs/decisions/`, a numbered
  record a decision and a row each in its `README.md`. In a lab both are under `code/<slug>/`, which `yajna new project
  "<title>" --code` makes, with a flake that is an input of the lab's; `git add` it before any `nix` command, and lock both
  (`nix flake lock ./code/<slug> && nix flake lock .`).
- **What is the owner's to decide**: scope, trade-offs, what to depend on, what users will see. Ask with the options and a
  recommendation, in rounds, since one answer changes the next question. Settle conventional details yourself and say so.
- **Every decision that shapes the design is a record** (`ADR-0007-short-title.md`), with the alternatives and why not. Never
  rewrite an accepted one: a new record supersedes or amends it, and the old one's row says so.
- **An agent's record is `Status: proposed`**, its row too, unless the person made the decision in the conversation. A person
  accepts it: `yajna adr list`, `yajna adr accept <path>`, or *Accept* in the app.
- **An agent may build on a decision it proposed** without waiting for it to be accepted, and says in its report which work
  rests on which. When the person decides otherwise, a new record says so and that work is changed.
- A feature too large for a section of the architecture has a design document of its own, linked from there.
- **An experiment for each assumption** the design rests on that nobody has checked, run before the step that depends on it. Its
  predictions say which result changes the plan. See what another system really returns before designing a round trip
  on it.
- **The plan is phases**: a page each, its *Goal* what it is for, its *Progress* a step an item, naming the experiment that
  takes the risk out of it.
- **When an approach is dropped**, a line in the project page's *Lessons* (*What not to try again* on a research project): what
  was tried, why it failed, with links.
- The project page opens with an *Introduction* for a reader who has never heard of it; *Current belief* and *Open questions* are
  rewritten as they change.
