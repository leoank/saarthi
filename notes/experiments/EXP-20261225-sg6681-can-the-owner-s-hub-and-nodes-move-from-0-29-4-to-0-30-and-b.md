---
id: EXP-20261225-sg6681
type: experiment
schema_version: 1
title: Can the owner's hub and nodes move from 0.29.4 to 0.30 and back, by the guide's words, with nothing lost and nothing twice
asks: Can the owner's hub and nodes move from 0.29.4 to 0.30 and back, by the guide's words, with nothing lost and nothing twice, and for how long is the hub down
found: "positive (draft): the live record moves whole in two to three minutes and back, with no difference unexplained; it took 8.5 GB of memory, now 3 to 4; a node beside it loses nothing and doubles nothing, there, back and there again; the way back needs its copy on the disk before the old hub starts"
project: PRJ-0001
status: concluded          # planned | active | paused | concluded | abandoned
outcome: positive           # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261224-k2gsd2, EXP-20261224-j0eeyq]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [cutover, record]
---

## Question
The cut-over of 0.30.0 (docs/cleanup-plan.md, section 13). Done as `docs/guide/src/setup/new-record.md` says, letter by letter, and with the programs that the owner will use: does the live record move whole, how long is the hub down and how much room and memory does it
take; does the new hub answer from it as fast as the old; does the old hub go on with the file put back, and can the move be made again after that? And with a node beside each hub: is nothing lost and nothing there twice, whatever begins, ends and goes on while
the two are being changed?
[[EXP-20261224-k2gsd2]] moved a copy of 2026-12-24 and compared it with a program that has the hub's own code in it. Since then the record has grown by half, its shape has changed (accounts, agents, readings, indexes), and nobody has yet started a real 0.29.4 on a file put back.

