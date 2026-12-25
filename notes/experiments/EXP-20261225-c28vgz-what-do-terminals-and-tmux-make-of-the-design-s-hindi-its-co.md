---
id: EXP-20261225-c28vgz
type: experiment
schema_version: 1
title: What do terminals and tmux make of the design's Hindi, its colours and its signs?
asks: "whether the TUI can draw the design's Hindi, colours and signs in kitty, Ghostty, Terminal.app and tmux, and how it finds out"                # what it asks; with found:, its line in lists
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-25
author: agent:claude-saarthi-design-system
protocols: []
materials: []
tags: []
---

## Question

The design hangs a Hindi word in the rule of a heading, has its own ground and colours, and signs for states and steps. The TUI is
to be built on them (the cleanup plan's phase G, item 7). `docs/design` says of kitty 0.51 that a word printed plainly loses its vowel
signs and that the text-sizing protocol (OSC 66) draws it whole, seen by kitty's rasteriser and nowhere else. Before the TUI rests on it:

1. How many cells does each terminal take for the words, and does the TUI's own count (`unicode-width`) agree?
2. What do tmux and Ghostty do with OSC 66, and can a program find out, before it draws, whether it will work?
3. Are the signs one cell everywhere, and do the colours survive tmux?
4. Does a terminal tell its background (OSC 11), so that the design's colours can stand on a ground that is not ours?

## Hypothesis and predictions

- **P1.** Printed plainly, the words take another number of cells in kitty than `unicode-width` says for at least half of them, so a
  row with one would be broken. If wrong, Hindi can be printed like any word.
- **P2.** kitty moves the cursor by 2 x w cells for `OSC 66;s=2:w=N`; tmux and Ghostty's parser swallow it, draw nothing and leave the
  cursor. So a cursor report asked for before and after it tells whether it works. If tmux printed its payload, asking would soil the
  screen.
- **P3.** Every sign of the TUI (`▸ ▹ ⊕ ⊗ × ❯ › ▾ ▐ █ ☐ ☑ ╭ ╮ │ ─`) is one cell in all three and by `unicode-width`, and tmux keeps
  24-bit colours in its grid.
- **P4.** tmux without a terminal attached does not answer OSC 11; the question must therefore end by itself. A question about the
  device (`CSI c`), which everything answers, closes it.

## Plan

One program, `spikes/32-terminal-design/probe.py`, writes each question to the terminal it runs in and reads the answers. It runs in a
tmux server of its own (`-L`, no configuration), detached. The same bytes go through kitty's own parser and rasteriser
(`kitty +runpy`, no window) and through Ghostty's (`libghostty-vt`, which the flake has). No window is opened and no screen recorded.
Terminal.app and WezTerm cannot be run without a window: their documentation, and it says so.

## Success criteria

The TUI can decide within 200 ms at its start whether to draw the Hindi, and is never wrong on the side of drawing it: where it is
not certain, the English stands alone.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
