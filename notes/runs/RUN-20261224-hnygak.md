---
id: RUN-20261224-hnygak
type: run
schema_version: 1
kind: compute               # bench | compute | assembly | calibration
project: PRJ-0001
experiment: EXP-20261224-hd4vct
asks: 'a running identity expired, then one deleted, at headscale; closed and started again on its state with the key'
found: 'tsnet says NeedsLogin within a second and stays there; started again on the same state it joins in 5 s, as the same machine after an expiry and as a new one after a deletion'
protocols: []
status: done
created: 2026-12-24
author: agent:claude
script: spikes/20-tailnet-crate/run-2.sh           # executable that re-creates this run, relative to the repo root
commit: 53d75419acb884cbdc208b4bfb87436c9d7e8156
host: rogue
outputs:
  - path: notes/runs/RUN-20261224-hnygak/run.log
    sha256: 9b960bd770d47619359799d23f5848ca54bc9ad163111262dd41d1593a1256ed
---

## Notes
On rogue, 2026-12-24, on sandhi's crate, whose `status` the probe reads each half second.

| | the state after | 30 s later | started again on its state with the key |
|---|---|---|---|
| expired | `NeedsLogin` at 0.6 s, `Expired`, no login address | the same | joined in 4.5 s, same machine and addresses |
| deleted | `NeedsLogin` at 0.6 s, `Expired`, no login address | the same | joined in 4.8 s, a new machine with new addresses, same name |

30 s is all that was watched. The probe was run once by hand while it was written, with the same
result. Tailscale's own control plane was not tried: it may answer an expired key otherwise.
Log: `run.log`.

## Reproduce
Run `script` from the repo root in the project's dev shell at `commit`, with `OUT` a scratch
directory. It needs sandhi's checkout at `../../sandhi/main` with `b307505` in it, and run-1's
tree in `OUT`.
