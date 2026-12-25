#!/usr/bin/env bash
# EXP-20261225-bey2j1 whole: the machine, f3.py in it, and a turn of haiku in each arm. DIR=<a scratch folder> f3.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/vm.sh" up; "$here/vm.sh" push
"$here/vm.sh" ssh python3 spike/f3.py
[ -z "${TURNS-all}" ] || "$here/f2_turns.py" ${TURNS-tun:turn forwarder:turn}
"$here/vm.sh" down
