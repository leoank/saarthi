#!/usr/bin/env bash
# EXP-20261228-5f8rd2: a real shell of Claude Code stopped through a hub. macOS; CLAUDE names the program.
set -euo pipefail
cd "$(dirname "$0")/../.."
nix develop -c env TMPDIR=/private/tmp cargo test -p saarthi-hub --test tasks -- --ignored --nocapture
