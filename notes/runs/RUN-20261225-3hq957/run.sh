#!/usr/bin/env bash
# Prints the built guide's book (print.html) and one chapter with the three engines, by run 1's own programs. The guide is
# SITE, a folder that `nix build .#docs` made. Needs what run 1 needs.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
first=$here/../RUN-20261225-3c85p3
out=${YAJNA_RUN_DIR:-$(mktemp -d)}
export PYTHONPATH=$root/design/tools PYTHONDONTWRITEBYTECODE=1
[ "$(uname)" = Darwin ] && /usr/bin/swiftc -o "$out/webkit" "$first/webkit.swift" 2>/dev/null
for page in print using/requests; do
  name=${page##*/}
  python3 "$first/chrome.py" "$SITE/$page.html" "$out/chrome-$name.pdf" 0 || echo "chrome $name failed"
  python3 "$first/firefox.py" "$SITE/$page.html" "$out/firefox-$name.pdf" 0 "$FIREFOX" || echo "firefox $name failed"
  [ -x "$out/webkit" ] && { "$out/webkit" "$SITE/$page.html" "$out/webkit-$name.pdf" 0 || echo "webkit $name failed"; }
done
for pdf in "$out"/*.pdf; do echo "$(basename "$pdf"): $(pdfinfo "$pdf" 2>/dev/null | grep -E '^Pages|^Page size|^File size' | tr -s ' ' | tr '\n' ' ')"; done
echo "$out"
