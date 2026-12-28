# ADR-0111: A quota gives a project, a label or a client so much of an account, counted by the relay as each answer passes

Status: proposed; amended by ADR-0113, ADR-0117
Date: 2026-12-26
Amends: ADR-0051, ADR-0081, ADR-0092, ADR-0103

## Context
The owner asked on 2026-12-25 for quotas on projects and clients, tied to the account that pays, and chose two measures: percent of a subscription's window, and fresh tokens (`docs/cleanup-plan.md`, phase C item 10).

- [[EXP-20261225-q7x22b]]: a share of the window can be held by giving each rise of the account's reading to the sessions that used it meanwhile, by what their answers are worth at list prices. A learnt price of a percent is off by up to 86% and may carry no quota.
- [[EXP-20261225-qemdsq]]: a 402 with `billing_error` ends a turn after one request with our words, in agents and helpers too. The next prompt goes through once it is lifted, without a restart.
- [[EXP-20261216-jz81e0]]: an answer says its tokens in its events, and comes gzip-compressed, as claude accepts that. ADR-0092 therefore left answers unread and waits for the transcript. A transcript comes late, and has nothing of the titles and suggestions that claude asks for by itself.
- In that record an answer is worth ten cents on average: 0.02 points of a week, 0.2 of five hours. One that writes a million tokens to the cache is worth five dollars: about a point of a week and ten of five hours.

**The owner's, of 2026-12-26**, on four questions that this record had left to them:
- Answers are read only of accounts that have a quota, and numbers alone are kept, never text.
- A session counts for the project that it belongs to now.
- What cannot be read lets the session go on, and the account's page says so.
- Near the end requests take turns, "as long as the session shows that it's waiting".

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
- Labels count as they are now, as in the statistics. **So whoever may change a session's label may take it out of a quota**, but for a session itself (ADR-0110): that changes no label by which some quota goes, on itself or below it, and what it starts has its own of those. By a quota that is set later, a session counts for the label that it has then. A deleted session keeps, for the count, the labels it had last.
- A request of no known session (a program at a terminal, before its first hook) counts under *without*, and for no client. A usage probe looks the same to the hub and is held with them; the windows are then as an answer last said.

**3. The relay counts**, and only for an account that has a quota. Answers of any other account pass unread, as ADR-0092 has it.
- It reads the usage out of a copy as the answer passes, and undoes the copy's gzip itself. The answer goes on as it came. Where claude would take several encodings the hub asks for gzip, which is what the API answers with anyway. It keeps numbers and no word of the answer.
- Each answer is a row in `spent`: account, session, tokens, and the readings of its headers. The row is there once the input is known, before claude is told of it, and whole before the piece goes on that says the end. So a hub that is killed has lost nothing that claude was told.
- **The first quota of an account begins from what the transcripts and the readings have told** of the 32 days before. That is copied into `spent` and marked as `told`. It lacks claude's own requests and sessions that were deleted. When the last quota goes, the counting ends; a later one takes the gap from the transcripts again.
- **Tokens** are added up; **points** are worked out of the rows in their order, by one function, at the hub's start and then answer by answer. A rise goes to the sessions whose answers ended since the last one, by their worth; one with nothing of ours beside it to *elsewhere*.
- **A window that falls.** Mostly less than before is an answer that was overtaken by another. When its request was sent after the higher number had been heard it cannot be that, whatever moment of the request the headers speak of: the provider lowered the window, as when it gives everybody their limits back. What no experiment says is whether all of the provider's machines tell the same, so one such answer is not believed alone; a second one is, sent after the first was heard and lower than what is counted too, and the higher of the two is taken. All shares fall by the same part, *elsewhere* and *unknown* with them, as nobody says whose use was given back, and whoever waited for room is looked at again. An answer whose request was sent before the fall says nothing any more. The record keeps of each answer only what was taken for true, and marks the one at which a window fell, so a hub that is started again counts the same; the first of the two is forgotten then. The gap between two quotas of an account, which the readings fill, knows no fall.
- Only what is sent to `/v1/messages` costs. Counting tokens is free, and never refused.
- An answer that was broken off counts its input as said and its output by its length. At a server of one's own nothing is said before the end, so there the input counts by its length too (ADR-0108, amended 2026-12-28).

