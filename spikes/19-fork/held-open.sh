#!/usr/bin/env bash
# held-open.sh <config dir> <directory> <log> <prompt...>: a turn per prompt in one session held open as the node holds
# the sessions it starts (stream-json both ways), a Stop hook logging what the transcript holds.
here=$(cd "$(dirname "$0")" && pwd); cfg=$1; dir=$2; log=$3; shift 3
mkdir -p "$cfg" "$dir"
printf '{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"perl %s/at-stop.pl %s"}]}]}}\n' "$here" "$log" >"$cfg/settings.json"
say() { printf '{"type":"user","message":{"role":"user","content":"%s"}}\n' "$1"; }
export EXP_STDIN=$log.fifo; mkfifo "$EXP_STDIN"
{ for p in "$@"; do say "$p"; sleep 14; done; kill "$(cat "$EXP_STDIN.pid")"; } >"$EXP_STDIN" &
"$here/turn.sh" "$cfg" "$dir" -p --verbose --model haiku --input-format stream-json --output-format stream-json </dev/null |
  perl -MTime::HiRes=time -ne 'BEGIN { $| = 1 } printf "result %.3f\n", time if /"type":"result"/' >>"$log.results"
