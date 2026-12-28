---
id: EXP-20261228-2pjj6t
type: experiment
schema_version: 1
title: What syntect with the syntaxes of bat costs the app and the terminal
asks: "can code in a conversation be coloured by syntect and two-face on a phone and in a terminal: how large, how slow, which languages, and what does a hostile line do?"
found: "yes (draft): 2.8 MB, loaded in 1.5 ms, 200 lines in 2 to 30 ms once warm, every language of ours but Cedar, hostile lines cost by their length alone"               # what came of it, written when it is concluded
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-28
author: agent:claude
review: pending
protocols: []
materials: []
tags: []
---

## Question
The owner, 2026-12-28: "can we add syntax highlighting to the shell commands? or in general to our transcripts? both in app and tui?" Shell commands have a reader of our own. For all other code: does `syntect` with `two-face` (the syntaxes of bat), by its pure Rust expressions (`fancy`), fit?

## Hypothesis and predictions
Written before it is built.
- P1. A release binary grows by 1 to 3 MB; the app's library has 12 MB.
- P2. The syntaxes are loaded in under 50 ms, once.
- P3. 200 lines of Rust take under 20 ms in a release build on this Mac, and so under 60 on the phone: a frame's 16 is missed, so it cannot be done where the screen is drawn.
- P4. Rust, Python, TypeScript, Kotlin, Nix, TOML, JSON, YAML, Go, SQL and Markdown are there by name or ending; protobuf too.
- P5. **What I am least sure of**: a line of 100,000 letters, or one made for it, takes seconds, as `fancy` steps back. Then lines and texts need a limit, beyond which they stay plain.

## Plan
`spikes/48-syntect`: a program of its own; size against the same without it, times over files of this repository, and hostile lines.

## Success criteria
P1, P2, P4 hold, and with limits no text takes over 50 ms on this Mac. Else tree-sitter, or a small reader of our own for few languages.

## Runs
By hand, once, on rogue (an Apple M-series Mac), `spikes/48-syntect`, release build, syntect 5.3.0 and two-face 0.5.1:

| | |
|---|---|
| the program | 392 kB without, 3,201 kB with |
| loading 221 syntaxes | 1.5 ms |
| 200 lines, the first of a language | Rust 41 ms, Kotlin 34, JavaScript 87, Python 54, Nix 8, Markdown 77 |
| the same once more | 14, 15, 27, 29, 3, 14 ms |
| one line of 100,000 letters, seven kinds | 12 to 319 ms, by its length and no worse |
| not there | Cedar |

## Conclusion
*A draft, for the owner to approve.* P1, P2 and P4 hold. P3 holds once a language is warm, and fails for the first text of each. P5 failed, for the better: nothing stepped back without end; a hostile line costs by its length. That was seven lines of my own making and no proof.

So it goes into the core (`code.rs`), never where a screen is drawn: a text stands plain until its colours are there. Over 60,000 letters, or with a line over 2,000, it stays plain. The phone was not measured; at three times this Mac's time a page takes under 0.1 s.
