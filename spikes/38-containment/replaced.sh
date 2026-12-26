#!/usr/bin/env bash
# EXP-20261225-rwyvtp, P1 and P2: the build of replaced.nix on an x86_64 builder; what the box said alone.
set -euo pipefail
nix build --impure -f "$(dirname "$0")/replaced.nix" --no-link -L 2>&1 | grep INSIDE
