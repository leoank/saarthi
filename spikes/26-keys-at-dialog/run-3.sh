#!/usr/bin/env bash
# The same for a prompt of one key (EXP-20261224-rb1yjt): run-3.sh <scratch dir>. Two turns.
set -euo pipefail
cd "$(dirname "$0")"; out=${1:?a scratch directory}; mkdir -p "$out"
python3 session.py onekey "$out"
python3 look.py "$out"
