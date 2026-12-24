#!/usr/bin/env bash
# The same for how a prompt begins, and for the model switch's keys (EXP-20261224-rb1yjt): run-2.sh <scratch dir>. Five turns and a half.
set -euo pipefail
cd "$(dirname "$0")"; out=${1:?a scratch directory}; mkdir -p "$out"
python3 session.py begins "$out"
python3 look.py "$out"
