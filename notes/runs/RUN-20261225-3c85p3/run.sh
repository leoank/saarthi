#!/usr/bin/env bash
# Prints the test page with three engines. Needs DESIGN_CHROME, FIREFOX (its binary), geckodriver, pdftoppm and design/tools'
# Python on PATH; WebKit only on a Mac. Writes PDFs and a picture of each page to $YAJNA_RUN_DIR or to a scratch directory.
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${YAJNA_RUN_DIR:-$(mktemp -d)}
export PYTHONPATH=$root/design/tools PYTHONDONTWRITEBYTECODE=1
[ "$(uname)" = Darwin ] && /usr/bin/swiftc -o "$out/webkit" "$here/webkit.swift" 2>/dev/null
for kind in "0 clone" "0 table" "16mm clone"; do
  name=${kind/ /-}
  # shellcheck disable=SC2086
  python3 "$here/page.py" $kind > "$out/$name.html"
  for b in 0 1; do
    python3 "$here/chrome.py" "$out/$name.html" "$out/chrome-$name-$b.pdf" $b || echo "chrome $name $b failed"
    python3 "$here/firefox.py" "$out/$name.html" "$out/firefox-$name-$b.pdf" $b "$FIREFOX" || echo "firefox $name $b failed"
    [ -x "$out/webkit" ] && { "$out/webkit" "$out/$name.html" "$out/webkit-$name-$b.pdf" $b || echo "webkit $name $b failed"; }
  done
done
for pdf in "$out"/*.pdf; do pdftoppm -r 24 -png "$pdf" "${pdf%.pdf}"; echo "$(basename "$pdf"): $(pdfinfo "$pdf" | grep -E '^Pages|^Page size' | tr -s ' ' | tr '\n' ' ')"; done
echo "$out"
