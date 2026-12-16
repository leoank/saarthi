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

## Alternatives considered
- A draft per client, synced only when a session opens: no live hand-over between devices.
- One scratchpad per person, not tied to a session: the owner chose per session.
- Merging concurrent edits: two people typing in one box at once is rare enough that the
  last write winning, with a two-second guard for the one typing, is simpler and clear.

## Consequences
- A draft written while offline on the phone stays there and reaches the hub with the next
  keystroke once connected; one the hub had meanwhile wins when the session opens.
- Every pause in typing is one call to the hub and one update to each watcher.
