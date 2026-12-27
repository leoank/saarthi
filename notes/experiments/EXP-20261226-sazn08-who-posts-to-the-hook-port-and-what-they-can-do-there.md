---
id: EXP-20261226-sazn08
type: experiment
schema_version: 1
title: Who posts to the hook port, and what they can do there
asks: "what can another user of the machine do at the hook port, and can the node tell who posts without a change to any hook?"
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-12-26
author: agent:claude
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

## Success criteria
Each of H1 to H3 seen at the hub's end or not; for H5 and H6 a connection of another user told from one of ours, with its time; for H7 the raw request.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
