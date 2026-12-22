#!/usr/bin/env bash
# EXP-20261222-e11h8t: the time to rebuild saarthi, saarthi-hub and checks.workspace after
# a one-line change to the node, for a source: a commit (`git archive`) or `worktree` (the
# tracked files as they are on disk). Each source is copied to a temporary directory,
# built once to warm the store, then a comment is appended to crates/node/src/main.rs and
# the three are built again, timed. Usage: run.sh <commit|worktree> [...]. Run from the
# repo root with nothing else building; prints one ===RESULT=== line. A commit whose
# checks.workspace is still nixpkgs' buildRustPackage gets the two fixes the crane check
# carries (a HOME, and lsof on macOS), so both run the same tests to the end.
set -euo pipefail
here=notes/runs/RUN-20261222-e5azs4
root=$PWD
declare -A secs
for src in "$@"; do
  # Outside the repo: a copy under notes/ would be read as the notebook's own pages.
  dir=$(cd "$(mktemp -d)" && pwd -P)/$src; mkdir -p "$dir"
  if [ "$src" = worktree ]; then
    git ls-files -z | rsync -a --from0 --files-from=- ./ "$dir/"
  else
    git archive "$src" | tar -x -C "$dir"
    python3 - "$dir/flake.nix" <<'PY'
import sys
p = sys.argv[1]; s = open(p).read()
old = "nativeCheckInputs = [ pkgs.git ];"
if old in s:
    s = s.replace(old, "nativeCheckInputs = [ pkgs.git ] ++ lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.lsof ];\n            preCheck = ''export HOME=\"$(mktemp -d)\"'';", 1)
    open(p, "w").write(s)
PY
  fi
  build() { nix build "path:$dir#saarthi" "path:$dir#saarthi-hub" "path:$dir#checks.$(nix eval --raw --impure --expr builtins.currentSystem).workspace" --no-link --log-format bar 2>&1 | tail -3; }
  echo "== $src: warming"; build
  echo "// rebuilt for $here at $(date +%s)" >> "$dir/crates/node/src/main.rs"
  echo "== $src: after a change"
  t0=$(date +%s); build; secs[$src]=$(( $(date +%s) - t0 ))
  echo "== $src: ${secs[$src]} s"
done
python3 -c 'import json,sys; a=sys.argv[1:]; print("===RESULT===", json.dumps({a[i]: int(a[i+1]) for i in range(0, len(a), 2)}))' \
  $(for k in "${!secs[@]}"; do echo "$k ${secs[$k]}"; done)
