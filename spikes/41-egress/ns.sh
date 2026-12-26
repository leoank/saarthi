#!/usr/bin/env bash
# EXP-20261226-7bbc2e: the NixOS test of ns.nix, on an x86_64 builder that runs VMs; its own lines alone.
set -euo pipefail
nix build --impure -f "$(dirname "$0")/ns.nix" --no-link -L 2>&1 | grep "vm-test-run-ns>" | grep -vE "one #|two #"
