---
id: AGS-20261225-j3t3nh
type: agent_session
schema_version: 1
title: "numbers on the hub's page: accounts, machines, people and clients say what was used and how they stand"
model: claude-opus-5-6
harness: claude-code
session_id: 6e3f698c-7c9a-4cc9-b37d-8e5593ad313e
host: rogue
started: 2026-12-25T16:29+00:00
active: 2026-12-25T17:19+00:00
finished: null
created_entities: []
edited_entities: []
outcome: pending          # done | failed | aborted | pending
created: 2026-12-25
author: agent:claude
---

## Task

The owner asked for usage on the hub's accounts page and for more numbers in the opened rows of machines, people and clients. List first what the hub knows, choose what answers a question somebody has, and build it on the page, over the sessions a person may see. The words are in `docs/design/history.md`, *In use*.

## What happened

- **What the hub knew:** an account's two windows as last heard, its expiry, default model and the machines it is usual on; every answer's tokens, model, account, session and time (`usage_messages`), every prompt; a machine's health each half minute for seven days, with battery, swap, load, how many `claude` run and whether it is kept awake; who answered a request, for thirty days; the last 10,000 refusals; each caller's last call and calls an hour.
- **Built:** `stats::uses` adds up the rows of the statistics once, for accounts, people, machines and clients; the rules for whose answer it is and what a turn is are shared with `compute`. `control/numbers.rs` has the read-only functions, held to the policies as a client's lists are. Three calls of the page: `/api/now` (each half minute), `/api/used` (once the page stands, then every ten minutes) and `/api/nodes/{name}/day` (when a row opens).
- **The table of prices** moved from the core to `saarthi_proto::prices`, unchanged, so that the hub and the app say the same.
- **What it costs,** on made-up data of the owner's size (306 sessions, 41,000 answers, 3,500 prompts, 500 machine-days of health, which are 27 million rows and 1.7 GB), release build, on a busy laptop: `/api/now` 3 ms, `/api/used` 340 ms and 13 KB, a machine's day 25 ms. A second connection wrote to the database all the while: the median write took 0.08 ms alone and beside each of them; one in a hundred 0.6 ms alone, 7.8 beside `/api/used` asked for without a pause, the slowest 87 ms.
- **A member** saw clients and passkeys only. They now see themselves, their own machines and the accounts they may see, with the numbers of their own sessions. A test holds that nobody else's are in it.
- **Found on the way:** the invented answers of `design/tools/admin.py` still said `claude` where the page reads `accounts`, so the page with invented answers no longer drew and `opens` had nothing to measure; and the numbers that come later made the accounts page jump on a phone, which `opens` now measures.
- Decided without asking: a day is 24 hours ending now, not a date, as the hub and the reader may have different midnights; whole dollars at list prices as the one measure for ranking; how many clients and machines a person holds moved from the row into the opened one; a machine's calls and tailnet are gone from it.

## Not recorded, and what it would cost

- **A window's course over days:** every answer says it and the last one stays. One row for every five minutes in which it changed is at most 288 a day an account.
- **A client's calls by name:** they are counted by the hour. By name it is a row an hour for each kind of call, for thirty days.
- **Since when a stream is open:** known while the hub runs, one more number in memory. **Since when a machine is up**, and **how far behind its record is:** its node would have to say it with its health.
- **Who shares an account:** the policies' `shared_with` is empty for all today.

## The prices, corrected before the merge

The table asked 15 and 75 dollars for every Opus, of whatever version, and no price for an hour's cache. It is now the price page's of 25 December 2026, by version, and a message is priced by itself.

- **What it changes:** the lines of this machine's last 30 days, counted once a message, came to 18,237 dollars by the old table and come to 3,601 by the new one. Counting every write to the cache as one for five minutes would have made it 3,327.
- **Recorded now:** the part of what was written to the cache that is kept for an hour, from the harness's line to the statistics. Where only counts are left of a line, it is taken for five minutes. Sums keep the messages with a prompt over 100,000 tokens apart, since Haiku 5.5 asks five times as much for them; dollars are stored nowhere.
- **On the page but not counted,** as the record does not say it: fast mode (twice the price), inference in the US alone (1.1 times), batches (half), a cent for a web search. In 42,577 messages on this machine none was of any of these.