## Hypothesis and predictions
Written before the copy could be read. Known: it is some 5 GB; the copy of 2026-12-24 had 3.3 GB, 306 sessions, 382,455 events, and took 150 s cold and 75 s warm; `migrate-v1` reads several sessions side by side. By reading the code: `launches` are not carried over.
- P1. It moves whole at the first try, in 2 to 3 minutes warm and 4 to 5 cold, into 0.6 to 0.7 of the size, with less than 2 GB of memory. Nothing is set aside.
- P2. A comparison that has no code of the hub's finds every session, every line with its bytes and in its order, every kept hook, every token by session, account, day and model. What differs is on the guide's list: prompts (compactions' summaries, other sessions'
  messages, forks' copies), ends of turns, health over seven days old. Cost can differ by what is written to the cache for an hour, which the old record did not tell apart.
- P3. The new hub is there within 5 s. A list, the history, a page of the longest session, the statistics of a month and a search answer no slower than 0.29.4 on the old file, and each within a second. No slow one reads a whole table for want of an index.
- P4. The 0.29.4 of the live hub starts on the file that was put back, whole by `integrity_check`, and the file it was moved from has the same hash before and after. Moved again it gives the same as the first time but for the sessions' ids and what was said in between, and `delete-again` takes out what was deleted on the new record.
- P5. The guide is right in its steps. It says too little of room: the old file, the new one, and for the way back a second copy of the old, about 2.7 times the old file in all; and nowhere that the hub makes no copy by itself.
- P6. A node of 0.29.4 beside a hub of 0.30, and the other way round, says in its log in plain words which of the two is to be upgraded, and drops nothing by it.
- P7. After node and hub have moved, every line of every session is there once and in its order: of those that ran on, that ended while either was stopped, and that began in between. After going back, the old hub lacks only sessions that ended on the new one, as the guide says; after moving again none is missing.

## Plan
On ghost001 beside the live hub, below `~/exp-0.30` alone, at nice 19 and idle IO, on loopback; only counts, sizes, times and hashes leave the script. The hubs are the live hub's own 0.29.4 out of `/nix/store`, and main's, built elsewhere.
1. *There.* The guide's commands on a copy of the copy, once with nothing in the page cache and once warm; time, size, peak memory. The old file's hash before and after.
2. *Compared* by `spikes/40-cutover/compare.py`: Python with a reader of protobuf of its own, old file against new, session by session through what a fork inherits. Differences by kind and, of prompts and turns, by the reason that the line itself shows.
3. *Asked.* Both hubs on their file, the same questions to each over their API, five times each, the best and the worst; the query plans of what takes longest.
4. *Back and again.* The guide's way back with the live hub's own binary; then moving again and `delete-again`, compared again.
5. *With a node* (on the Mac): `spikes/40-cutover/with_nodes.py`, stand-in sessions that run on, begin and end while either is stopped, each side at the other's hub, back once and there again.

## Success criteria
P2 and P7: any line, token, label, policy, draft or session that is missing or there twice and is not on the guide's list stops the cut-over. P1: over ten minutes, or more memory than the machine can spare beside the live hub, changes how the move is made. P3: an answer that people wait for that takes over 2 s, or twice as long as before and over half a second, is
looked into. A step of the guide that does not work as written is mended.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261226-0090xq]] (the live record's copy, on ghost001) and [[RUN-20261226-009psm]] (a node, with stand-in sessions). **Nothing stands in the way of the cut-over in what was tried.** Made once more with the hub of the release ([[RUN-20261226-5byq1m]]), as the first migration had changed: the same in every count.

| | predicted | found |
|---|---|---|
| P1 | 2 to 3 minutes warm, 4 to 5 cold, 0.6 to 0.7 of the size, under 2 GB of memory | 1.6 and 2.8 minutes, 0.66; **memory fails: 8.5 GB**, 3 to 4.3 since it was mended |
| P2 | what differs is on the guide's list | holds; besides that list, 3 errors of the API that only their lines have, and forks that read their parent's copy of a line |
| P3 | up within 5 s, no slower than 0.29.4, each under a second | 0.12 s, all under a second; **the statistics are slower by a fifth** (0.7 s for 0.6), all else as fast or up to twelve times faster |
| P4 | the real 0.29.4 goes on with the file put back; moved again it is the same | **the first try failed**: it gave up on its first write while the copy was on its way to the disk. With a `sync` after the `cp` it holds, and so does moving again |
| P5 | the guide says too little of room, and not that the hub makes no copy | holds; and it had no steps for NixOS, where a new hub that finds no file begins an empty one |
| P6, P7 | the two sides refuse each other in plain words; nothing lost, nothing twice | hold, three times of three |

**Mended on the way**: the move keeps no line as JSON; an answer of the hub's goes out at once (the lists took 48 ms on Linux and take 5); the guide's page.

**For the runbook** (ghost001; `/srv` is a disk of its own, 88 GB free). *Changed on 2026-12-26 after a review by two who had not seen it: nodes do not go in any order.*
1. *Days before*: hold the automatic update of **every** machine. Build all the systems and the app. 5 GB of memory free on ghost001, and two and a half times the size of `hub.db` on its disk. If the
   policies file names sessions, look for old ids in it (the guide has the command). Copy `android/debug.keystore` out of the state directory of the machine that builds the app: it is the only thing in there worth it, and the directory itself is never moved or removed.
2. *The evening*: an hour in which no session under a hub account works. Those get no answer from the hub's stop until their own machine is upgraded, as the relay of an old node is refused; sessions on a machine's own login go on. Let them come to idle. `cat hub.db > /dev/null` as the hub's user.
3. *The hub*: `new=…` in root's shell, by the absolute path of what was built. `systemctl stop saarthi-hub`; `mkdir v1 && mv hub.db* v1/`; `$new migrate-v1 v1/hub.db hub.db` as the hub's user: two to three minutes. Then switch. Down for some five minutes with the switch.
4. *All nodes at once*, those with sessions under accounts first; then the phone's app and the command line, since those of 0.29 open neither a conversation nor History on the new hub. A node that is not upgraded says so in its log and keeps what it has (up to 200,000 events).
5. *Continue* to each session that shows an API error.
6. *Back*: stop, `mkdir v2 && mv hub.db* v2/`, `cp v1/hub.db* . && sync` (a minute and a half for 5 GB), the old hub, the old nodes, whose state directories stay as they are. Until that is given up: no `theme` and no `hindi` in `ctl.toml`, which 0.29.4's command line refuses
   every command for; and a sandboxed session resumed on 0.30 has its transcript where 0.29.4 does not look. Sessions that ended on the new side are in `v2` and in their transcripts.
7. *There again*: `migrate-v1` from the file the old hub was stopped on, then `delete-again v2/hub.db hub.db`.

**Not known from this**: accounts, tokens, passkeys and phones of the real record, whose tables were emptied before the copy could be read, so that a client's sign-in and an account's sealed token over the move rest on the tests alone; sessions that a node started itself; a node under systemd or launchd and over the tailnet; real Claude Code. The plan's step in which a node copies its state aside was not built and is struck out: 0.29.4 goes on from the state that 0.30 left.
