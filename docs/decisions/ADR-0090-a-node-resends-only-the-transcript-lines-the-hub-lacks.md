# ADR-0090: A node resends only the transcript lines the hub has not acknowledged

Status: accepted (ank, 2026-12-24); amended by ADR-0099, ADR-0101
Date: 2026-12-16
Amends: ADR-0020

## Context
A node follows each live session's transcripts from their first byte when it starts, so the
hub gets what it missed (ADR-0020); the hub stores a transcript line once per session by its
uuid and ignores it when it comes again. After rogue's node restarted on 2026-12-16 it had
55,117 events to send, and ten minutes later 32,226 were still not acknowledged, with live
updates queued behind them (phase [[PHS-20261214-rk9bm8]] item 20). [[EXP-20261216-jbnhg2]]
measured it: a restart there resends 264k lines, 831 MB, every one already stored, while the
node and the hub drain a link at 6,000 to 15,000 events a second over loopback and SQLite
with the hub's schema stores 7,800 to 17,000 a second. The path to the hub was slow that day
(about 120 KB/s), but at any speed resending 831 MB the hub has is the waste.

## Decision
- **The node remembers how far the hub has acknowledged each transcript file**: each
  transcript line's event carries, on the node only, the file and where the line ends; when
  the hub acks the event the file's mark moves there. The marks are written to
  `transcripts-acked.json` in the node's state directory every three seconds and when it
  stops.
- **A restarted node still reads every file from its start**, for the usage totals, titles
  and background shells it derives from the whole file, but sends only the lines past the
  mark.
- **A line counts once acknowledged**: one sent but not acked when the node stopped is sent
  again. A hub that reports nothing stored for the node (a new hub, or its database lost)
  clears every mark; a file shorter than its mark was replaced and goes whole.
- *Since 2026-12-25* so does a hub that reports less than it had acknowledged, and a cleared mark stays as
  nought: the marks name every file the node has begun to read, and one longer than its mark is
  read when nobody follows it. They are kept in `transcripts.json`, so that a node of 0.29 that runs again
  does not take them for its hub's.

## Alternatives considered
- **The hub says what it has**: a request listing a file's line ids, or probing at growing
  distances from its end, answered before the node sends. Exact even when the node's state
  is lost, but a new call on every start, made before the link is up, and many ids per file.
- **The hub stores faster** (batched writes, `synchronous=NORMAL`): measured to gain little,
  and it would still carry 831 MB over the link on every restart.
- **Following from the end** of each file at start: loses whatever was written while the
  node was down, which is what the backfill is for.

## Consequences
- A restart sends what was written while the node was down, and the lines it had not yet
  had acknowledged; nothing else.
- A node that loses its state directory resends everything once, as before.
- A line the node's buffer dropped when full (its cap) is never resent, as before: the mark
  moves past it with a later ack.
