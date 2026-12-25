---
id: EXP-20261225-qemdsq
type: experiment
schema_version: 1
title: Which refusal by the relay ends a turn of Claude Code at once, with our words
asks: "what claude does with a 400, 401, 402, 403, 429, 529 and an SSE error from the hub's relay: how often it tries again, what the person and saarthi's facts are told, and whether the session goes on afterwards"
found: "positive (draft): a 402 with billing_error, x-should-retry false and retry-after ends the turn after one request with our words, everywhere; the 429 that Anthropic's own gateway sends is shown as a throttle that is not a usage limit"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: []
created: 2026-12-25
author: agent:claude
review: pending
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
*A draft, for the owner to approve.* From 140 sessions of Claude Code 2.1.354: [[RUN-20261225-qgx97n]], [[RUN-20261225-r1pp4r]], [[RUN-20261225-r6byk9]]. **Take the 402.** W stands for our words.

| the relay says | requests, time to the end | what the person reads | `error` |
|---|---|---|---|
| **402 `billing_error`** | **1, at once** | **`API Error: 402 W`** | `unknown` |
| 400 | 4 to 10, 0.1 s, with less in each | `API Error: 400 W` | `unknown` |
| 401 | 2, 1.5 to 1.9 s | `Please run /login · API Error: 401 W`; headless `Failed to authenticate. …` | `authentication_failed` |
| 403, JSON or today's plain text | 2 (an agent 1), 0.1 s | `API Error: 403 W`, and `Once fixed, send a message` in the prompt | `authentication_failed` |
| 429; with `retry-after: 5`; `billing_error` alone | 11, 170 to 204 s | `API Error: Server is temporarily limiting requests (not your usage limit) · W` | `rate_limit` |
| 429 with `retry-after: 3600`, or `x-should-retry: false`, or as Anthropic's gateway | 1, at once | the same, which is wrong here | `rate_limit` |
| 429 with the unified headers of a limit | 1, at once | `You've hit your 5-hour limit · resets 11:32pm`, none of W, and it sets itself to go on by itself at that time | `rate_limit` |
| 529 | 11, 170 to 186 s | `API Error: 529 W This is a server-side issue, usually temporary …` | `server_error` |
| 529 with `x-should-retry: false` | 1, at once | the same | `server_error` |
| SSE `rate_limit_error`, before or within the first block | 11, 167 to 188 s | as the 429 | `rate_limit` |
| SSE `billing_error` within a block | 2, at once | not known: the stand-in answered the second wrongly | `unknown` |
| SSE `billing_error` after a whole block | 1, at once | the text so far, then `API Error: W` | `unknown` |

The three places and the two ways to run it differ in nothing else. The next prompt went through in the same process in all 140, once the refusal was lifted. The invented login's file and the settings were as before in all of them.

- **P1 in part**: true of 402. 400 is sent again with fewer betas and fields, 403 with one beta less, and 403 says nothing of signing in.
- **P2, P3, P4, P8 and P9 hold.**
- **P5 fails in the words.** The 429 of Anthropic's gateway ends the turn at once, but only a session signed in to such a gateway shows its text as it is. Ours is told that it is *not* its usage limit.
- **P6 fails**: after a whole block our words are shown and the turn ends; a block that only began is asked for again.
- **P7 holds**: the line has `isApiErrorMessage` and the words, `StopFailure` comes in both ways, `result` has `is_error: true` with `subtype: success`. By the code as read (`facts.rs`, `turns.rs`, `stream.rs`), not run, that is *turn failed* with the words.
- **P10 holds** for the 402: the start's probe, titles and suggestions are refused once each, and nothing shows. A title is asked for again with the next prompt. Under a bare 429 a suggestion is asked for again and again.

**An agent.** It ends after its one request. The main session goes on and is told `Agent terminated early due to an API error: API Error: 402 W (error type unknown, HTTP 402, …)`, and that it can go on from where it stopped. When all are refused, the main session's next request is, and its turn ends too: two requests in all, none in the three minutes after. An agent in the background ends the same way: its notification begins a turn, which fails.

**Auto mode's judge**, refused alone, is asked twice, and the main session reads that the model *is temporarily unavailable* and that it should try again. Under a quota its next request is refused as well, so that ends there. Headless, the `result` of that turn has `is_error: true` though the main session ended it with an answer.

**No request left the machine.** The sandbox lets none out but to loopback. Every request at the stand-in had the dummy and no other key. Four hosts were tried through the proxy and refused there: `api.anthropic.com`, `downloads.claude.ai`, `github.com`, `raw.githubusercontent.com`. The keychain was asked through a stand-in that found nothing.

**Found beside it: `StopFailure` comes for an agent too, and for a suggestion, with the session's id and an `agent_id`.** `hooks.rs` does not look at `agent_id` and says of each that the turn failed. So a refused agent or suggestion may end the main session's turn as failed, whatever refused it. Read, not run; it wants a test and a fix before quotas.

**For the ADR**, in ten lines:
1. The relay refuses with **402**, for every request under `/v1/messages`, helpers' and agents' too.
2. Headers: `content-type: application/json`, `x-should-retry: false`, `retry-after: <seconds until the period ends>`. 402 alone does it today; the two say it outright, for other clients and later versions.
3. Body: `{"type":"error","error":{"type":"billing_error","message":W}}`.
4. W: `saarthi: the project demo has used its 30% of the account work for this week. An admin can raise it in saarthi; it starts anew on Mon 4 Jan 00:00.` Who, how much of what, who can change it, when it ends by itself.
5. W is the same for the whole period, with no reading that moves: `finished.rs` tells the same error once, and a new number would be a new error.
6. The hub sends it as an ordinary answer, a head and a body. As a gRPC refusal the node would make a 403 or a 502 of it.
7. An answer under way is let finish. The next request is refused, so nothing is cut in the middle.
8. No unified headers and no 429: Claude Code would speak of its own limit, or say that it is none.
9. A client shows *turn failed* with W, without `API Error: 402`, and offers to raise the quota. An agent refused is `LIMIT` and not `FAILED`: `agents.rs` goes by `error: rate_limit` and has to know `apiErrorStatus: 402` too.
10. Raised, the next prompt goes through without a restart. Nothing goes on by itself, so whoever raises it sends the prompt, or saarthi offers to.

**Not tested**: the refusal through a real hub and node; saarthi's facts on these lines; compaction, `/compact` and a fallback model under it; an agent within an agent, or several at once; other versions of Claude Code, the desktop app and other harnesses; a session on a machine's own login, which the relay does not see.
