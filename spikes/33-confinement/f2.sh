#!/usr/bin/env bash
# EXP-20261225-bey1ps whole: the machine, f2.py in it, and four turns of haiku. DIR=<a scratch folder> f2.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/vm.sh" up; "$here/vm.sh" push
"$here/vm.sh" ssh "NIXPKGS=$(python3 -c "import json; print(json.load(open('$here/../../flake.lock'))['nodes']['nixpkgs']['locked']['rev'])") python3 spike/f2.py"
[ -z "${TURNS-all}" ] || "$here/f2_turns.py" ${TURNS-direct:turn mxc:turn direct:interrupt mxc:interrupt}
"$here/vm.sh" down
