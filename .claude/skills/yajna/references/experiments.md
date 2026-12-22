<!-- part of the yajna skill, written by `yajna skill` -->

# Experiments and conclusions

- **Write what you expect before you look.** *Question*, *Hypothesis and predictions*, *Plan* and *Success criteria* are filled
  before the first run. `asks:` is the question in one line.
- `status` moves `planned`, `active`, `paused`, `concluded`, `abandoned`. Never delete a page: `abandoned` (a run: `aborted`)
  is the record.
- `influenced_by` names the experiments that led to this one, the dead ends above all. The first of `tags` is its theme,
  the row it has in the project's tree.
- **When a design rests on something nobody has checked against the real thing** (what an API returns, a file system, a
  size, a speed), make an experiment of it and run it before building on it.
- **Conclude what the runs answer**: *Conclusion* says what was found, resting on which runs, and what it means for the
  project; `status: concluded`; `outcome` is `positive`, `negative`, `inconclusive` or `infra` (it was
  about tooling or set-up rather than a hypothesis); `found:` is it in one line. Do not leave finished work `active`, waiting for someone.
- An agent's conclusion is a draft: it carries `review: pending` until a person approves it, by itself or with the review
  of the work it is in. An agent never rewrites an approved one; a new finding goes into a new experiment that names
  this one in `influenced_by`.
- `yajna checkrefs [<page>|<dir>|<file>.bib]` asks doi.org and Crossref whether the papers you cite are real.
