# ADR-0101: Nodes send facts, and the harness's own lines beside them as records

Status: proposed; amended by ADR-0104
Date: 2026-12-24
Amends: ADR-0007, ADR-0019, ADR-0020, ADR-0063, ADR-0065, ADR-0088, ADR-0090

## Context
An event is a harness's JSON as it wrote it, and the hub, the core and `ctl` each parse it. A second
harness would be parsed in each. A turn's end is guessed in several places: `AwaitTurn` answered 161 of
3,505 prompts with the end of a later turn ([[EXP-20261224-k2gsd2]]), and a Stop hook comes before the
turn's last lines in every turn at a terminal ([[EXP-20261224-j0e9jr]]). [[EXP-20261224-mey4tg]] put the
reading behind a harness (ADR-0100) and ran the rule for a turn's end as one machine over 107 recorded
turns.

## Decision
**A node sends facts** (`saarthi.event.v2`): an item, a turn, usage, a state patch, a request and its
closing. The hub and every client read those and never a harness's words. Each is an upsert by a key of
its own: an item by its id, a turn by its id, usage by its message (the largest output counts, as a
message is written as several lines), a request by its id, a patch by what it sets. An item said again
adds the fields it has and leaves the others, so a call, its result and what a hook knew of it are three
facts of one item.

**Records go beside them**: `Record{kind, id, bytes}`, for a restore and for reading again. Clients
never get one.

| kind | id | what |
|---|---|---|
| `line` | the line's own | the lines a conversation is chained through (`user`, `assistant`, `system`, `attachment`) |
| `hook` | the node's | the bodies of Stop, StopFailure, UserPromptSubmit, SessionEnd and Notification |
| `before` | the call's | a file's text before an edit, only where the call's line has null for it (365 edits, 15 MB, on the live record) |

The bodies of PreToolUse and PostToolUse are neither stored nor sent: 97% of them is in the lines, and
nothing read them. What no line has goes on the call's item: how long it took, its permission mode, the
context window. `before` is a record and not a field because every client that opens a session is sent
its items, and one of these can be a whole file. The hook and the line come in either order, so the node
keeps the text until it has read the line, and drops it when the line has it.

**What `seq` is.** The hub's, per session, given on arrival, rising, never reused. It numbers arrivals
and not facts: one `Event` is one record with all the facts read from it, or facts the node alone knows.
So `Event.facts` is repeated, where the plan had one fact an event, and a better parser that finds two
facts where there was one moves no cursor.

```proto
message Event {
  string session = 1;  uint64 seq = 2;  int64 time_ms = 3;
  string from_record = 4;      // empty for what the node alone knows
  repeated Fact facts = 5;     // none for a line that says nothing to a person: it has a seq all the same
}
```

- Clients page, resume and wait by it. A fork's own starts after its point (ADR-0099).
- The link has a sequence of its own, per node and from the clock (ADR-0019), for acks alone; no client
  sees it. ADR-0090's marks work on it as before, for the lines.
- A client's stream begins with an event of the hub's own at the seq it goes on from, its fact `Before`:
  what the messages up to there cost by model, which a client that has only the last page could not add up,
  and how often `reindex` has changed the session's events. A client that kept items of an earlier reading
  is sent the last page and drops them. The messages just before are facts beside it, since one may go on.
- A record is known by its kind and id along the line of descent (ADR-0099), which replaces `line_id`
  and its index (ADR-0020).
- A node answering for itself has no `seq` to give: there a cursor is the last record seen.

**The turn invariant.** `Turn.ended` comes once, carries the reply whole, and follows every item of the
turn's own thread. A subagent left in the background goes on after it. It names the turn's last record,
which is where a fork cuts.

The node's tailer makes the turns: the hooks, the registry and the stream are told to it, so that what
they say falls in order with the lines they outrun. One machine does it for every harness, from marks:
*asked*, *a prompt's record*, *an answer*, *over for certain*, *over, but its last lines may be behind*,
*failed*, *gone*. Which line or hook is which is the harness's. For Claude Code:

1. A turn opens at UserPromptSubmit when none is open, else the prompt joins it. One that comes after
   the turn's Stop is the next turn's.
2. *At a terminal* it ends at the first of: a `turn_duration` line, done; a line with the marker
   `[Request interrupted by user`, alone or in a tool result's line, interrupted; StopFailure and an
   `isApiErrorMessage` line, in either order, error, with a failure followed by an answer being no end;
   two seconds after a Stop, a StopFailure or the node's own interrupt with none of these, as each says,
   and a Stop's marked as possibly early. A Stop hook can send claude on: a Stop is held back when the
   registry says `busy` after it, or an answer follows that is not the one it told of, and ends the turn
   only at the next word, or at `idle`.
