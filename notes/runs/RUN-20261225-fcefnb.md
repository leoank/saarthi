---
id: RUN-20261225-fcefnb
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261225-eza3h0
asks: "Pi's requests through a proxy made as the node's: loopback and a unix socket, on the host and in seatbelt, two providers, the relay's own refusals"
found: "22 of 22 hold: loopback works on the host and not in today's sandbox; an extension of 20 lines carries the requests over a unix socket in both; a login of the person's own in auth.json goes before the dummy, unless the extension writes the header itself"
protocols: []
status: done
created: 2026-12-25
author: agent:claude
script: spikes/35-pi/run-2.sh
commit: fd00a9b9611a3a7c43f63c74ec38bccd0bf5a27a
host: rogue
outputs:
  - path: notes/runs/RUN-20261225-fcefnb/box-list-tcp-no-proxy.jsonl
    sha256: c8d4594643207f03162587f35209c9a1f4188cd70e4404d58d447eaad31a6652
  - path: notes/runs/RUN-20261225-fcefnb/box-list-tcp-unset.jsonl
    sha256: b84c2f3a78008eee93db75fbaeef6df30cc5ecbde846f7d1fa2f371c32daa0e2
  - path: notes/runs/RUN-20261225-fcefnb/box-list-tcp.jsonl
    sha256: 335ae46dd66fa7677e9b3b9227a7742f34add1f258193afd794362a5331cbdeb
  - path: notes/runs/RUN-20261225-fcefnb/box-list-unix.jsonl
    sha256: 59e27aa9f3ee84f5bdee14af41830e7c05b538911e82983c8e93a4dc65ad6cfe
  - path: notes/runs/RUN-20261225-fcefnb/box-none-unix.jsonl
    sha256: 36ec12db99a5361180a8312de0057ea0706dc51f6f582750345f5d9d5aa3e1bb
  - path: notes/runs/RUN-20261225-fcefnb/box-open-tcp.jsonl
    sha256: 285969fc4024685cf69bf388e69d76fa2a6eff196f67eb104f96bb2fd02af855
  - path: notes/runs/RUN-20261225-fcefnb/box-open-unix.jsonl
    sha256: 34f16463c9182c1c23881972635edbf2edae2863306fd564862af64de9d2539d
  - path: notes/runs/RUN-20261225-fcefnb/charge.jsonl
    sha256: 1f41036397fa47542da098f620a584bb15c2ad014b8c6ab5c11d91f74a792081
  - path: notes/runs/RUN-20261225-fcefnb/host-online.jsonl
    sha256: a8839c99c5d600c7fd42d9c78bdc1443100cd20c51a6f0ab610de73749231cd3
  - path: notes/runs/RUN-20261225-fcefnb/host-tcp-anthropic.jsonl
    sha256: cf0a9823dd2b732eb43959e9bf3b9caeaa183abeecf242c0d7669758a9155ee7
  - path: notes/runs/RUN-20261225-fcefnb/host-tcp-openai.jsonl
    sha256: 0164677ea8ba5968370094639f12a59d4e8bd5dc833056e1cfa54411aaae5c7c
  - path: notes/runs/RUN-20261225-fcefnb/host-unix-anthropic.jsonl
    sha256: 0b2b0a4642848e56e7d3b6cf777e38ebc3bd7987c681032f8dc657ee8755976d
  - path: notes/runs/RUN-20261225-fcefnb/host-unix-openai.jsonl
    sha256: 3293b7a63e060cc2e83cc685b85889f061c70dd9ef93d699b3492350d92a3330
  - path: notes/runs/RUN-20261225-fcefnb/model-switch.jsonl
    sha256: f145707dbd6a711047e3690a386cfed7ed77726ab619d394625790317f1415ce
  - path: notes/runs/RUN-20261225-fcefnb/reads-secret.jsonl
    sha256: ea88bc65bcf9cbfd9dfc39514af17a79322cf2d2edf2fed1eb2542f5ea4dc63b
  - path: notes/runs/RUN-20261225-fcefnb/route-alone.jsonl
    sha256: 996a1ecaa50f8611d72beea94079ef97694251bfebea85f037805d7cd3719073
  - path: notes/runs/RUN-20261225-fcefnb/route-dropping.jsonl
    sha256: 4f2665097e9c0250c36b4d481688b210104c3dddf7f136598672fcdac76e44c9
  - path: notes/runs/RUN-20261225-fcefnb/route-with---api-key.jsonl
    sha256: 7dfbfc0dd3755c3ed0d3f86c938a7a164593ba382a92b92815d75b83010e7713
  - path: notes/runs/RUN-20261225-fcefnb/route-with-a-key.jsonl
    sha256: 2ea6eaf6a2ea41416f5af6d7cf9967e6b3e8960fa24c5a1e7258d3d29273c8b9
  - path: notes/runs/RUN-20261225-fcefnb/routes.log
    sha256: b963c4e1ea115f504105377024b2c73e039b0823735866f95145f893938a7932
---

## Notes
`run-2.sh`; `box` is spikes/33-confinement's. The proxy is Python made after `crates/node/src/claude_api.rs`, not the node's own code, and the relay at the hub was not in it.
The path's secret is replaced by `SECRET` in the outputs. After tries by hand while the script was written. `<name>.jsonl` has every line in (`in`) and out (`out`) with its second, long texts cut and
the scratch root called `ROOT`; the `.log` has what was looked at.

- Added after the first try, and so not predicted: the extension that names the route from the environment (`route.ts`), the one that keeps the request's id
  (`charge.ts`), and the person's own key beside the dummy. A handler that
  replaced the credentials it found among the headers found none; one that writes the header wins.
- The refusal that a tunnel to loopback gets is the script's own proxy's; the point is that Pi asks for one.

## Reproduce
The scratch directories' names, ids, ports and times differ. macOS alone, as the agents are confined by `sandbox-exec`; Nix fetches them from
nixpkgs at the commit in `spikes/35-pi/tools.nix`. The stand-in answers as its prompts say, so nothing in it depends on a model.
