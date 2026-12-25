# ADR-0107: A tag makes a draft release: static programs for Linux, signed ones for macOS and the app, with checksums and where they were built, and the owner publishes it

Status: proposed
Date: 2026-12-25

## Context
saarthi is installed from its flake by one person's fleet. Somebody without Nix has nothing to install: the programs that
`nix build` makes name the store's loader and libraries, and the app is built by hand and signed with a debug key. The
owner wants the programs on GitHub Releases for Linux (x86_64, arm64) and macOS (arm64), and the app signed there, with no
public Nix cache for now (`docs/cleanup-plan.md`, sections 0.2 and 12).

[[EXP-20261225-cyez13]] asked which Linux programs run without Nix. Two ways do:

- **static, on musl**: runs on Debian, Ubuntu 20.04, Fedora and Alpine, on both processors. It needs 20 lines of C of ours that
  start Go's runtime, which musl gives no arguments, and that touch the main thread's stack, as Cedar refuses to work with what
  musl says is left of it.
- **on glibc 2.28 and newer**, linked by zig: runs on all of them but Alpine, and needs nothing of ours.

Neither is slower at taking in events. OpenSSL is the one library that has to be built for the target; the hub keeps its admin page.

## Decision
**1. What a tag is.** `v<version>`, on a commit of `main` whose workspace version is that. The hub, the node, the command line, the
app and the guide are of one version and are released together. `nix/portable/plan.sh` refuses a tag that is not so, or whose
protos are held to another release than the one before (`nix/protos.nix`).

**2. What it makes**: a **draft** release, by `.github/workflows/release.yml`. The workflow has no step that publishes. The owner reads
the draft, tries its files and publishes it on GitHub. The files:

| File | For |
|---|---|
| `saarthi-linux-x86_64.tar.gz`, `saarthi-linux-aarch64.tar.gz` | any Linux: `saarthi`, `saarthi-node`, `saarthi-hub`, static on musl |
| `saarthi-macos-arm64.tar.gz` | the same three, for macOS 14 and newer |
| `saarthi-android-arm64.apk` | the app, when the owner's key is there |
| `THIRD-PARTY-NOTICES`, also in each archive | what others wrote, and their licences |
| `SHA256SUMS` | the checksums of all the others |

The names have no version, so that `releases/latest/download/<file>` stays one address. Whoever uses Nix goes on using the
flake at the tag; nothing of this changes for them.

**3. Static programs for Linux**, as they run on Alpine too and depend on nothing that a distribution may change. The build fails when Go
starts itself in another way than the 20 lines know, and when a program is not static.

**4. Built as everything else is**: `nix build .#portable`, on a runner of each system, so that anybody can build the same file from the
tag. Each is then started where there is no Nix, in the images of four distributions or with an empty environment: a hub, a node, a
command and a session (`nix/portable/smoke.sh`).

**5. Who signs what.**

| What | By whom | Says |
|---|---|---|
| every file | GitHub's attestation, for the job that built it | it was built by this workflow from this commit; `gh attestation verify` |
| the app | the owner's key, one for good | a phone takes an update only from the same key |
| the macOS programs | nobody: ad hoc, as Apple silicon needs some signature | nothing |

The app is built in a job that has no secret. Another job signs it, in the GitHub environment `release`, which only tags `v*` may use
and which waits for the owner. The key's certificate is a variable there, and an app signed by any other is thrown away. The
owner makes the key and keeps the master and a copy offline; without one in the environment the draft has no app.

**6. The licences** of all that is in the files are in `THIRD-PARTY-NOTICES`, made from what is built with. `nix flake check` fails when it is
not current or when a licence is outside the list in `nix/notices/about.toml`.

**7. The protos** of a release are held by the next: `nix flake check` compares them with the last tag's (`buf breaking`). What a
release breaks on purpose is named in `nix/protos.nix`, and that list is emptied by the commit after the tag that moves it there.

Decided by the agent, for the owner to revisit: musl rather than glibc; no version in the files' names; the attestations; that the
app waits for an approval while the programs do not.

## Consequences
- Somebody without Nix can install the programs. They cannot rightly use them until saarthi itself has a licence, which it has not.
- **An attestation is public at once**, in GitHub's transparency log, also of a draft that is never published. It holds the repository's name, the
  commit and the files' hashes.
- A static program looks names up by `/etc/resolv.conf` and `/etc/hosts` alone, and knows no users beyond `/etc/passwd`: no mDNS names,
  no LDAP. The node takes the shell and the home from the environment, so it does not ask. This is from musl's documentation and not
  tried.
- An update of Go, musl or Cedar may ask for the 20 lines to be looked at. If they become a burden, the
  experiment's candidate on glibc takes their place, at the price of Alpine.
- macOS: the ad hoc signature changes with each build, so what the system allowed the node by its signature (Local Network) is asked for
  again after an update. A file fetched by a browser is quarantined and refused, where `curl` sets no such mark. Only signing with an
  Apple Developer ID, and notarizing, ends both. (By Apple's documentation; the archive was tried here unpacked by `tar` alone.)
- The first app signed by the release key does not install over one signed by a debug key: one uninstall, and pairing again.
- Nothing updates itself. An installer, a Homebrew tap, `.deb` files and container images are left until somebody asks.

Alternatives: `cargo-dist` or GoReleaser (neither builds the Go and Zig parts, which the flake already does); `nix bundle` (one file that
unpacks a store at each start; not tried, as a static program does all it would); publishing from the workflow (a tag moved by
mistake would be in people's hands).
