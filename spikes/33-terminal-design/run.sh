#!/bin/sh
# EXP-20261225-c28vgz: the same bytes to tmux (a server of its own, detached), kitty's parser, Ghostty's, and the TUI's own count.
set -e
here=$(cd "$(dirname "$0")" && pwd); out=${1:?a file for the answers}; : > "$out"
sock=saarthi-exp-$$
OUT="$out" tmux -L $sock -f /dev/null new-session -d -x 100 -y 24 "OUT='$out' TERM=tmux-256color python3 '$here/probe.py'; printf '\033[38;2;215;181;134mcolour\033[0m'; sleep 3"
sleep 2
tmux -V >> "$out"
tmux -L $sock capture-pane -pe | grep -o '.*colour' | cat -v >> "$out" || true
tmux -L $sock kill-server
kitty --version >> "$out"
kitty +runpy "PROBE='$here/probe.py'; exec(open('$here/kitty_probe.py').read(), dict(PROBE=PROBE))" >> "$out"
python3 "$here/probe.py" ghostty >> "$out"
mkdir -p "$here/../../crates/cli/examples"
cp "$here/width.rs" "$here/../../crates/cli/examples/width_probe.rs"
cargo run -q -p saarthi --example width_probe >> "$out"
rm -r "$here/../../crates/cli/examples"
cat "$out"