**4. Room is given out under one lock.** Whoever asks at once is admitted one after the other, each with what may still come of those before it:
- For tokens, a request holds its size and the most that it may answer, until its answer says what it is. For points, 0.1 of a week or 0.5 of five hours.
- One that finds room only without those under way **waits** for one of them to end. With nothing under way it goes. So near the end requests take turns, and what goes over is at most what one answer uses.
- **The order**: sessions take turns, first the one that was let in the longest ago, each with its oldest request first. So a person's prompt in one session goes before the second of ten that the agents of another ask for. Within a session it stands behind what its own agents asked for before it: the hub cannot tell them apart.
- A session under no quota does not wait, and nobody waits for it.
- **One that hangs holds nobody up for long**: an answer of which nothing was heard for two minutes holds no room any more. Should it go on after all, what it uses may go over. What an answer did not say itself, as it hung, was broken off or could not be read, is counted once when its transcript tells of it.
- **Claude waits three minutes** for the first byte, then sends the request again by itself and gives that one ten ([[EXP-20261226-7e2y5h]]). The first one is gone from the line at once, and the second has its place, by the session and the same words. A turn that was held for four minutes ended as any other. After the second, claude ends the turn with an error that blames the network. So a request waits nine and a half minutes at most, and is then refused with words that say what it waited for.
- **The wait is said.** After five seconds the session's conversation has a notice, once a turn: *Waits for its turn: the project demo has nearly used its 30% of the account work for this week, and other answers under it are being written.* The app and the TUI show it as they show any notice, those of 0.30 too. `Session.waits` says from the first moment for which quota it waits and since when, for the state that they show, and is absent again once it waits no more. **At a terminal the title says it**: *waits for its turn at a quota of work* stands before claude's own words there. The hub says so on the request itself, to a node that says that it understands, and that tells `saarthi run`. Claude sets its title anew about every second while it works, so the wrapper changes the words as they pass, writes nothing by itself, and claude puts them back. It needs a node and a wrapper of 0.31, and shows nothing to somebody who has switched claude's titles off. Only sessions under `saarthi run` can come to wait at a terminal: a bare `claude` does not go through the hub's accounts.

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
- An answer under way is let finish, whatever it uses. The next request is refused with the 402, `x-should-retry: false`, `retry-after` until the period ends, and words that are the same for the whole period: who, how much of what, who can raise it, and when it starts anew. Claude hands back the words alone, so the hub keeps them with the quota that they were of, and puts that on the end of a turn, or on an agent, that failed with them (`at_quota`): a client offers to raise it without reading a sentence.
- A start, resume or fork is refused before its node is asked, by a `Failure` of its own (`Spent`), and so is a switch to that account. A prompt to a session is let through, and its turn ends with the words: its next account may have room.
- One that only warns pushes at both marks and refuses nothing.
- Raised or removed, the next request goes. Nothing goes on by itself.

**7. When the hub cannot tell.** An answer under a quota whose usage it cannot read goes through and counts nothing. The log says so as an error, and the account's page says how many there were in the last 32 days. An account without a reading in the current window has used nothing of it that is known. Better a session let through than everybody's work stopped on the day that an answer changes its form.

**8. Who may.** `ManageQuotas` on an account is the admin's and its owner's (ADR-0113); a policy can give it to others. Whoever may see the account sees its quotas and what is left, and of one that is only shared with them those that hold them. An app sees those that count itself.

**9. Old and new side by side.** Nothing is needed of a node: one of 0.30 names the session already and passes the 402 on as it is. It is not told that a request waits, as it would take that for a broken answer. An app or command line of 0.30 shows the refusal as the turn's error, and the push by its title and words, without the offer. The two migrations only add tables. A hub of 0.30.0 does not start on a record that has them; with the hub stopped, `DELETE FROM _sqlx_migrations WHERE version > 1` lets it, tried with the real one, and it keeps everything else, but holds nobody to a quota. Moving forward again then needs the four new tables gone first, and the quotas set anew. The guide has the steps.

**10. Whose a window was.** The owner chose to see on an account's page the week cut into the projects that it went to, beside the quotas (`docs/design/history.md`, *What is allowed, quotas and invites*). `Quotas.List` says it (`windows`, field 3 of its answer), from the same points that the quotas are held to, so the two never differ.
- There is one for each window that is not over, five hours and seven days, **of an account that has a quota**. Of any other nothing is counted, so nothing is said.
- Its parts add up to what the account said last: each project's points, those of sessions *without a project*, and three that are no project's and are named as what they are.

| Part | What is in it |
|---|---|
| `elsewhere` | what rose while nothing of the hub's was answered: used outside it |
| `unknown` | requests of no session that the hub knows: a program before its first hook, a usage probe |
| `others` | sessions that whoever asks may not see. No names and no count of them |

- A project is the label `project` as it is now, and a session that was deleted counts by the one it had last (2).
- Whoever may set the quotas of an account (8) sees all its projects by name, as they set quotas on them. Anybody else sees by name those of the sessions that they may see; what is left is `others`.
- Two things are not to be claimed of it: it is as good as the sharing (5), and what is used elsewhere at the same moment as here is counted as ours. For a quota that was set in the middle of a window, the part before is as good as the transcripts are (3).
- `unknown` counts for a quota on the sessions *without a project* (2), so that quota may say more than the part *without a project* does.

**What a quota is not.** It holds back what goes through the hub's accounts and nothing else: not a machine's own login, nor a profile's own `token_file`, nor the same account used elsewhere. It is no wall against somebody who may relabel sessions or run what they like on a node.

## Alternatives considered
- **Counting from the transcripts**, as the statistics do: late by a poll, blind to claude's own requests, and gone with a node that is off.
- **Asking for answers without compression**: no dependency for undoing it (`flate2`), but every session would pay in bytes on the way from Anthropic to its node.
- **Reading every account's answers**, so that a quota has exact numbers from before it was set: more is read than anybody asked for.
- **Labels as they were when an answer came**: nobody could leave a quota by a label, but a project's numbers would differ from the statistics', and filing a session late would not file its use.
- **Refusing who finds the room taken by others under way**: a false *used up* for as long as an answer takes.
- **Cutting the answer that crosses the limit**: loses the work it was at, and it is paid for anyway.
- **A learnt price of a percent**: see the context.

## Consequences
- A quota that is set today counts from the start of its period, though the part before it is only as good as the transcripts are.
- `spent` has a row an answer of such an account, some 20,000 a month here. The numbers of the statistics stay the transcripts'; the two differ by claude's own requests.
- Near its end a small quota makes agents work one after the other.
- **Not known**: whether an answer always comes as gzip when asked, seen in two turns; how close the shares are with several sessions at once.
