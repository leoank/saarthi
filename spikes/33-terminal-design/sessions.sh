#!/bin/sh
# sessions.sh <cells>: the prompt, a session's agents and the form of a new one, drawn by the CLI that is here and written as cells for
# shots.py, which wants numpy, Pillow and kitty: `nix develop -c sh sessions.sh <cells>`. The CLI is as it was after it.
set -e
here=$(cd "$(dirname "$0")" && pwd) view=$here/../../crates/cli/src/tui/view; mkdir -p "$1"
out=$(cd "$1" && pwd); kept=$(mktemp); cp "$view/mod.rs" "$kept"
trap 'cp "$kept" "$view/mod.rs"; rm -f "$kept" "$view/gallery.rs"' EXIT
cp "$here/sessions.rs" "$view/gallery.rs"; printf '#[cfg(test)]\nmod gallery;\n' >> "$view/mod.rs"
cd "$here/../.."; GALLERY_OUT=$out cargo test -q -p saarthi --bins gallery
