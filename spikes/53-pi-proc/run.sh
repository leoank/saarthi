#!/usr/bin/env bash
# Both, on an x86_64 Linux builder; what they said is in the build log.
set -eu
for f in default claude; do nix build -f "$(dirname "$0")/$f.nix" -L --no-link --rebuild 2>&1 || nix build -f "$(dirname "$0")/$f.nix" -L --no-link 2>&1; done
