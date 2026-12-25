---
id: EXP-20261225-fwr5vj
type: experiment
schema_version: 1
title: Does a node answer for its sessions on a socket while the hub is stopped, and does the hub take them in under the same id
asks: "whether a real node, with a prototype of its socket, answers for its sessions while its hub is stopped, and whether the hub has them under the same ids once it is back"
found: "positive with gaps (draft): with the hub stopped a real session's held call is allowed at the node's socket, another is started, held, allowed and answered there, and the hub has both under the same ids once it is back, nothing missing; what was asked and allowed meanwhile does not reach it, and a start asked at both is made twice"
project: PRJ-0001
status: concluded           # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261225-4b44z6, EXP-20261225-5g9x6m]
created: 2026-12-25
author: agent:claude
review: pending
protocols: []
materials: []
tags: [identity]
---

## Question
[[EXP-20261225-4b44z6]] led a client from a stand-in hub to a stand-in node and back. Section 5.7 of `docs/cleanup-plan.md` rests on the real ones. With
the hub's and the node's own code, and a socket put on the node from outside: is a call carried whole to the hub while the link is up? When the hub is stopped while a session runs, can one be started on the machine's own
login, its tool call held and allowed and its turn awaited, and does the hub have it afterwards under the id the node gave, with nothing missing?

## Hypothesis and predictions
Written before the code.
- P1. While the link is up a call goes to the hub as raw HTTP/2, its path and body untouched and only its `authorization` put in, on a connection of the node's:
  one piece of code for every call, streams included.
- P2. Once the hub is stopped the socket changes sides within 5 s. A stream that was open on it ends with `Again`. `Hello` says that the hub is away.
- P3. The session begun through the hub is still there under its id, takes a prompt and answers.
- P4. A session started at the socket runs on the machine's own way to the API. Its Bash call is held, listed, allowed, and the turn's end is had by `Wait`.
- P5. A request that was held when the hub went stays held, as a spawned session has no terminal, and is answered at the socket.
- P6. The hub started again on its record has the node back within 35 s (the link tries again after at most 30). Both sessions are there under the same ids. The
  facts of the second at the hub are those that the node had, none missing and none twice; it is `node:`'s, and no request of it is open.
- P7. What the node has to gain is what [[EXP-20261225-4b44z6]] named, a second reader of its outbox and turns' ends that are kept, and at most two things more.

## Plan
`spikes/37-identity/away`, a crate on `saarthi-hub` and `saarthi-node` as libraries, without a change to either: a hub on a runtime of its own, that can be dropped as a
process would; a node put together as the hub's tests do, its outbox read by a tee; the socket with its two sides. One client goes through the steps above and prints a line for each.
1. With a stand-in for claude, until it runs.
2. With the real one (haiku, at most 5 turns) in a scratch configuration directory, everything started under the deployed `saarthi run`: no machine here has a login of its own that works, so the account's
  socket that `saarthi run` gives stands for it. For this node and this hub it is the machine's own login: no account is named, and nothing of the API goes through them.

## Success criteria
P2 to P6 with the real claude. If P4 or P6 fails, 5.7 rests on something that is not so: stop and say it.

## Runs
Listed from each run's `asks:` and `found:`.

## Conclusion
*A draft, for the owner to approve.* From [[RUN-20261225-g6nn5t]] (a stand-in for claude) and [[RUN-20261225-g6nndc]] (the real one, four turns of haiku). Section 5.7 rests on what is so.

- **P1 holds.** One function carries every call, `Wait` and `Events` among them: only `authorization` is put in. A stream's end and a cut call are said by its wrapper.
- **P2 holds**, for a hub that is stopped, whose connections close: the side changed at once and the open stream ended with `Again`. One that vanishes is known by the link's pings, within 25 s; that was not staged.
- **P3, P4 and P5 hold** with the real claude. The call held before the hub went was still held 12 s later and ran when it was allowed at the socket.
- **P6 holds.** Both sessions were at the hub under their ids, with 10 and 4 items and turns' ends, none missing, none twice, as soon as the node was back (3 s and 14 s after the hub's start, by where the link's waiting was).
- **P7 does not hold**: beside the two things known I had allowed for two more, and it is four.
  1. A second reader of its outbox, as known; and turns' ends that are kept, as known.
  2. **A cursor that names the last turn that was over.** A turn's end has no record of its own and stands after its last one. By the record alone a `Wait` after a `Send` had the end of the turn before: the very thing that rule 11 of ADR-0103 is to prevent.
  3. **The requests as facts.** What was asked and allowed while the hub was away is not in its record at all, and of the one that was open before it says only that it is gone. Who allowed what is worth keeping.
  4. **A start's `request_id` known at both ends.** The hub gives its command an id of its own, so a start asked at the node and again at the hub was made twice, and so it would be the other way round. ADR-0103's rule 3 promises one.
  5. The link's state to be asked for by others; the spike asked the hub instead.

Not shown: the machine's own `claude` login, as none works here (the account's socket of `saarthi run` stood for it, and for the node there is no difference: it names no account); a hub that vanishes; a node restarted while the hub is away;
a backlog of thousands of events at the change of sides; a session at a terminal; `Watch`, `Resume`, a fork and the rest of the node's calls, which [[EXP-20261225-4b44z6]] has against a stand-in.
