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
- P6, added after arm one of step 2 had shown that headscale carries the test and before
  anything was logged out: defect 12's last part. An identity that the control server expires,
  and one that it deletes, while it runs: tsnet's status says `NeedsLogin` within a minute and
  nothing brings it back by itself, though the key would. The instance closed and a new one
  started on the same state with the key joins again, under the name it had.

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
4. An identity is started, then expired or deleted at headscale, its status read every
   second; then closed and started again on its state.
5. For the owner, as a key and a phone are needed: `tests/tailnet.rs` on a real tailnet, and
   the app joining and listing nodes.

## Success criteria
The plan's: `tests/tailnet.rs` and the embedded check pass, and the phone joins and lists
nodes. The first counts as shown against headscale only in part: the owner's run on a real
tailnet settles it. A list of what sandhi's crate must take, each item needed by something
that failed without it.

## Runs
Listed from each run's `asks:` and `found:`; metric runs also land in
results.tsv. Against the predictions, so far:

| | predicted | seen |
|---|---|---|
| P1 hub, node, cli and core on sandhi's crate | yes | yes: 294 tests, none failed ([[RUN-20261224-hjq1jk]]) |
| P2 a node links over a tailnet | yes | yes, 3 of 3, against headscale; on Tailscale not tried |
| P3 tonic's parts need nothing of sandhi | yes | yes: a wrapper and a function, `spikes/20-tailnet-crate/thin.rs` |
| P4 the phone's library and core build | unknown | yes, with the two things predicted added; without them the core links with no libtailscale and no error ([[RUN-20261224-hqk8b4]]) |
| P5 the embedded node unchanged | yes | yes, 91 tests |
| P6 a logged-out identity | joins again only when started again | yes, in 5 s, for an expiry and a deletion ([[RUN-20261224-hnygak]]) |

## What is left, for the owner
The experiment stays active for two things that need the owner:
1. **One auth key** of a tailnet, reusable, ephemeral and pre-approved, in a file, deleted
   after. From the repo's root:
   `OUT=<scratch directory> SAARTHI_TAILNET_AUTHKEY_FILE=<file> nix develop -c spikes/20-tailnet-crate/run-4.sh`
   (a minute after the first build). `... a_node_links_over_the_tailnet_and_the_hub_records_who_it_is ... ok`
   settles P2.
2. **The phone**: `nix develop .#android -c` first `run-3.sh`, then `run-5.sh`, both with the same
   `OUT`, give a debug APK on sandhi's crate. It joins the hub's tailnet and lists the nodes, or
   it does not.

## Conclusion
Not concluded: see *What is left*. ADR-0098 (proposed) and the ask of sandhi
(`docs/handoffs/sandhi-tailnet-crate.md`) rest on the table above.
