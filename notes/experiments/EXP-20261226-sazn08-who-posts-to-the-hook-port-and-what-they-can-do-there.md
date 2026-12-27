---
id: EXP-20261226-sazn08
type: experiment
schema_version: 1
title: Who posts to the hook port, and what they can do there
asks: "what can another user of the machine do at the hook port, and can the node tell who posts without a change to any hook?"
found: "a stranger could make up, end and fork sessions and be told the person's answers; the system says whose the other end of a connection is, in 1 to 2 ms, so no hook has to change (draft)"
project: PRJ-0001
status: concluded
outcome: positive
influenced_by: []
created: 2026-12-26
author: agent:claude
review: pending
protocols: []
materials: []
tags: [hooks, confinement]
---

## Question
`127.0.0.1:7777` takes hooks from whoever connects. Other users of a machine can, and so can a web page in its user's browser. The guide says so and nothing mends it.

1. What can such a one do: show a session that is not there, end or fill one that is, hold or answer a request, have a file read?
2. Can the node tell who posts, by what the system knows of the connection, with no word in the hook? A word would have to be in `~/.claude/settings.json`, which home-manager writes into the Nix store for all to read, and sessions from before an upgrade would not have it.
3. What does Claude Code's own HTTP hook look like: has it anything by which it could be taken for a browser's?

## Hypothesis and predictions
Written on 2026-12-26 before any was run; 1 from the code.

- H1. A made-up session is in the list. For one that runs, whose id is in `ps`: `SessionEnd` ends it in the list and lets go of what is held for it, `Stop` and `Notification` put words of theirs into it.
- H2. A made-up request is shown to the person as one of that session's, and **the answer goes to who asked**: a refusal's words, a question's answers. The request of the session itself is not answered by it.
- H3. `transcript_path` has the node read any file that its user can, and what is a transcript in it goes to the hub. The one who posts gets nothing of it. A made-up session with a transcript of theirs looks like any other in History, and a fork of it takes that transcript: the person would go on with words that somebody else wrote.
- H4. A page's `fetch` with `mode: "no-cors"` and a text body needs no leave of ours and comes with an `Origin`. From Fetch's own text; not tried in a browser here.
- H5. macOS says the user of the other end of a connection on this machine: by `proc_pidfdinfo` of one's own programs, or by the list that `netstat` reads. The first takes tens of milliseconds with a thousand programs, the second under 5.
- H6. Linux says it in `/proc/net/tcp`, for sockets of other users too, in under 5 ms, and as 0 for a socket whose program is gone.
- H7. Claude Code's hook has no `Origin` and no `Sec-Fetch-*`, and keeps its connection open until it has its answer.
- H8. Whoever holds the port while the node does not run is sent every hook, and can *allow* calls. Nothing at the node's end can mend that; a socket in a directory of the user's would.

## Plan
1. `crates/hub/tests/hook_port.rs`, on the code as it is: posts as a stranger would, to a node and a hub of its own.
2. `spikes/45-hook-port`: who is at the other end, on macOS and in a Linux machine of the flake's; the installed Claude Code posting to a listener that writes down what it is sent, in a home of its own with the model that stands in.

### Before the second round
The node looks when a request has come. A program that posts and is gone by then, as a `SessionEnd` at Claude Code's end or a hook that somebody runs with `curl … &`, is refused since. How many are lost, and does it help to look when the connection is taken?

- H9. Of 200 programs that post and exit without reading the answer, looked at with the request, more than half are refused on either system; beside a load nearly all.
- H10. Looked at when the connection is taken, most are heard, and beside a load still not all: the program needs no more than its connection to be there to be gone.
- H11. macOS keeps the user of a socket whose program is gone in the list that `netstat` reads, seen in the first round: by that none is lost. Linux forgets it (0, for root) in kernels before 6.17 and keeps it since, as `sk_uid`; so there it is the kernel's age that counts.

### Before the third round
In the machine of the checks, at a load of 240, three of two hundred that post and go were refused, one after the other within 15 ms and after a stall of some 300 ms. Is a program that stays for its answer ever refused, and why were these?

