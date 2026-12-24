---
id: EXP-20261114-raqjjy
type: experiment
schema_version: 1
title: Does a streamed HTTP request from the app reach a unix-socket service on a node through the hub and back, server-sent events and range reads included, inside an Android WebView
project: PRJ-0001
status: concluded            # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: []
created: 2026-11-14
author: agent:claude
protocols: []
materials: []
tags: [relay, yajna, app]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: A streamed request from the app to a node's unix-socket service through the hub, in a WebView
found: 'positive: pages, ranges and events arrive whole, events in one round trip, and an EventSource bridge over a WebMessagePort replaced shouldInterceptRequest, which buffers (ADR-0052, ADR-0056)'
---

## Question
ADR-0052 has the hub relay a client's HTTP request to a service on a node's unix socket,
over the node's existing link, and ADR-0053 shows `yajna serve` in an Android WebView
through that relay. Does a request make that trip whole, with the answer streamed, for the
kinds `yajna serve` answers: a page, a range of a large file, a long-lived server-sent
events stream? And can a WebView be fed from the relay at all, with streaming kept?

## Hypothesis and predictions
H1: a relay built like `ClaudeApi` (a request head, the body in pieces, the answer head,
then the body as it arrives) carries all three kinds; an event sent by the service reaches
the phone within 0.5 s over the hub, and a 1 MB range arrives within 1 s. If false, the
likely failure is buffering at one hop (an event arrives only with the next), which
changes the relay to flush per piece.

H2: `WebViewClient.shouldInterceptRequest` returning a `WebResourceResponse` over a piped
stream lets an `EventSource` in the page receive events as they come. If false (the
WebView reads the whole stream first), the core serves the relay on a loopback port of
the phone instead and the WebView loads from there.

## Plan
1. A throwaway relay in `spikes/14-service-relay/`: a client stub, a hub and a node stub
   with the proposed messages, the node connecting to a unix socket; the service is
   `yajna serve` on a socket (or a stub with the same three routes if `--socket` is not
   built yet).
2. From the laptop, through the hub on ghost001: time a page, a 1 MB range of a 1 GB file,
   and the gap between an event written and received, ten times each.
3. A minimal Android activity with a WebView fed by `shouldInterceptRequest` from the stub
   client, loading the files viewer; watch a file being appended to from the node.
4. Repeat 3 with the loopback-port alternative if H2 fails.

## Success criteria
- Each of the three kinds arrives whole and in order; the times above are met or the
  hop that misses them is named.
- A clear answer on the WebView: intercept with streaming, or the loopback port.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.

## Conclusion
Draft by agent:claude, for the owner to approve.

H1 is true. On one machine the spike relay carried pages, a 1 MB range and 256 MB byte for
byte in front of a real `yajna serve`, events with 0.2 ms added ([[RUN-20261114-rn027z]]).
Through the hub on ghost001, 86 ms away, everything arrived whole and in order and an event
cost one round trip (86 ms added); a small request cost three round trips (260 ms, two if
`OpenService` carried the request's head), and a 1 MB range took 2.2 s, missing the 1 s
target on this Mac's hostel link (0.9 MB/s), not on the relay
([[RUN-20261115-2t8qqy]]). On a simulated 86 ms link tonic's default windows carry
9.8 MB/s and the adaptive window is slower, so the defaults stay ([[RUN-20261116-ca6zg1]]).

H2 is false ([[RUN-20261114-rwcse4]]): through `shouldInterceptRequest` the WebView takes
the body in large blocks and none of ten events arrived; from a loopback port they came one
by one. The owner chose a third way instead: a script the app puts in each page replaces
`EventSource` and carries the stream over a `WebMessagePort`, events arriving in about
240 ms, and yajna's files viewer, unchanged, followed an open file live
([[RUN-20261115-218yt4]]). This settled ADR-0052's relay and led to ADR-0056, the bridge.
The bridge was tried on the emulator; a range read at the 1 s target over a fast link was
not timed through the real hub.
