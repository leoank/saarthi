# ADR-0113: An account is shared with a person, who spends it and sees how full it is, and a quota can be a person's

Status: proposed; amended by ADR-0117
Date: 2026-12-26
Amends: ADR-0081, ADR-0110, ADR-0111

## Context
Other people will use the hub. Each has their own machines, and until now each needed an account of their own: `shared_with` was in the schema and always empty.

- `UseAccount` was asked of the machine alone. A session of somebody's at another's machine would go on spending an account after it was taken from them.
- Whoever may see an account saw all of its quotas, with the projects and clients of others in their names, and heard every alert of it.
- A quota is a label's or a client's. Whoever shares an account wants to say first how much of it the other person may have.
- A refusal of the hub's was a 403 to claude, and an account that was gone too. A 402 with `billing_error` ends a turn after one request, with our words ([[EXP-20261225-qemdsq]]).

## Decision
**1. Who shares.** `Accounts.Share` names an account, a person who is on the hub, and whether it begins or ends. The account's owner may, and an admin (`ShareAccount`). It is an admin's action in the
schema, so that no machine's client has it, and neither an app nor a session is ever asked. Who it is shared with shares it no further and changes nothing of it.

**2. Whom a request is for is asked at each request.** The machine may use the account, and the person whom its session is for may. A request of no session that the hub knows is for the machine's owner.
- It is asked before the request waits for its turn at a quota, and again when that has come.
- So sharing that ended, an account that was revoked and a person who was offboarded hold from the next request, on every machine, and nothing has to be told to one.

**3. What stops, and when.** A turn is many requests.

| | An answer being written | The turn | The session | New ones |
|---|---|---|---|---|
| the sharing ends | is let finish, as at a quota's end | ends at its next request, with words | runs on, and goes on under another account | refused under this one |
| the person is offboarded | the same; on their own machine it breaks off, as its link closes | the same | runs on; nobody acts for them | none |
| the account's owner is offboarded, or it is revoked | the same | the same, for everybody | the same | the same |

- The words: *saarthi: ana may not use the account work any more. Its owner or an admin can share it again; until then, go on under another account.* Of an account that is gone: *saarthi: the hub has the account work no more. Go on under another account.* They come as a quota's refusal does, a 402 with `x-should-retry: false`: one request and no more.
- Its prompt is not lost: after a move to another account it is sent again. Shared again, the next prompt goes.
- An app is not asked for at a request: what is taken from its grant holds for its calls (ADR-0110), and its person is asked for.

**4. What somebody sees of an account that is shared with them**, and is neither its owner nor somebody who reads everything (an admin, a monitor):
- that it is there, whose it is, of which kind, which model its sessions begin with, until when it is good, and how full its windows are;
- the quotas that hold them: their own as a person, and those by a label or a client that a session of theirs is counted by, or a new one without labels would be. Of each: how much is used of it, and how much of that by them (`Quota.yours`), so that the rest is one number. Not who set it;
- whose a window was (`UsedBy`), as their own projects and one number for all else: what others used, what no session did and what was used elsewhere are not told apart;
- no other quota, and not that there is one. One that only warns is another, unless it is their own: it refuses them nothing, so it is for its owner to know of (2026-12-27);
- alerts for the quotas that hold them, and for a window that is wholly used up. None that it fills, and none of its token.

Its owner and an admin see with whom it is shared (`Account.shared_with`), and all of its quotas.

**5. A quota for a person** counts every session that is for them: by any of their clients, their apps, what those started, forks that they made, and what was started at their machines. A request of no known session counts for the owner of the machine that it came from, or a machine could leave a person's quota by naming none.
- It is one more *whom* beside a label and a client, and all else is as ADR-0111 has it.
- **An account's owner may set quotas on it**, and not only an admin: who may give it away may say how much. On others' accounts it stays the admin's.

**6. It ends with those it is of.** Offboarding ends what was shared with a person and of theirs. An account that is revoked, or that the hub's file takes over from the page, is shared with nobody. A new token under the same name changes nothing.

**7. On the record**: one table, `shares`. A person's quota is a row of `quotas` whose client is `person:<name>`, which no client is called.

**8. Who is told.** The person, by a notification, that an account is shared with them and how much of it is theirs: a client sets the quota first, so the hub knows it. At the end, only if a session of theirs is under the account, as nothing else changes for them then; by *share no more*, as the account is
revoked, and as its owner leaves. Said once: an account that is shared already is shared again in silence. Its owner and an admin hear neither.
- Decided by the owner on 2026-12-27, with the rest of what the screens show: they see how full it is, their own part and everybody else's as one number, and whoever owns an account shares it.
- **How much was theirs ends with it.** The hub removes that person's quotas on the account as the sharing ends, whoever ends it and by which client. Shared again, a limit is set again.

## Alternatives considered
- **Ending the sessions when the sharing ends**: loses work that could go on under another account.
- **Cutting the answer off**: it is paid for by then, and the turn ends at the next request anyway.
- **Telling the machines**: one that is away does not hear, and one that is not ours to trust need not.
- **Showing the others' use by project**: a project's name is somebody's business. One number says all that is needed to see why a window is full.
- **The windows alone, and no quotas**: a turn would end by a rule that its person was never shown.
- **A share as a policy**: it could be written as one, and no page could list it.

## Consequences
- One more question a request, asked of what is in memory.
- A `--policies` file of one's own from before 0.31 lacks `member-use`: until it is added, members' sessions are refused under every account of the hub's. An admin's are not.
- Whoever shares learns whether somebody of a name is on the hub.
- With the first person who shares, the model an account begins with is chosen by one and used by both.

The owner was asked whether the other person sees the windows, the date and the model, and whether an owner who is no admin shares: yes to both (2026-12-27).
