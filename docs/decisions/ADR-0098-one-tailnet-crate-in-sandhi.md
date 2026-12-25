# ADR-0098: There is one tailnet crate, in sandhi, and saarthi keeps only tonic's part

Status: proposed
Date: 2026-12-24
Amends: ADR-0015, ADR-0048

## Context
saarthi's tailnet crate and libtailscale build (ADR-0015, ADR-0048) were copied into sandhi
and nitya. sandhi's copy has since gained UDP, ping, the peer list, a limit on a start that
hangs, and three Go files added to libtailscale, among them one that turns off tsnet's netmap
cache, with which starts from saved state came up with no peers or not at all. saarthi's
has none of these, and defects found in one copy stay in the others. The owner decided on
2026-12-24 that sandhi is used as a library and that the three share one crate and one build
(`docs/cleanup-plan.md`, 0.2 and section 7).

[[EXP-20261224-hd4vct]] put a copy of saarthi on sandhi's crate and library. A node links to
the hub over a tailnet, three times of three, and the whole suite passes, with two calls and
one field changed in saarthi. The phone's library builds with sandhi's files in it, and the
core links on it once sandhi's crate has two things it was trimmed of. The tailnet was a
headscale on loopback: a real one, and the phone, are still to be tried.

## Decision
- **sandhi's `sandhi-tailnet` and its flake's `libtailscale` are the ones.** saarthi takes both
  at one tag, the crate from git and the library as a flake input, so the declared C functions
  and the library that has them move together.
- **saarthi keeps a thin `saarthi-tailnet`**: tonic's connector, and a wrapper of sandhi's
  connection that gives tonic the caller. It uses only what sandhi's crate makes public.
- **The Android parts go to sandhi**: `libtailscale-android.go`, which its own build tag keeps
  out of every other build, the log directory, and the link to a shared library. The phone's
  library is still built here, from sandhi's derivation, as it needs the NDK.
- **Until sandhi has them, saarthi's crate stays** and its defects are fixed in it. What sandhi
  needs is in `docs/handoffs/sandhi-tailnet-crate.md`.

## Alternatives considered
- **tonic's part in sandhi too**, behind a feature: nitya has the same lines, so they would be
  written once. sandhi would then pin a version of tonic for both, and a bump of it in either
  would wait for a release of sandhi. Worth it if nitya wants it.
- **The crate in saarthi**, for sandhi to use: sandhi has the most in it and is the library the
  others build on.
- **A repository of its own**: a fourth to release, for one crate and one derivation.

## Consequences
- A change to the crate is a release of sandhi and a bump here.
- Nothing on the wire or on disk changes: the state directories are tsnet's.
- libtailscale's UDP connections keep their datagrams and the netmap cache is off, for saarthi
  too, once it has moved.
- `Options` gains a field saarthi sets to `None`.
