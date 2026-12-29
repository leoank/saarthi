#!/usr/bin/env bash
# EXP-20261229-26appq: run.sh pi|compact|headless|terminal [command ...], or run.sh whole pi|headless|terminal [command ...], through a
# hub and a node of its own from the folder BIN. macOS, as the agents are confined by `sandbox-exec`. CLAUDE names the program itself, and
# no wrapper of it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
case $1 in pi) f=rpc;; *) f=$1;; esac
name=$1
shift
python3 -u "$here/$f.py" "$@" 2>&1 | tee "$YAJNA_RUN_DIR/$name.log"
