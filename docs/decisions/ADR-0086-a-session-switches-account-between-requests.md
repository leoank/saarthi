# ADR-0086: A session switches Claude account between two requests, through the hub's relay

Status: accepted (ank, 2026-12-24)
Date: 2026-12-14

## Context
The owner asked (2026-12-14, phase [[PHS-20261214-rk9bm8]] item 1) to switch a session's
Claude account on the fly, noting that its requests already go through the hub. Since
ADR-0051 a session under one of the hub's tokens holds only a dummy and sends every API
request over a unix socket to a proxy on its node, which relays it to the hub under the
token's name; the hub adds the token. Until now the name was fixed when the proxy started,
so moving a session meant ending it and resuming it under another token.

[[EXP-20261214-rkr4j5]] carried one conversation across two of the owner's accounts and back:
it went on whole, across a restart and resume that stood in for a switch
in one process (the API sees the same thing: the next request of one conversation under
another token). The switch inside a running claude is exercised by the hub's tests against
a fake claude only, so far. The first request under the other
account wrote the conversation-specific part of the prompt to that account's cache again
(12.6 k of 24.6 k tokens there; Claude Code's static head was already cached under it);
switching back found the first account's cache warm. The transcript names no account under
a hub token, so only the hub can say which account served a session when.

## Decision
- **The name is read per request.** The node's proxy for a session under a hub token keeps
  the token's name in a cell it reads for each request; a switch writes the cell, and the
  next request goes under the new name. Nothing restarts.
- **`SwitchAccount`** on the control service (`node_id`, `session_id`, `claude_token`):
  - refused for an empty or unknown name, and by policy (`SwitchAccount`, in `operate`, with
    the account as context): a member only onto an account of theirs or shared with them,
    an app only onto one its grant names;
  - an ended session: the hub's record changes, and its next resume, which takes the
    session's last token, runs under the new one;
  - a running one: the node is sent `SwitchAccount`. A spawned session's proxy is switched;
    a wrapped one's too, and its wrapper is told (`account`) so its hello names the new
    token after a daemon restart. A session under the machine's own login, or a token the
    node holds (a profile's `token_file`), is refused: its credential is inside claude.
- **The hub records each account's span.** A table, `session_accounts`, gets a row when the
  hub first knows a session's token and one at each switch or resume under another, for
  usage and statistics by account (phase item 3).
- **Clients.** `saarthi ctl switch-account <node> <session> <token>`, Ctrl-T in the TUI's open
  session, and the *Account* row of *About this session* in the app.

## Alternatives considered
- End and resume under the other token, as before: a lost turn and a resume's cost, and a
  wrapped session cannot be resumed from outside its terminal.
- Switch automatically, per request or on load: every switch rewrites the conversation into
  the new account's cache, a real charge on a long session, so it stays a person's choice
  for now; switching on a limit is a later step that can use the same call.
- A session under the machine's own login switched by handing claude a token: the token
  would leave the hub (ADR-0051).

## Consequences
- A switch costs one cache write of the conversation under the new account, and its 5-hour
  and 7-day windows carry the session from then on.
- A switch in the middle of a turn lands between two of the turn's requests; the API is
  stateless, so the turn goes on.
- Only sessions under a hub token, started from saarthi (spawned, resumed, or under
  `saarthi run`), can switch while running.
- An older node does not know `SwitchAccount` and refuses it; a node and its hub are
  upgraded together, as for ADR-0051.
- A switch outlives a restart of the node (found 2026-12-16): a wrapper from before this
  decision is not told of it and says its first account again at its next hello, so the
  node keeps each wrapped session's switch in `switched-accounts.json` in its state
  directory and puts the session back on the account it was moved to when it says the one
  it was moved from. A session started again under a third account keeps that one.
