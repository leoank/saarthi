---
id: EXP-20261225-qemdsq
type: experiment
schema_version: 1
title: Which refusal by the relay ends a turn of Claude Code at once, with our words
asks: "what claude does with a 400, 401, 402, 403, 429, 529 and an SSE error from the hub's relay: how often it tries again, what the person and saarthi's facts are told, and whether the session goes on afterwards"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active            # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-25
author: agent:claude
protocols: []
materials: []
tags: [quotas, relay]
---

## Question
A quota that is used up (docs/cleanup-plan.md, phase C item 10) refuses the next request at the relay. With which status, headers and body does Claude Code end its turn at once, show our words, not ask again for minutes, and go on when the quota is raised, without a restart?
Today a hub that refuses is a 403 with plain text, one that cannot be reached a 502 (`crates/node/src/claude_api.rs`).

## Hypothesis and predictions
Written before any request was refused. Read before: the strings of the installed program (2.1.354) and Anthropic's pages on [errors](https://code.claude.com/docs/en/errors) and on [its own gateway's spend limits](https://code.claude.com/docs/en/claude-apps-gateway-spend-limits),
which say that this gateway refuses with a 429, `billing_error`, `x-should-retry: false` and a `retry-after` until the period ends, that a `retry-after` above 60 ends the retries, and that `x-should-retry: false` does.
- P1. 400, 402 and 403 end the turn after one request, within 2 s, with our words after `API Error: <status>` or as they are. 403 puts a line about signing in (`Please run /login`) before or after them.
- P2. 401 ends it after at most two requests, and tells the person to sign in: the wrong advice. It changes no file and logs nobody out, as the token is of the environment.
- P3. A bare 429 and a 529 are tried again some ten times, over two minutes or more. A `retry-after` of 5 is as bad; one of 3600 ends the turn at once.
- P4. The unified headers of a subscription's limit end it at once, but in Claude Code's words (*You've hit your session limit, resets …*), not ours, and the transcript's line says `rate_limit`.
- P5. A 429 with `billing_error`, `x-should-retry: false` and `retry-after` ends it after one request with our words alone, in all three places, headless and at a terminal. `x-should-retry: false` does it by itself on a 429 with any type, and on a 529.
- P6. An SSE error after text has begun ends no turn cleanly: what was written is kept, a notice of a server error follows, and our words are not shown. One before any content is tried again.
- P7. The transcript has a line with `isApiErrorMessage` and our words, StopFailure comes at a terminal and headless, and headless `result` has `is_error`. So the facts say *turn failed* with our words for every refusal that ends a turn.
- P8. A subagent alone refused ends at once; the main session goes on and is told *Agent terminated early due to an API error* with our words.
- P9. After each, the next prompt goes through once the refusal is lifted, in the same process.
- P10. Under the pick, claude's own requests (titles, suggestions) are refused once each, are not tried again and show nothing.

## Plan
A stand-in for the API on a unix socket, which claude is given as `saarthi run` gives it (`ANTHROPIC_UNIX_SOCKET`, `ANTHROPIC_BASE_URL=http://api.anthropic.com`, the dummy `saarthi-proxied`), without the deployed wrapper, as that speaks to the live daemon. The installed program, with a HOME and a
configuration directory of its own, in a macOS sandbox that lets no connection leave the machine; what it sends elsewhere meets a proxy that writes it down and refuses. An invented login lies in the configuration, to see that nobody is logged out.
1. Each way of refusing, in three places (the first request of a turn, the request after a tool call, the second request of a subagent while the main session is served), headless with the node's arguments and at a pty of its own. The refusal stays until the turn is over, or 330 s; then it is lifted and a second prompt sent.
2. Noted: requests and their times, `result`, hooks, the transcript's error lines, the screen, the login's file and the settings before and after.
3. The pick again: refused to all at once, in an agent in the background, with titles and suggestions on, in auto mode's classifier, and left for three minutes with nothing sent, to count what asks by itself.

## Success criteria
A refusal is good enough when in every place it ends the turn after one request and within 5 s, the person reads our words with no advice that is wrong, nothing is asked again in three minutes, `turn failed` has our words, and the next prompt goes through once it is lifted.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
Not yet.
