---
id: EXP-20261113-1h4ztf
type: experiment
schema_version: 1
title: Can libtailscale be cross-built for arm64 Android under Nix, linked into the uniffi core, and carry tonic gRPC to the hub from inside the app without the Tailscale app?
project: PRJ-0001
status: concluded            # planned | active | paused | concluded | abandoned
outcome: positive             # null | positive | negative | inconclusive | infra
influenced_by: [EXP-20261112-rq8kgc]
created: 2026-11-13
author: agent:claude
protocols: []
materials: []
tags: [tailnet, phase-3, android]
review: approved
approval: {by: ank, on: 2026-12-24}
asks: libtailscale cross-built for arm64 Android under Nix, carrying the app's gRPC to a hub with no Tailscale app
found: positive once built as a c-shared library with a getifaddrs netmon getter and TS_LOGS_DIR set from Go (ADR-0049)
---

## Question
ADR-0016 has the phone embed tsnet so the app reaches a hub on a tailnet the Tailscale
app is not on. The owner chose on 2026-11-13 ([[AGS-20261113-1h4tz8]]): one tailnet
identity per hub, its auth key kept on the phone under the Android Keystore, a hub
without one still reached over the phone's own network, and persistent (not ephemeral)
devices. [[EXP-20261112-rq8kgc]] showed tonic over libtailscale on darwin and linux; no
one has built libtailscale for Android, linked it into the uniffi core, or run tsnet
inside an Android app's sandbox.

## Hypothesis and predictions
H1: libtailscale at `ac7ed43` cross-builds for `android/arm64` as a cgo c-archive with
the NDK's clang under Nix, links into `libsaarthi_core.so`, and inside the app joins the
tailnet and carries the core's tonic calls to the hub.

- If the build holds, `nix build .#libtailscale-android` gives an archive and
  `cargo ndk` links the core against it. If not (cgo, the NDK's sysroot, Go's Android
  runtime), the fallback is tailscale-rs (ADR-0016), a different project.
- Since Android 11 an app may not read the interface list over netlink. If tsnet's
  network monitor needs it and has no fallback, `up` fails or never finds a route, and
  libtailscale needs a hook for the app to hand it the interfaces (as Tailscale's own
  app does through `netmon.RegisterInterfaceGetter`). If it works without one, no patch.
- A start from the saved state with no key rejoins as the same device, as on darwin.

## Plan
1. A `libtailscale-android` package in the flake: the same source, `GOOS=android
   GOARCH=arm64 CGO_ENABLED=1` with the NDK's `aarch64-linux-android26-clang`.
2. The core takes an optional tailnet per connect through `saarthi-tailnet`; the
   android shell points the crate at the Android archive.
3. In the emulator and on the owner's phone: a hub on the Mac serving on the test
   tailnet, the app given its tailnet name and the key, with no Tailscale app in the
   way. Then a cold start without the key.
4. Record what the tsnet log says about the interfaces.

## Success criteria
- The archive builds under Nix and the core links it for arm64 Android.
- In the app, with no Tailscale app running, the boot log reaches the hub over tsnet
  and lists its nodes.
- A restart joins from the saved state with no key.

## Findings
H1 held once two things were added to the build; every success criterion was met on the
emulator ([[RUN-20261113-1v2rh6]]).

- Go builds no c-archive for Android; a c-shared `libtailscale.so` beside the core works.
  Under Nix the build phase has to set `CC` to the NDK's clang itself and drop the macOS
  SDK variables the Darwin stdenv sets.
- The sandbox denies netlink, and tsnet stops at `Up` without a netmon interface getter;
  bionic's `getifaddrs` gives one with no Kotlin involved.
- tsnet then panics for want of a log-state directory unless `TS_LOGS_DIR` is set from
  inside Go, since Go copies the environment when the library loads.
- A cold start joins from saved state in about 160 ms and connects within a second.
- On Android netmon only polls every ten minutes and expects the app to report network
  changes; nothing does yet. How the link behaves across a switch between Wi-Fi and
  mobile data was open; on the owner's phone at 0.5.0 the app connected through its own
  identity and held across such a switch, so no hook is needed for now.
- Unplanned: a hub whose identity the tailnet had logged out never came back, because its
  key file was read only on the first join (ADR-0048); now it is read on every start.

## Runs
Listed from each run's `asks:` and `found:` (ADR-0056); metric runs also land in
results.tsv.


## Conclusion
Draft by agent:claude, for the owner to approve.

H1 is true with two additions ([[RUN-20261113-1v2rh6]]): libtailscale at `ac7ed43`
cross-builds for arm64 Android under Nix, as a c-shared `libtailscale.so` beside the core
(Go builds no c-archive for Android), and the app reaches a hub through its own tailnet
identity with no Tailscale app. The sandbox's ban on netlink stops `Up` until a netmon
interface getter built on bionic's `getifaddrs` is registered, and tsnet panics without
`TS_LOGS_DIR` set from inside Go. A cold start rejoins from saved state in about 160 ms.

The run was on the emulator; on the owner's phone at 0.5.0 the app connected through its
own identity and held across a switch between Wi-Fi and mobile data, though netmon there
only polls every ten minutes and nothing reports network changes to it. This led to
ADR-0049: the phone holds a tailnet identity per hub, with the Android build and the Go
shim it needed.