3. *At a terminal, with nothing more to come* (a prompt taken back before any answer, or hooks that are
   not registered): the registry's `idle` at two scans in a row, at least 1.5 seconds apart, with nothing
   else said between. It ends as its lines went: an API error's, error; a finished answer's, done, possibly
   early; else interrupted. The registry is told to the machine at every scan and not when it changes, as a
   turn taken back within one leaves it idle at both. At a dialog it says `waiting`, for as long as that is
   open and whoever holds it, and never `idle` ([[EXP-20261224-n6p7bs]]), so a turn that waits for a person
   is not ended by this.
4. *Driven by the node*: its `result`, after the transcript is read to its end. Nothing in the lines
   ends it. A prompt's line read in the same go, after the last answer, is the next turn's. The turns of
   an earlier run in the same file have no `result` and end as in 5.
5. A prompt's own line ends the open turn when it follows the same line as the turn's prompt did (it was
   taken back) or when the turn's last answer was finished and nothing closed it. Otherwise it joined,
   whatever its id.
6. An answer with no turn open begins one: claude goes on by itself after a `!` command or a line of its
   own.
7. SessionEnd or the process gone, after reading to the end: ended, or done if the last answer was
   finished.
8. Once the node kills a session, killed is what ended any turn that ends after.

A guess that proves early is said again under the same id when the closing line comes. Claude Code's
hooks gain `StopFailure`, which ends a refused turn at once; where it is not registered yet, rule 3 does.

**Reading again.** `reindex` re-reads records and replaces the facts of the event each gave, at its
`seq`. Events with no `from_record` stay as they are: turns, requests, state, titles (their lines are
not sent), and what only a hook had of a call. Turns are never re-derived from the lines: they rest on
hooks, the registry and the time.

**What is derived**, kept by ingest and not by triggers: usage by message, prompts, the search index,
and on the session's row its first prompt, last reply and token totals. The totals are the row's own,
since a thinned session has no facts to add up.

**A prompt, in statistics, is what was asked.** Not a compaction's summary, which is an item of its own
role, nor a fork's copy, which no longer arrives. A message from another session is counted apart
(`Item.peer`). Past totals move with it (the owner, 2026-12-24).

**Retention.** Dropping an old session's lines (ADR-0065) drops its records of every kind and the facts
read from them, but for its first prompt; its row and its derived rows stay. Health rows are kept seven
days at full resolution (the owner): the charts divide each sample by the time since the one before, so
thinning would change them, and no client asks for more than a day.

**The move** is `saarthi-hub migrate-v1`, once, into a new file, with the hub stopped: 145 s for the
live record, about a minute with the old file in the page cache, and 3 GB free. The old file is the way
back.
- Transcript and hook events become records and the facts read from them; the daemon's become facts with
  no record; `pending` becomes requests; rows of sessions with no lines left, and History's token
  totals, are carried over.
- Its turns follow the transcript, with the whole of it in view, and replace what `AwaitTurn` answers
  today where the two differ (the owner).
- The tool hooks leave behind what the table above keeps.

## Alternatives considered
- **Facts made at the hub from the lines**: one parser and no new messages, but Pi and ACP give a stream
  of updates and ACP no file, and the hub has neither the registry nor the time a line was late by.
- **One fact an event, numbered each** (the plan): a parser that reads more from a line has no number to
  give it between two others.
- **`before` on the item**: simpler to find, and up to a file's size to every client.
- **Turns from the lines alone**, so that a reindex could make them: right for 99.7% of finished turns
  at a terminal, and for no spawned one.
- **The reply's text to place an end**: in 19 of 56 turns an earlier answer had the same text.

## Consequences
- Search and statistics read facts. ADR-0063's index and ADR-0088's tables stay, filled at ingest.
- The database is 0.83 times its size, and the link carries 600 MB less of the record's 2,756.
- A turn at a terminal is said to have ended up to 0.6 s later than its Stop, and two seconds later in
  the 0.3% with no closing line.
- A prompt sent from a client to a session started by hand arrives as another session's message, as claude
  knows no other way (ADR-0014). The hub knows what it sent and sets its origin right, so it counts as
  asked (the owner, 2026-12-24).
- Not tried: what the registry says at the trust dialog, plan mode's, or one of a background subagent's.
