#!/usr/bin/env bash
# One turn: turn.sh <config dir> <directory> <claude args...>; claude's stdout and stderr as they are.
# The environment is built from nothing, so none of a surrounding session's CLAUDE*,
# ANTHROPIC* or SAARTHI* is inherited; XDG_RUNTIME_DIR is where a Linux node's socket is.
here=$(cd "$(dirname "$0")" && pwd)
cfg=$1; dir=$2; shift 2
mkdir -p "$cfg"; cd "$dir" || exit 1
exec env -i HOME="$HOME" USER="$USER" PATH="$PATH" TERM=xterm-256color LANG=C.UTF-8 \
  ${XDG_RUNTIME_DIR:+XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR"} EXP_CFG="$cfg" ${EXP_STDIN:+EXP_STDIN="$EXP_STDIN"} \
  saarthi run --command "$here/shim.sh" -- "$@"
