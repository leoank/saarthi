---
id: EXP-20261209-gmkec8
type: experiment
schema_version: 1
title: Can the app take a session's turns and folded rows from saarthi_core over uniffi as fast as its Kotlin does today, on a long session on the phone?
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-09
author: agent:claude
protocols: []
materials: []
tags: [tui, android, core, uniffi]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: Can the app take a session's turns and folded rows from `saarthi_core` over uniffi as fast as its Kotlin folds them now
found: 'positive (draft): a view kept in the core and asked for rows by range costs about 1 ms per change at 5 000 items on the emulator, under the Kotlin''s 3 to 8 ms, while passing the whole list costs about 150 ms; the rows agree with the Kotlin''s'
---

## Question
Phase [[PHS-20261209-gmam6v]] moves the app's conversation logic from Kotlin into
`saarthi_core` so that `saarthi tui` shares it: pairing a tool call with its result, a
prompt and what followed as a turn, folding a turn, the prompt map. Today the app gets the
items from the core once per event and folds them in Kotlin, in memory, on every change
(`entries`, `turns` and `folded` in `android/agents/.../Session.kt`). If the folding moves
behind uniffi, every change copies items or rows across the FFI. Can the app take its rows
from the core as fast as it computes them now, for a long session, on Android? And which
shape of core API keeps it so: a pure function over the whole list, or a stateful view in
the core that the app asks for a range of rows?

## Hypothesis and predictions
H1: a stateful view in the core (it holds the items; the app pushes events and asks for the
rows it shows, by range, with the turns it has open) costs about what the Kotlin does now,
well under a frame (16 ms) per change on a session of 5 000 items, because only a screen of
rows crosses the FFI.

H2: a pure function over the whole list (`rows(items, open)`, called on each change) costs
more, since the whole item list crosses twice per change; we expect it over a frame at
5 000 items, under at 500.

If H1 is false (the view itself is slow across uniffi), the folding stays in Kotlin for the
app and the TUI ports it to Rust on its own, with a shared test fixture keeping the two in
step; the phase's core items shrink to what is not per-frame (Markdown, the filter, history
grouping, pending summaries).

## Plan
1. A RUN page and script before probing. A recorded session of about 5 000 items (one of
   the demo recordings, or a real long session exported as events) and one of 500.
2. In the core, behind a feature used only by the run: a port of `entries`, `turns` and
   `folded` as (a) `rows(items, open_turns)` and (b) a `ConversationView` object with
   `push(event)`, `len()`, `rows(from, count)`, `toggle(turn)`; unit-tested against the
   Kotlin's results on the same recording (same rows in the same order).
3. An instrumented test in the app (`connectedAndroidTest` on emulator-5590) timing, for
   each size: the Kotlin as it is, (a) and (b), on the first load and on each of 200
   events appended one by one; median and 95th percentile per change.
4. The same on the owner's phone only if the owner installs the test build; the emulator's
   numbers are recorded as the emulator's.

## Success criteria
- (b) at 5 000 items: 95th percentile per change at most the Kotlin's plus 2 ms, and under
  8 ms, on the emulator. Then the phase moves the folding into the core with (b)'s shape.
- (a) and (b) agree with the Kotlin row for row on both recordings, or the differences are
  listed and decided.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.

Draft (agent:claude, 2026-12-09), for the owner to approve. Positive: H1 and H2 both held
on the emulator ([[RUN-20261209-gqgmw3]]).

- A view kept in the core is cheaper per change than the app's Kotlin today: at 5 000
  items, 1.0 / 1.3 ms p50 / p95 against 3.7 / 7.8 ms (synthetic) and 0.8 / 1.0 ms against
  2.6 / 3.1 ms (a real session), because the core rebuilds the rows in Rust and only a
  screen of rows and the prompt map cross. It meets the success criterion with room.
- A function of the whole list is ruled out: the items crossing the FFI each call cost
  about 150 ms at 5 000 items (11 to 16 ms at 500), far over a frame.
- The port agrees with the Kotlin row for row (kind, item, open, key) on both fixtures and
  sizes, after one porting slip (an eager `unwrap_or`) that the run caught.
- So phase [[PHS-20261209-gmam6v]] moves the folding into the core in (b)'s shape: the
  session's items stay in the core as they stream in (they cross to the app once today,
  which the view's load time measured, about 117 to 150 ms for 5 000 items; in the core
  they would not cross at all), and the app and the TUI ask it for rows by range, the
  prompt map and turn toggles. Item 4 (the open session in the core) is then what makes it
  pay, so items 3 and 4 belong together.
- Not measured: a phone (the emulator only), and Compose's own cost of drawing the rows,
  which does not change with where they are built.
