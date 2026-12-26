---
id: ANA-20261226-5bytsq
type: analysis
schema_version: 1
title: What the hunts for done_once found
project: PRJ-0001
experiments: []
artifacts: []
code: "spikes/40-cutover"                   # the tests are in crates/hub/tests, done_once.rs first
status: done           # planned | active | done | abandoned
created: 2026-12-26
author: agent:claude
tags: [tests, node, release]
review: pending
---

## Question
`done_once` kills hub and node at random and holds that what a client asks for by an id is done once (ADR-0103). Before the tag of 0.30.0 it failed twice, rarely: a Resume was refused for good, and *the node never came*. What is each: a fault of saarthi's, of the test's, or of the machine it ran on?

## Method
*A draft, for the owner to approve.* A hunt, not an experiment: nothing was foretold on a page before it was run, so what is not a test in the repository rests on logs that were read afterwards.
- `done_once` in rounds of 16 stories on the lgsparks (aarch64), with the machine calm and with as many busy loops as it has cores; the logs of hub and node of each story that failed.
- A torture of the node alone, made for this and not kept: 120 restarts a story, with starts, forks, resumes, prompts and kills in between, five of them side by side. In it a node that was refused the lock said which process had it, and who traced that one.
- Each fault then as a test that needs no chance, seen to fail before the mend.

| at | calm: rounds good, failed | busy: rounds good, failed | what failed |
|---|---|---|---|
| 8d8721b0 | 15, 0 | 13, 2 | fault 3 |
| 1d569190 | 58, 2 | 59, 1 | calm: fault 2, by the shape of their logs. Busy: the test's judgement of a fork |
| c9386b7e | 11, 1 | 11, 1 | calm: a fork again. Busy: the test's judgement of a prompt |

On the Mac the seed of the first failure ran 40 times and 180 other stories once at 8d8721b0, and 60 at 95d27af0, all good. The lgsparks have not run the hunts after 95d27af0, the last change to the test.

## Result
**Three faults of saarthi's, all mended before the tag.**
1. **What a session runs under was lost when its node was killed before it told of the session** (8d8721b0). The hub wrote a start down before it asked the node, but not the account, the profile or the mode. The restarted node finds the session by its transcript, which names none of
   them. A resume was then refused, or, for a profile with no Claude directory of its own, would have run outside its sandbox. `launches` and a fork's row say it now. Test: `gone.rs`. *Left*: a resume that picks another account, with both killed before the answer, keeps the earlier account in the record.
2. **A node that was killed kept the next one out** (cfa0f463). `node.lock` was held by `flock`, which belongs to the open file and so to a child as well, from fork until the child becomes the session's program. The next node found it held and ended. The lock is the process's own now (`fcntl`). Test: `node.rs`.
3. **What a claude wrote after its node was killed was sent by nobody** (1d569190) when the next node had already looked for what it missed. A fork of that session was told to try again for as long as the node ran. It is sent now when the session is forked. Test: `fork.rs`. *Left*: without a fork or a
   resume, those lines come with the node's next start only.

Beside them, by reading: a daemon whose link broke off by a fault of its own ended with exit 0, which systemd's `Restart=on-failure` does not start again (3898b07d). It was not seen to happen, and has no test.

**Why the second was seen on the lgsparks alone.** Nix runs there under proot, which traces every process. It leaves a child stopped for good when the process that forked it is killed in that moment. Three such children were caught, all still there after 30 to 38 s; in a later run the tracer was named, and
it was proot. Elsewhere the moment is short, but the same. So waiting longer for the lock would not have helped. That such stopped children stay on those machines until somebody ends them is not saarthi's, and was not looked into.

**In 0.29.4.** The lock (`crates/node/src/node.rs:467-485`) and the exit code (`crates/node/src/main.rs:290-295`) are the same there. By their units systemd and launchd start a refused node again; an app with a node of its own gets the error and has to try again itself. Read, not tried. A node of 0.29.4 and one
of 0.30 do not see each other's lock.

**What can still fail without a fault of saarthi's**
- *A prompt taken just before the node is killed*: the test compares the kill with when the client heard that it was done, which can be later, and then takes the prompt for lost. Seen once, on a busy machine; this is a reading of its log, not shown.
- *A fork refused while its parent is at its first turn* was refused rightly, and judged after claude had answered. Seen twice, once on a calm machine. The test asks once more since 95d27af0.
- *Under proot the test's own process can stand still*: in the torture a time limit of 5 s came after 52, while both logs had the node linked all along. That proot is the cause is likely and not shown. An earlier failure of the same kind left no log.
