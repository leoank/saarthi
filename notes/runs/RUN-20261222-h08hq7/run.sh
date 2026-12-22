#!/usr/bin/env bash
# EXP-20261222-e11h8t, second run: what neusis builds, the packages only. For a source (a
# commit, or `worktree` for the tracked files on disk), copied to a temporary directory:
# saarthi and saarthi-hub built once to warm the store, then a comment appended to
# crates/node/src/main.rs and each package rebuilt on its own, one after the other, timed.
# Usage: run.sh <commit|worktree> [...]; from the repo root with nothing else building.
set -euo pipefail
root=$PWD
results=()
for src in "$@"; do
  dir=$(cd "$(mktemp -d)" && pwd -P)/$src; mkdir -p "$dir"
  if [ "$src" = worktree ]; then
    git ls-files -z | rsync -a --from0 --files-from=- ./ "$dir/"
  else
    git archive "$src" | tar -x -C "$dir"
  fi
  echo "== $src: warming"
  nix build "path:$dir#saarthi" "path:$dir#saarthi-hub" --no-link 2>&1 | tail -2
  echo "// rebuilt for RUN-20261222-h08hq7 at $(date +%s)" >> "$dir/crates/node/src/main.rs"
  for pkg in saarthi saarthi-hub; do
    t0=$(date +%s)
    nix build "path:$dir#$pkg" --no-link 2>&1 | tail -2
    s=$(( $(date +%s) - t0 )); echo "== $src $pkg: $s s"; results+=("$src/$pkg" "$s")
  done
done
python3 -c 'import json,sys; a=sys.argv[1:]; print("===RESULT===", json.dumps({a[i]: int(a[i+1]) for i in range(0, len(a), 2)}))' "${results[@]}"
