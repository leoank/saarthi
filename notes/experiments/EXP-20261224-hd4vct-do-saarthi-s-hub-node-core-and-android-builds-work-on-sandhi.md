---
id: EXP-20261224-hd4vct
type: experiment
schema_version: 1
title: Do saarthi's hub, node, core and Android builds work on sandhi's tailnet crate and patched libtailscale, and what does sandhi's crate lack for it?
asks: "whether saarthi can drop its tailnet crate and libtailscale build for sandhi's, and what sandhi's lacks for it"                # what it asks; with found:, its line in lists
found: null               # what came of it, written when it is concluded
project: PRJ-0001
status: active           # planned | active | paused | concluded | abandoned
outcome: null             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261112-rq8kgc, EXP-20261113-1h4ztf, EXP-20261211-j444nn]
created: 2026-12-24
author: agent:claude
protocols: []
materials: []
tags: []
---

## Question
EXP-A1 of `docs/cleanup-plan.md` (phase A item 7, section 7). saarthi, sandhi and nitya each
carry a copy of one tailnet crate and one libtailscale build. sandhi's crate is a copy of
saarthi's at `954bc23` with more in it (UDP, ping, the peer list, a limit on a hung start),
and its libtailscale has three Go files added and one line of `tailscale.go` changed. Do
saarthi's hub, node, core and Android builds pass their tailnet tests on it? What has to be
added to sandhi's crate for that, and what can stay in a thin crate here?

sandhi is read at `b307505` and never written to: its crate and Go files are copied.

## Hypothesis and predictions
Written before anything was built.
- P1 (the plan's: yes for hub and node). With `saarthi-tailnet` reduced to tonic's glue over
  sandhi's crate, the workspace builds with no other file of saarthi's changed but where it
  makes `Options` (sandhi's has one field more), and the whole suite passes on macOS.
- P2. `tests/tailnet.rs` passes on sandhi's libtailscale as on saarthi's: a node links to the
  hub, each on an identity of its own, and the hub names the peer.
- P3. The tonic parts need nothing of sandhi: a wrapper type here can implement `Connected`,
  which the orphan rule forbids on sandhi's own, and the connector needs `dial` alone. The
  plan is of two minds here (section 7 keeps them in saarthi, item 7 asks sandhi for them).
- P4 (the plan's: unknown for Android). The three Go files build for Android beside
  `libtailscale-android.go`, the core links against the result, and all the C functions the
  crate declares are in it. What sandhi's crate lacks is the call that sets the log directory
  and the shared-library branch of `build.rs`, and nothing else.
- P5. The node as an app embeds it (`checks.embedded`), which has no tailnet, is unchanged.

## Plan
There is no auth key: the owner's test key was revoked on 2026-11-14.
1. A scratch copy of saarthi's tree, its `crates/tailnet` replaced by the thin crate over a
   copy of sandhi's. Build, clippy and the suite, against sandhi's libtailscale built by a
   derivation as in sandhi's flake.
2. A real join without Tailscale's control plane: tsnet takes the control server's address
   from `TS_CONTROL_URL`, so headscale (from nixpkgs) runs on loopback in a scratch directory
   with a key of its own making, and `tests/tailnet.rs` runs against it as it is. Two arms:
   saarthi's crate and libtailscale as they are, then sandhi's.
3. Android: sandhi's Go files in the `c-shared` build, the core linked against it, its symbols
   read.
4. For the owner, as a key and a phone are needed: `tests/tailnet.rs` on a real tailnet, and
   the app joining and listing nodes.

## Success criteria
The plan's: `tests/tailnet.rs` and the embedded check pass, and the phone joins and lists
nodes. The first counts as shown against headscale only in part: the owner's run on a real
tailnet settles it. A list of what sandhi's crate must take, each item needed by something
that failed without it.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Notes on the runs as a whole go here.

## Conclusion
Written when status becomes `concluded`; an agent's draft waits for a human to approve it.
