#!/usr/bin/env bash
# run.sh [part...]: the parts of the change from 0.30.3 to 0.31 on NixOS (default.nix), all of them at the same time where the
# builders have room. From the root of the repo, with a builder that can run virtual machines. OLD names 0.30.3's flake, by default
# its tag. OUT gets what each part found, `<part>.txt`, and its whole log.
set -euo pipefail
here=$(pwd) out=${OUT:-${YAJNA_RUN_DIR:-$(mktemp -d)}}
old=${OLD:-git+file://$here?ref=refs/tags/v0.30.3} new=git+file://$here?rev=$(git rev-parse HEAD)
[ $# -gt 0 ] || set -- hub-first nodes-first together
echo "$out"
for part in "$@"; do
  nix build -L --impure --no-link -f spikes/47-to-0.31-nixos "$part" --argstr old "$old" --argstr new "$new" > "$out/$part.log" 2>&1 &
  eval "p_${part//-/_}=$!"
done
bad=0
for part in "$@"; do
  p="p_${part//-/_}"
  if wait "${!p}"; then echo "ok  $part"; else echo "BAD $part"; bad=1; fi
  # What the steps say, without the machines' own words.
  sed -n '/> ######## /,/> kill /s/^vm-test-run[^>]*> //p' "$out/$part.log" | { grep -a -E '^(  |#### ?|all of|[0-9]+ not as)' || true; } > "$out/$part.txt"
  grep -a -E 'BAD|^####|did not answer|^all of it as' "$out/$part.txt" || true
done
exit $bad
