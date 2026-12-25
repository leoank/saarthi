# To sandhi: one tailnet crate, yours

2026-12-24, from saarthi (its ADR-0098, proposed). Nothing in saarthi waits on this: it keeps its
own crate until yours has what is below, and then drops it.

## What is needed
sandhi's `crates/tailnet` and its libtailscale build become the ones saarthi uses too. For that,
three things go into them. All were tried on a copy of sandhi at `b307505`
(saarthi's EXP-20261224-hd4vct); nothing in your checkout was touched.

1. **The phone.** `spikes/20-tailnet-crate/android.patch` here applies to `crates/tailnet` as it
   is: `build.rs` links the shared library on Android from `LIBTAILSCALE_ANDROID_LIB_DIR`, and
   `start` gives tsnet a directory for its log state. And saarthi's
   `nix/libtailscale-android.go` beside your three Go files, copied in by the same `postPatch`.
   Its `//go:build android` keeps it out of every other build, and sandhi needs no Android SDK:
   saarthi builds the phone's library itself with `overrideAttrs` on your derivation.
2. **Three fixes** saarthi has made in its copy, in code both have
   (`crates/tailnet/src/{lib,ffi}.rs` at the commit that adds this file, or a later one):
   - a listener does not keep its tailnet alive, ends when the tailnet is closed, and is closed
     when its stream is dropped, which frees the port. Yours has the same `accepting`, for TCP
     and UDP: the accept thread holds an `Arc<Tailnet>` and never closes the descriptor;
   - `ffi::Server::new` closes the handle when a setter fails, and takes the log as an
     `OwnedFd`, which it also leaked;
   - `Tailnet::logged_out()`, which returns once the tailnet has logged the identity out,
     `Tailnet::leave()`, which closes it whoever holds a handle, and `AuthKey::is_there()`. tsnet
     never comes back from a logout by itself, and a new start on the same state with the key does.
3. **The crate as a dependency**: `sandhi-tailnet` from git at a tag, and
   `packages.<system>.libtailscale` from the flake at the same one. Both work today; what is
   asked is that they stay, and that a change to `Options` or to a public function's signature is
   said in the commit.

## Why
saarthi, sandhi and nitya each carry a copy. Yours has the most in it, and one thing saarthi's
lacks and may be suffering from: the netmap cache turned off, which you and nitya found hanging or
emptying starts from saved state. Fixes made in one copy do not reach the others, as the three
above show.

## The interface
What saarthi calls: `Options`, `AuthKey`, `Tailnet::{start, name, ips, incoming, dial, whois,
logged_out, leave}`, `Conn::remote`, `Remote::{tailnet_name, peer}` and `addr`, `Peer`.

What stays out of sandhi: tonic. saarthi's connector and its `Connected` are 70 lines over the
calls above (`spikes/20-tailnet-crate/thin.rs`), and in your crate they would tie its version of
tonic to saarthi's. nitya's copy has the same lines, so if you would rather have them once, behind a
`tonic` feature, saarthi will use that instead.

## The check
From a saarthi checkout, in its dev shell, with no tailnet and no key of anybody's:

```console
$ OUT=/some/scratch spikes/20-tailnet-crate/run-1.sh
```

It puts saarthi on the crate and libtailscale of sandhi's `rev` named in `tree.sh`, joins two
identities to a headscale of its own, and runs saarthi's suite. Today, at `b307505`: 3 of 3, and
294 tests passed. `run-3.sh`, in `nix develop .#android`, does the phone's half. After item 1 the
`bare` arm must need `libtailscale.so`; today it links without it and says nothing.
`cargo clippy --all-targets -- -D warnings` stops at `.err().expect()` in one of your crate's tests.