- H12. A list that is read while it changes misses a socket that moves. Then one that stays, which does not move, is missed hardly ever: by the place that the reading goes on from, in a list of many. By a question for the one connection (`NETLINK_SOCK_DIAG`), never.
- H13. The three have another cause: once the node's end has acknowledged that the program is gone, Linux keeps a small remainder of the socket, which has no user on any kernel, and `sock_diag` says 0 of it too. The acknowledgement waits 40 ms. **So on 6.18 it is told whose a gone program was for 40 ms and no longer, and to look again later is of no use for these**, only to look sooner.
- H14. On 6.12 `sock_diag` says 0 as soon as the program is gone, as the list does.
- H15. On macOS neither those that stay nor those that go are ever refused: its list is read under a lock and keeps the user.

## Success criteria
Each of H1 to H3 seen at the hub's end or not; for H5 and H6 a connection of another user told from one of ours, with its time; for H7 the raw request.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Draft, on [[RUN-20261226-sdr5dx]], macOS, Claude Code 2.1.354, and for Linux on the test *another user at the hook port* of `nix/boxes.nix`.

1. H1 and H2 held: a made-up session is listed; a real one is ended and what it had asked let go; a made-up request is shown as the session's own and **its answer, with the person's words, goes to who asked**. The request of the session itself stayed held.
   Of H3, the file is read and only lines of a transcript come to the hub: neither plain text nor other JSON did. A fork of a made-up session went on with the stranger's words.
2. macOS tells one's own programs' connections from others in 1 to 2 ms over 530 programs (H5 wrong, for the better), and root's was not taken for ours. The list that `netstat` reads takes 0.3 ms, is in no public header, and knows of a program that is gone; for that it is this one (see 5).
   On Linux another user and root were refused, and the user heard (H6); its time was not measured.
3. Claude Code's hook has neither `Origin` nor `Sec-Fetch-*`, keeps one connection for all of a session's hooks, and holds it while it waits (H7).
4. Not tried: a page in a real browser (H4), and somebody who takes the port while the node is away (H8). Both are read: the first in Fetch's text, the second in the code.

5. **Looked up with the request, whoever goes at once is lost**, all of them and not half (H9): of 200 that post and exit, 0 were heard on macOS and on Linux 6.18 (1 beside a load), and before there was a look 199 or 200 on macOS, but 4 on Linux, and none beside a load. Half of the reason was not in the prediction: the server drops a request that it has not answered when the connection ends, also one that it has not begun with.
   Looked up when the connection is taken, and with its end told a second late, it is 200 of 200, six times on macOS, three of them beside a load of two threads a core, and on Linux 6.18 with and without a load (H10 wrong, for the better, by the kernel's memory and that second). Before that second was there: 199, 200, 200, and 175 to 187 beside a load.
   On Linux 6.12 it is 58 of 200, and 0 beside a load (H11). **That was luck on 6.18 too**, as the next point has it.
   Claude Code is not such a program: by its page on hooks it waits for the answer of a `SessionEnd` for 1.5 seconds, and exits then.

These last were counted as the code was written, by `who_goes_at_once_is_heard` in `caller.rs` and `goes` in `nix/boxes.nix`, which keep to it; the older ways and the older kernel by copies that are not kept.

6. **A program that stays for its answer was never refused** (H12, H15): `storm.py`, 32 at once beside 64 busy loops on four cores, by itself and beside 6000 connections of others, twice 3000 on 6.18 and on 6.12, with the list and with the question alike, and twice 3000 on macOS beside 40 loops.
   **Those that go are lost by the 40 ms** and not by a list that changes (H13, H14, by `moves.py`): on 6.18 list and question name the user for 35 ms after the program went and say 0 from 60 ms on, in state FIN_WAIT_2; on 6.12 they say 0 from the first moment. The node, which had let other threads look, was too late for nearly all of them.

   | heard of 3000 that went, beside 0 / 6000 others | 6.18 | 6.12 |
   |---|---|---|
   | looked up by another thread, by the list | 18 / 0 | 1 / 0 |
   | looked up by the thread that accepts, by the question | 1035 / 1800 | 1991 / 2333 |
   | the same, and what a hook says is taken in apart from its request | **3000 / 3000** | 2042 / 2401, and the log has each of the others as lost |

   **The second row was nobody's prediction**: none of those that were missing was refused, and nothing said that they were. Their requests were dropped, as the second that the end is kept back was over before it was their turn at the sessions. The first row and the 6.12 of the second were counted three seconds after the storm, when some may still have been under way; the rest when the node had nothing open.
   On macOS the thread that accepts made others wait until they gave up, 41 to 67 of 3000, as its list takes longer. There it is looked up beside the accepting, and all of 6000 were heard.
   Two storms before these are not counted: their loops had not run, as the unit found no `seq`.

What it means is ADR-0115.
