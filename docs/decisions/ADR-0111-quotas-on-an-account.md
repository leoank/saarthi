# ADR-0111: A quota gives a project, a label or a client so much of an account, counted by the relay as each answer passes

Status: proposed
Date: 2026-12-26
Amends: ADR-0051, ADR-0081, ADR-0092, ADR-0103

## Context
The owner asked on 2026-12-25 for quotas on projects and clients, tied to the account that pays, and chose two measures: percent of a subscription's window, and fresh tokens (`docs/cleanup-plan.md`, phase C item 10).

- [[EXP-20261225-q7x22b]]: a share of the window can be held by giving each rise of the account's reading to the sessions that used it meanwhile, by what their answers are worth at list prices. A learnt price of a percent is off by up to 86% and may carry no quota.
- [[EXP-20261225-qemdsq]]: a 402 with `billing_error` ends a turn after one request with our words, in agents and helpers too. The next prompt goes through once it is lifted, without a restart.
- [[EXP-20261216-jz81e0]]: an answer says its tokens in its events, and comes gzip-compressed, as claude accepts that. ADR-0092 therefore left answers unread and waits for the transcript. A transcript comes late, and has nothing of the titles and suggestions that claude asks for by itself.
- In that record an answer is worth ten cents on average: 0.02 points of a week, 0.2 of five hours. One that writes a million tokens to the cache is worth five dollars: about a point of a week and ten of five hours.

## Decision
**1. A quota** is: an account, whom it counts, a measure, a limit, and whether it refuses or only warns.

| Whom | Counts the sessions |
|---|---|
| a label's value, such as `project=saarthi` | that carry it |
| a label's key alone | that have no label of that key: *sessions without a project* |
| a client | that it launched (`launched_by`, ADR-0082) |

| Measure | Limit | Period |
|---|---|---|
| percent of the window, the default for a subscription | points of the account's five hours or seven days, 1 to 100 | the account's own window |
| fresh tokens: input, cache writes, output, and not what came from the cache | a number of tokens | a day, a week from Monday, or a month, in the time zone that the quota names |

An account with an API key has no window, so a percent on it is refused when it is set. Under 5 points it is taken with a warning, as the reading is in whole percents.

**2. Whose an answer is.** Its session is the one that the node names with the request, and no header of the request.
- Agents within a session and claude's own requests are the session's.
- A session under several quotas counts in each, and needs room in all.
- A fork is a session of its own: under its parent's labels, launched by who forked it. What it reads of its parent is not counted again.
- A resume stays the session of who launched it, whoever goes on with it.
- An account switched midway: each answer counts on the account that served it. What was used of the first stays used, and coming back finds it so.
- Labels count as they are now, as in the statistics. **So whoever may change a session's label may take it out of a quota.** A deleted session keeps, for the count, the labels it had last.
- A request of no known session (a program at a terminal, before its first hook) counts under *without*, and for no client. A usage probe is never held up.

**3. The relay counts.** It asks Anthropic for answers without compression and reads the usage out of a copy as it passes. For each answer it writes a row in `spent`: account, session, tokens, worth, and the readings of its headers. The row is there once the input is known and before that reaches claude, and is complete before the last piece does. So a hub that is killed has lost nothing that claude was told.
- **Tokens** are added up from `spent` at each request that is under such a quota: 6 ms for a month of 25,000 answers.
- **Points** are worked out of `spent` in its order, by one function, at the hub's start and then answer by answer. A rise goes to the sessions whose answers came since the last one, by their worth; one with nothing of ours beside it to *elsewhere*. Only `/v1/messages` costs; counting tokens is free and never refused.
- An answer that was broken off counts its input as said and its output by its length.

**4. Room is given out under one lock.** Whoever asks at once is admitted one after the other, each with what may still come of those before it:
- For tokens, a request holds its size and the most that it may answer, until its answer says what it is. For points, 0.1 of a week or 0.5 of five hours.
- One that finds room only without those under way **waits** for one of them to end. It is not refused, and with nothing under way it goes. So near the end requests take turns, and what goes over is at most what one answer uses.
- A session under no quota takes neither the lock nor the sum.

**5. How exact it is.**

| | Percent of the window | Fresh tokens |
|---|---|---|
| late by | up to a point, as readings are whole | nothing |
| over the limit at most | the answer under way: 0.02 points of a week as a rule, about 1 for a million tokens written to the cache | the answer under way |
| the share itself | by another weight it is 1.1 points of a week away on average, 3.0 at most; of five hours 2.3 and 8.4 | exact |
| what is used elsewhere at the same moment | is charged to us | not seen, and not meant to be |

The third line is from ten and nine projects in one account's record. How the sharing does with several sessions at once and use elsewhere is not known yet.

**6. At the limit**
- At 80% a push, once a period. At 100% another, which offers to raise the quota.
- An answer under way is let finish, whatever it uses. The next request is refused with the 402, `x-should-retry: false`, `retry-after` until the period ends, and words that are the same for the whole period: who, how much of what, who can raise it, and when it starts anew.
- A start, resume or fork is refused before its node is asked, by a `Failure` of its own (`Spent`), and so is a switch to that account. A prompt to a session is let through, and its turn ends with the words: its next account may have room.
- One that only warns pushes at both marks and refuses nothing.
- Raised or removed, the next request goes. Nothing goes on by itself.

**7. When the hub cannot tell.** An answer whose usage it cannot read goes through and counts nothing. The log says so as an error, and the account says how many there were. An account without a reading in the current window has used nothing of it that is known. Better a session let through than everybody's work stopped on the day that an answer changes its form.

**8. Who may.** `ManageQuotas` on an account is the admin's; a policy can give it to others. Whoever may see the account sees its quotas and what is left. An app sees those that count itself.

**9. Old and new side by side.** Nothing is asked of a node: one of 0.30 names the session already and passes the 402 on as it is. An app or command line of 0.30 shows the refusal as the turn's error, and the push by its title and words, without the offer. The migration only adds tables. A hub of 0.30.0 does not start on a record that has it; with the hub stopped, `DELETE FROM _sqlx_migrations WHERE version = 2` lets it, tried with the real one, and it keeps everything else. Moving forward again then needs the tables gone first.

**What a quota is not.** It holds back what goes through the hub's accounts and nothing else: not a machine's own login, nor a profile's own `token_file`, nor the same account used elsewhere. It is no wall against somebody who may relabel sessions or run what they like on a node.

## Alternatives considered
- **Counting from the transcripts**, as the statistics do: late by a poll, blind to claude's own requests, and gone with a node that is off.
- **Decompressing gzip in the hub**: one more dependency, and an answer in another encoding would go unread. Uncompressed answers cost only bytes, and answers are small beside requests.
- **Labels as they were when an answer came**: nobody could leave a quota by a label, but a project's numbers would differ from the statistics', and filing a session late would not file its use.
- **Refusing who finds the room taken by others under way**: a false *used up* for as long as an answer takes.
- **Cutting the answer that crosses the limit**: loses the work it was at, and it is paid for anyway.
- **A learnt price of a percent**: see the context.

## Consequences
- Every answer under a hub account is read by the hub, whether there is a quota or not, so that one that is set today counts from the start of its period. What passed before 0.31 is not in it.
- `spent` has a row an answer, some 20,000 a month here. The numbers of the statistics stay the transcripts'; the two differ by claude's own requests.
- Near its end a small quota makes agents work one after the other.
- **Not known**: that every kind of answer comes uncompressed when asked, seen only through a forwarder; how close the shares are with several sessions at once.
