#!/usr/bin/env bash
# EXP-20261225-n6fpkk: the NixOS test of pasta.nix, on an x86_64 builder that runs VMs; its own lines alone.
set -euo pipefail
nix build --impure -f "$(dirname "$0")/pasta.nix" --no-link -L 2>&1 | grep "vm-test-run-pasta>" | grep -vE "one #|two #"
