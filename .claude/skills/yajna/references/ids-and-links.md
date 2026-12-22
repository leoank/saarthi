<!-- part of the yajna skill, written by `yajna skill` -->

# IDs and links

- Every page has an `id`, and its file's name starts with it: `EXP-20261021-0k3m9x-escrt-timing.md`. What follows the
  ID is decoration: renaming the file breaks no link.
- **Counted IDs**, `PRO-0012`, are for what a notebook has few of and refers to by name: projects (`PRJ`), protocols
  (`PRO`), materials (`MAT`), equipment (`EQP`) and builds (`BLD`). `notes/counters.yaml` holds the counters.
- **Date IDs**, `EXP-20261021-0k3m9x`, are for every other type: the UTC date and six characters that sort by the time
  of day, so two branches never make the same one.
- The CLI allocates them. Never write, reuse or change an ID or a counter by hand. The one change there is, `yajna
  renumber`, settles a counted ID made on two branches.
- A command takes an ID in any case, or its beginning when no other page's begins so. An ID from before `yajna
  migrate-ids` still works in commands (the page keeps it as `previous_id`); write the current one in pages.
- Link with `[[EXP-20261021-0k3m9x]]`, or `[[EXP-20261021-0k3m9x|the timing experiment]]`. Pin a protocol's version with
  `[[PRO-0012@3]]`. Cite a paper with `@citekey`, from the bibliography. A link or a citation to nothing fails
  validation.
- Link into another notebook by its namespace, `[[growth/EXP-20261003-a7k2m1]]`, `[[growth/PRO-0012@3]]`. The namespace
  must be in `[repos]`; the target is checked when that notebook is on this disk. An ID field in the frontmatter
  takes one too.
- **An experiment and a run say their own line**, in their frontmatter: `asks:` (what it asks; a run: what was tried) and
  `found:` (what came of it; a run: what it showed). Every list shows them from there, so nothing is listed by
  hand on a project's or an experiment's page. `yajna new experiment` writes `asks:` from the question and `yajna
  result` a run's `found:`; the rest are yours to write. A notebook from before this keeps its lines on the parent pages
  until its owner runs `yajna migrate-lines`.
- A phase is listed on its project's *Progress*, `- [ ] [[PHS-…]] <what it is>`, by the command that makes it.
