#!/usr/bin/env bash
# EXP-20261222-hanze7: checks.workspace after a one-line change to the node, in three
# variants of the flake, each from a copy of the tracked files in a temporary directory:
#   A  as committed: release, on the deps derivation built without tests
#   B  release, on a deps derivation built with the tests (doCheck)
#   C  dev profile, on a dev deps derivation built with the tests
# Each copy's check is built once (warming its deps), then a comment is appended to
# crates/node/src/main.rs and the check built again, timed; its log's compile and test
# times are printed. Usage: run.sh [A B C]; from the repo root with nothing else building.
set -euo pipefail
here=notes/runs/RUN-20261222-hap3hr
sys=$(nix eval --raw --impure --expr builtins.currentSystem)
results=()
for v in "${@:-A B C}"; do
  for variant in $v; do
  dir=$(cd "$(mktemp -d)" && pwd -P)/$variant; mkdir -p "$dir"
  git ls-files -z | rsync -a --from0 --files-from=- ./ "$dir/"
  python3 - "$dir/flake.nix" "$variant" <<'PY'
import sys
p, v = sys.argv[1], sys.argv[2]; s = open(p).read()
old = "            cargoArtifacts = deps;\n            cargoTestExtraArgs"
assert old in s
if v == "B":
    s = s.replace(old, "            cargoArtifacts = craneLib.buildDepsOnly (common // { doCheck = true; });\n            cargoTestExtraArgs", 1)
elif v == "C":
    s = s.replace(old, "            CARGO_PROFILE = \"dev\";\n            cargoArtifacts = craneLib.buildDepsOnly (common // { doCheck = true; CARGO_PROFILE = \"dev\"; });\n            cargoTestExtraArgs", 1)
open(p, "w").write(s)
PY
  check="path:$dir#checks.$sys.workspace"
  echo "== $variant: warming"
  nix build "$check" --no-link 2>&1 | tail -3 || true
  echo "// rebuilt for $here at $(date +%s)" >> "$dir/crates/node/src/main.rs"
  t0=$(date +%s)
  nix build "$check" --no-link 2>&1 | tail -3 || true
  s=$(( $(date +%s) - t0 ))
  drv=$(nix eval --raw "$check.drvPath")
  log=$(nix log "$drv" 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g')
  compiled=$(echo "$log" | grep -cE "^ *Compiling" || true)
  finished=$(echo "$log" | grep -E "Finished .* target" | tail -1 | sed 's/.* in //')
  passed=$(echo "$log" | grep -E "^test result:" | awk '{s+=$4} END {print s+0}')
  failed=$(echo "$log" | grep -E "^test result:" | awk '{s+=$6} END {print s+0}')
  echo "== $variant: $s s after the change; $compiled crates compiled, built in $finished; $passed passed, $failed failed"
  results+=("$variant" "$s" "$compiled" "$passed" "$failed")
  done
done
python3 -c '
import json, sys
a = sys.argv[1:]
print("===RESULT===", json.dumps({a[i]: {"seconds": int(a[i+1]), "compiled": int(a[i+2]), "passed": int(a[i+3]), "failed": int(a[i+4])} for i in range(0, len(a), 5)}))' "${results[@]}"
