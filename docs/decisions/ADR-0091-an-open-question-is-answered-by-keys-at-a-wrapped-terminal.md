# ADR-0091: A question whose hold has ended is answered by keys at a `saarthi run` terminal

Status: accepted (ank, 2026-12-24)
Date: 2026-12-16

## Context
A question Claude asks (AskUserQuestion) reaches the app and the TUI through the
PermissionRequest hook, which the node holds while a client answers (ADR-0013, EXP-0004).
The hold ends: after nine minutes for a session under `saarthi run`, sooner for others, at a
keystroke at the terminal, or with a node restart. Claude Code then draws its own dialog and
asks no hook again, so the question stayed in the transcript, unanswerable from a client. The
owner asked (2026-12-16, phase [[PHS-20261214-rk9bm8]] items 26 and 27) for a question still
open to show and be answered from the TUI and the app, for sessions under `saarthi run` (by
hand or started from the app); other sessions keep today's flow.
[[EXP-20261216-qbhtsh]] drove the dialog by keys and read the answers back from the transcript.

## Decision
- **Clients find the open question in the transcript**: the conversation's last tool call is an
  AskUserQuestion with no result (`ConversationView::open_question`). Its row keeps the
  questions with their options as JSON, read with `questions_of`.
- **One request answers it, held or not**: `AnswerQuestion` (node, session, answers) to the
  hub, allowed as resolving the session's requests is, and to the node. A question the node
  still holds is answered through the hold, as before.
- **Otherwise the node types the answer** into Claude Code's dialog through the session's
  wrapper, one step at a time with the wrapper's pause between: per question, a
  single-select's option number; words of one's own as the last option's number, the words
  and Enter; a multi-select's option numbers, then →; and Enter on the Submit tab. The node
  takes the questions from the session's transcript, not the client.
- **Refused**, with the reason, for a session not under `saarthi run`, for words of one's own
  on a multi-select, and for more than nine options: none of these was tried.

## Alternatives considered
- **A longer hold** (a hook timeout of hours): the owner chose not to pursue it; a hold that
  ends anyway (a restart, a keystroke) would still lose the question.
- **The client sends the keys** (a raw keys request): every client would carry the dialog's
  key map, and the hub would relay keystrokes; the node knows the transcript and the
  wrapper, so the keys are made there.

## Consequences
- The keys assume nobody has moved in the dialog at the terminal; if someone has, the answer
  may land elsewhere, as it would had they typed it.
- A wrapper older than 0.24.0 does not take keys; its sessions are answered at the terminal.
- When Claude Code changes its dialog, the keys must follow; [[EXP-20261216-qbhtsh]]'s run
  is the way to check again.
