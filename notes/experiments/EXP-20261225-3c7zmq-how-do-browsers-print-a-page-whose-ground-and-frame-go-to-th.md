---
id: EXP-20261225-3c7zmq
type: experiment
schema_version: 1
title: How do browsers print a page whose ground and frame go to the paper's edge
asks: "what Chrome, Firefox and WebKit do with a dark ground, a repeated frame and page numbers in print"
found: "negative (draft): only Chrome fills the paper and repeats a frame by CSS; Firefox leaves paper white, WebKit draws one frame over all pages. Pages made by a script print alike in all three"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: negative             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
review: pending
tags: [design]
---

## Question
The owner wants the guide printed as the web page looks: its ground to the paper's edge, the frame with its corners on
every page, colours. A browser decides much of that by itself. Which way of making a page does each of them keep?

## Hypothesis and predictions
Written before any print. The test page has a dark ground, a fixed frame, forty paragraphs, a contents list, and is
printed to A4 with backgrounds not asked for, unless it says otherwise.

| | Asked | Chrome | Firefox | WebKit |
|---|---|---|---|---|
| P1 | with `@page {margin: 0}` the ground of `html` covers every page, the last one whole | yes | yes | yes |
| P2 | `print-color-adjust: exact` keeps the ground when backgrounds are not asked for | yes | yes | no |
| P3 | what is `position: fixed` is on every page | yes | yes | no |
| P4 | padding with `box-decoration-break: clone` keeps text off each page's upper and lower edge | yes | yes | no |
| P5 | a table's `thead` and `tfoot` do the same as empty rows | yes | yes | yes |
| P6 | a margin box (`@bottom-center`) prints the page's number, over the ground, when the page has a margin | yes | no | no |
| P7 | with a margin on `@page` the ground of `html` still goes to the paper's edge | no | no | no |
| P8 | `target-counter` gives a contents list its page numbers | no | no | no |

## Plan
One page and one script, `runs/<run>/run.sh`: Chrome over its protocol (`design/tools/browser.py`), Firefox without a window
over geckodriver, WebKit by a small Swift program that prints a `WKWebView` to a file, without a window either. If one of them
cannot be asked without showing itself on the owner's screen, it is left out and said so. The PDFs are read as pictures.

## Success criteria
For each browser that can be asked, a way that keeps ground, frame and text off the edge on every page (P1, P3 and one of P4 and
P5), or the knowledge that there is none.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft (agent:claude, 2026-12-25), for the owner to approve.

What the browsers do, from [[RUN-20261225-3c85p3]] (Chrome for Testing 156, Firefox 159, this Mac's WebKit):

| | Chrome | Firefox | WebKit |
|---|---|---|---|
| P1 the ground on every page, the last whole | yes | **no**: white after the last line, and without backgrounds the first page is white with white text | **no**: white after the last line |
| P2 the ground without backgrounds asked for | yes | in part, as above | **yes** |
| P3 a fixed element on every page | yes | yes | no: one frame round all pages together |
| P4 cloned padding | yes | yes | no |
| P5 a table's head and foot | yes | yes | **no** |
| P6 a page number in a margin box | yes | no | no |
| P7 the ground in the page's margin | no | no | no |
| P8 `target-counter` | no | no | no |

In bold, what the predictions had wrong. By CSS alone Chrome has a way, Firefox one if backgrounds are turned on and its last
page stays half white, WebKit none; and no browser gives a contents list its numbers.

So the pages were made by a script, after the first run and before the second: a box of the paper's size for each page, with its
own ground, frame and number, filled block by block. In [[RUN-20261225-3hq957]] the guide's book printed so in all three, one box
to a page, without backgrounds asked for: 281 pages in Chrome, 284 in Firefox, 281 in WebKit, for each engine breaks its lines
in its own way and the script measures what is there. The pages looked at had nothing cut, and each of the 126 numbers in the
contents was right in all three. It takes 0.4 s.

The paper has to be the one that the page was made for. Chrome takes it from the page; when Firefox and WebKit were told
another one than the page's, the frame was cut or the paper was left white under it. The book therefore has a choice of paper
and says so.

Not tried: the browsers' own print dialogs, a printer, Safari itself (its engine was asked, from a program), a phone.
