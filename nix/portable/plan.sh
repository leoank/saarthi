#!/usr/bin/env bash
# What a release's tag must be, or no release is made of it: plan.sh <tag>. Prints `version=…` for the workflow.
set -euo pipefail
tag=$1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ "$tag" = "v$version" ] || { echo "the tag is $tag and the workspace's version $version: cargo xtask bump, then tag that commit" >&2; exit 1; }
case $version in *-dev) echo "$version is not a release's version: cargo xtask bump ${version%-dev}, then tag that commit" >&2; exit 1 ;; esac
git merge-base --is-ancestor HEAD origin/main || { echo "$tag is not on main" >&2; exit 1; }
# The protos are held to the release before this one (nix/protos.nix).
before=$(git describe --tags --abbrev=0 --match 'v*' "$tag^")
held=$(sed -n 's/^  released = "\(.*\)";/\1/p' nix/protos.nix)
[ "$held" = "$before" ] || { echo "nix/protos.nix holds the protos to $held, and the release before $tag is $before" >&2; exit 1; }
echo "version=$version"
