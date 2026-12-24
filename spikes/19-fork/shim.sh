#!/usr/bin/env bash
# What `saarthi run --command` starts: it strips CLAUDE* from its child, so the scratch
# config directory is set here. Nothing of these sessions lands in ~/.claude.
export CLAUDE_CONFIG_DIR=$EXP_CFG
# -p takes no stream-json from the PTY that `saarthi run` gives it: a held-open session reads a FIFO
# and does not end with it, so its pid is kept for held-open.sh to stop it by
[ -n "${EXP_STDIN:-}" ] && { echo $$ >"$EXP_STDIN.pid"; exec claude "$@" <"$EXP_STDIN"; }
exec claude "$@"
