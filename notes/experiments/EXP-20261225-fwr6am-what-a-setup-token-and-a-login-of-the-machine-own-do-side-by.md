---
id: EXP-20261225-fwr6am
type: experiment
schema_version: 1
title: "What a setup token and a login of the machine's own do side by side"
asks: "what goes out, and what is written, when a session on a setup token and one on the machine's own login run side by side in one configuration directory"
found: "positive (draft): a session on a setup token sends the token alone, leaves the login unread and unwritten, and when it is refused ends with an error and does not fall back; a session begun on the login goes on on the token; the login's own sessions go straight to api.anthropic.com and not by the socket"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261111-q6sgt8, EXP-20261107-413q6m, EXP-20261016-rq1408]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [identity]
---

## Question
The owner wants a machine to keep working with the hub away "on a manual claude login", and on "a claude setup token which the session launched from saarthi can reuse". Both will be there at once, in one `~/.claude`.
Known: a token in the environment wins over the login for `claude auth status` ([[EXP-20261111-q6sgt8]]). Not known: what each session sends when they run at the same time; whether
the one on the token reads, refreshes or writes the login; what happens when the login has expired, or when the token is refused.

## Hypothesis and predictions
Written before any probe.
- P1. With a login in the directory and a token given, every request to the API carries the token's credential alone.
- P2. Two at the same time in one directory, one each way: each request carries its own session's credential, and the login's file is byte for byte as before.
- P3. With the login expired and a token given, no refresh is tried. With the login alone it is, before the first request.
- P4. A token that the API refuses (401) ends the turn with an error. The login is not used in its place.
- P5. A session begun on the login is resumed on the token, with what was said before.
- P6. Against the real API: a turn on the account that `saarthi run` gives succeeds with a stand-in login in the directory, which is as before afterwards.

## Plan
`spikes/37-identity/two_ways.py`, claude 2.1.354 in a scratch `CLAUDE_CONFIG_DIR`, started under the deployed `saarthi run`. The login is invented (`.credentials.json`, no real one is read), the API a stand-in on
a unix socket that notes each credential by name and answers a short turn, everything else of claude's sent to a proxy that notes the host and refuses, so that nothing invented reaches anybody. P6 is one turn of haiku.
The keychain is looked at before and after for an entry of the scratch directory's.

## Success criteria
P1, P2 and P4: else the node cannot offer both without saying which one a session is on. P3 decides whether an expired login disturbs a session on the token.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-g6nprg]] and [[RUN-20261225-g6npna]], against a stand-in, and the login that lay beside the token in [[RUN-20261225-g6nndc]], against the real API.

- **P1 holds.** With a login in the directory and a token given, only the token is sent.
- **P2 holds in its parts.** The two ran at once in one directory; the token's sent the token and the login's file was as before. What the login's session sent was seen in a run of its own: the login's credential. Not seen: both answered in the same second.
- **P3 holds.** With the login expired and a token given, `platform.claude.com`, where a login is refreshed, is never asked. With the login alone it is asked first, and the session ends with "Not logged in" when that fails.
- **P4 holds.** A refused token is tried twice and the turn ends with "Failed to authenticate. API Error: 401". The login beside it is not used.
- **P5 holds.** The session goes on under its id, and what was said before is sent.
- **P6 holds**: four turns of haiku with an invented login in the directory, which was as before.

Not predicted: **a session on a login does not go by `ANTHROPIC_UNIX_SOCKET`**, but to api.anthropic.com by itself. So the node can offer the login only as it is, with nothing of its own in between, and a session under one of the hub's
accounts, which holds a dummy, **can be moved to a token of the node's while it runs, and not to the login**: for that it has to be started again.

What it means: both can be there at once, in one `~/.claude`. Which one a session runs on is decided at its start and has to be told; an expired or refused token has to be told too, as nothing falls back.

Not shown: a real login that refreshes while a token's session runs. Nothing invented was sent to Anthropic, and the keychain has no entry for the scratch directory.
