---
id: EXP-20261225-fwr6am
type: experiment
schema_version: 1
title: "What a setup token and a login of the machine's own do side by side"
asks: "what goes out, and what is written, when a session on a setup token and one on the machine's own login run side by side in one configuration directory"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261111-q6sgt8, EXP-20261107-413q6m, EXP-20261016-rq1408]
created: 2026-12-25
author: agent:claude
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
