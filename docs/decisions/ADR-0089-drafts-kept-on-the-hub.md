# ADR-0089: A session's draft prompt is kept on the hub, one per session, the last write winning

Status: accepted
Date: 2026-12-16

## Context
The owner asked (2026-12-16, phase [[PHS-20261214-rk9bm8]] item 7) for the prompt being typed
to be saved and reachable across machines, the app and the TUI, kept by the hub, and for the
TUI to edit it in `$EDITOR`. The app kept each session's draft on the phone only; the TUI kept
none. The owner chose one draft per session, shared live by every client, the last write
winning, with the new-session form's prompt a draft too.

## Decision
- **One draft per session on the hub** (`drafts`: node, session, text, when, by which
  client), and one per person for the new-session form, which clients name by an empty node
  and session. `GetDraft` reads it; `SetDraft` writes it, at most 256 KB, an empty text
  forgetting it. Reading needs `ViewSession`, writing `Prompt`, as typing into the box would;
  the new-session draft is the person's own.
- **Live.** Each write goes to every watcher as `Update.draft`: a session's to those who may
  view it, a new-session draft to the clients of the same person.
- **Sent empties it.** A prompt the hub delivers to a session clears its draft and tells
  everyone; starting a session clears the new-session draft (the client does).
- **Clients** write once typing pauses for 0.6 s and take a change from elsewhere unless the
  box was typed in during the last two seconds or already holds it (the core's
  `draft_replaces`). The app keeps its copy on the phone as before; the TUI loads a
  session's draft when it opens and saves from its one-second tick.
- **`$EDITOR` in the TUI.** Ctrl-E in an open session writes the box to a private temporary
  file and runs `$VISUAL`, else `$EDITOR`, else `vi`, through the shell; the saved text, its
  final newline dropped, becomes the box. The TUI stops reading keys while the editor runs.

**Changed 2026-12-25, for the app** (`Draft.kt`). The owner found a prompt that had been sent still in its box. Two seconds are no measure over
a slow link, and each screen had a copy of its own. Now there is one line for all screens, in the model, and it keeps what the hub
and it last both had and the hub's time of that:

- The hub's word replaces the line only while that says what both had. A word older than the last one heard is none, nor is our own
  save coming back.
- Saves go one after the other, none while a prompt is on its way, and again when the link is back. A save that the hub took after the
  prompt had emptied the draft is so put right by the next.
- A prompt that was taken leaves the line for whatever screen shows it; what was written since stays. One whose answer was lost stays, and leaves
  when the session's own stream shows it, or its queue.

**Changed 2026-12-25, for the TUI too** (the core's `draft.rs`; `draft_replaces` is gone). It has the same rules, one text a session for the
box, `p` and the resume form, and one for the new-session form. Two things are its own:

- A prompt leaves the box at Enter and goes beside the event loop, so the next can be typed. Not taken, it stands before what was
  typed since, with the reason; none goes while one is on its way.
- An answer that was lost is told by the conversation or the queue of the open session, by the prompt's time with five seconds for the
  clocks. A start has no session to be seen in: its form says that it may have arrived.

What stays open: until the next save a draft that came to the hub too late is seen by other
clients. The hub could refuse it, if `SetDraft` said from which time of the draft the client wrote and a prompt left that time behind.

## Alternatives considered
- A draft per client, synced only when a session opens: no live hand-over between devices.
- One scratchpad per person, not tied to a session: the owner chose per session.
- Merging concurrent edits: two people typing in one box at once is rare enough that the
  last write winning, never over what is not saved yet, is simpler and clear.

## Consequences
- A draft written while offline on the phone stays there and reaches the hub once connected, also after the app was ended; it
  wins over one the hub had meanwhile.
- Every pause in typing is one call to the hub and one update to each watcher.
