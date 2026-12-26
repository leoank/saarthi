# ADR-0094: The node's heavy parts are cargo features

Status: accepted (ank, 2026-12-24); amended by ADR-0095, ADR-0110
Date: 2026-12-22
Amends: ADR-0080

## Context
An app embeds a node as a library (ADR-0080), and got everything the daemon links with it:
yajna-serve for a session's changes, libghostty-vt for the shell holder, libtailscale for a
tailnet identity. It could not be built without the last two, which the app had to supply
from this repo's flake. An embedded node opens no shells and polls no usage, and most apps
reach their hub over the host's network. [[EXP-20261222-rr5m5s]] measured an app outside the
workspace, a release build on macOS:

| features | crates | binary | stripped |
|---|---|---|---|
| all, as before | 244 | 46.4 MB | 39.7 MB |
| none | 131 | 10.0 MB | 7.2 MB |
| `tailnet` alone | 132 | 32.4 MB | 27.6 MB |
| `changes` alone | 155 | 19.9 MB | 16.3 MB |
| `sandbox` alone | 203 | 13.8 MB | 10.2 MB |
| `shells` alone | 143 | 10.0 MB | 7.3 MB |

The app with none ran a session against a hub as before.

## Decision
- **Each heavy part is a feature of `saarthi-node`**:
  - `tailnet`: a tailnet identity of the node's own (ADR-0048), libtailscale;
  - `changes`: the `changes` service (ADR-0067), yajna-serve;
  - `sandbox`: sandboxed launch profiles (ADR-0038), mxc-sdk, and reqwest for a profile's
    own `token_file`;
  - `shells`: the shell holder (ADR-0078), libghostty-vt;
  - `daemon`: `saarthi-node` itself, with all of the above, the usage poll and `saarthi
    run`'s wrapper.
- **`daemon` is the default**, so the binaries, the flake and every cargo command in this
  repo are unchanged. An app writes `default-features = false` and names what it wants.
- **What is left out is absent, not broken.** Without `tailnet` the API for it does not
  exist, so a use of it fails to compile. Without `changes` the node does not offer the
  service, and the phone, which looks for it, shows no *Changes*. Without `sandbox` a spawn
  under a sandboxed profile is refused; it never runs unconfined.
- **`node::Hub` is `#[non_exhaustive]`**: built with `Hub::direct`, its fields then set. Its
  `tailnet` field comes with the feature, and cargo turns a feature on for every crate in a
  build when one asks for it; a literal without the field would then stop compiling.
- **A flake check, `embedded`**, builds the crate without features and with neither native
  library in reach, and runs its tests.

## Alternatives considered
- **Light by default, the daemon opting in.** An app could not forget the flag. But every
  build and test of the daemon here would need `--features daemon`, and one that forgot it
  would silently build no `saarthi-node`.
- **A crate of its own for the embedded node**, the daemon depending on it. The same result
  with cleaner edges, but it splits modules that are one state machine, for three `cfg`s'
  worth of difference in most files.
- **Loading the libraries at run time.** The daemon would fail on a missing file where it
  now fails to build.

## Consequences
- What is left is tonic, axum, hyper and tokio, most of which an app that calls the hub has
  anyway, and sysinfo for the health sample.
- An app still needs `protoc` to build: `saarthi-proto` generates its code in `build.rs`.
  Committing the generated code would lift that.
- The combinations beside none and all are compiled by hand, not by a check.

**Amended 2026-12-26: the hub's page is a feature too.** `admin` of `saarthi-hub`, on by default, has the page, its passkeys and its TLS. Without it the hub has 66 crates fewer and no openssl, which is what a
static build stumbles over. People, clients and machines are then invited from `saarthi` and on the hub's machine alone; an account of the page's goes on, and `Admin.AddAccount` adds one. Nothing that is released leaves it out.
