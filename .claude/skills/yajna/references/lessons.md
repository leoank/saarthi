<!-- part of the yajna skill, written by `yajna skill` -->

# Lessons

A lesson, `LSN-…`, is what one person asked to understand about the codebase and how an agent taught them: a page with
the goal, what they held at the start, the plan and what was established, and beside it `LSN-…/blocks.jsonl`, everything
that was said. `yajna learn start "<goal>"`, or *Start a lesson* in the app, makes one; an agent's session teaches it.

- **The teacher is an agent, the learner a person.** The teacher writes with `yajna learn post` and never the learner's side,
  as an agent never approves. The learner answers in the app, or with `yajna learn answer`.
- **A session that teaches opens no session page and writes no log line.** The lesson is its record, with the session's ID on
  it. Its rules are what `yajna learn brief` prints.
- **What was said is never rewritten.** `blocks.jsonl` is appended to by the commands and the app alone.
- **A claim is a line a person may correct**: `- C1 <one statement, true without the lesson around it>` under *Claims*, with
  lines for what it `rests on`, where the repository says it (`at`), the block it is `from` and who recorded it (`by`). Its
  name elsewhere is `LSN-…#C1`. A number is never given twice.
- **How lessons are taught here is the notebook's to change**: `yajna learn method --sources` lists the parts of the method, and a
  file of the same name in `notes/lessons/method/` replaces one.
- **Learning gates nothing**: a lesson on a review does not hold up its approval.
- **Lessons are committed by their owner**, or not at all: a lesson holds what somebody got wrong. A notebook that wants its
  lessons private ignores `notes/lessons/` in git, and links them from no page it commits: the link leads nowhere in another
  checkout.
