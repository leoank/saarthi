#!/usr/bin/env bash
# The same for a question that opens between a prompt's text and its Enter (EXP-20261224-rb1yjt): run-4.sh <scratch dir>. Two turns.
set -euo pipefail
cd "$(dirname "$0")"; out=${1:?a scratch directory}; mkdir -p "$out"
python3 session.py between "$out"
python3 look.py "$out"
